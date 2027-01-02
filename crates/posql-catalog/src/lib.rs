//! Immutable, explicitly approved mappings for the read-only catalog profile.
//! PostgreSQL verifies this description before the server accepts connections.
use posql_core::{CATALOG_MAPPING_VERSION, Kind};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub const MAX_BYTES: usize = 256 * 1024;
const INVALID: &str = "Invalid catalog";
pub type Join = ([u32; 2], [u32; 2]);
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug)]
pub struct CatalogSnapshot {
    format: u32,
    epoch: u64,
    database_id: u32,
    role_id: u32,
    joins: Vec<Join>,
    retired: HashSet<reload::Name>,
    role: String,
    tables: Vec<Table>,
    digest: [u8; 32],
}

#[derive(Debug)]
pub struct Table {
    rename_from: Option<[String; 2]>,
    pub id: u32,
    pub logical: [String; 2],
    pub physical: [String; 2],
    pub primary_key: Vec<u32>,
    pub columns: Vec<MappedColumn>,
}

#[derive(Debug)]
pub struct MappedColumn {
    rename_from: Option<String>,
    pub text_equality: bool,
    pub ordinal_prefix: bool,
    pub id: u32,
    pub name: String,
    pub column: String,
    pub kind: Kind,
    pub nullable: bool,
}

fn quoted(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

impl Table {
    pub fn column(&self, name: &str) -> Option<&MappedColumn> {
        self.columns
            .iter()
            .find(|c| c.name.eq_ignore_ascii_case(name))
    }

    pub fn quoted(&self) -> String {
        format!(
            "{}.{}",
            quoted(&self.physical[0]),
            quoted(&self.physical[1])
        )
    }
}

impl MappedColumn {
    pub fn quoted(&self) -> String {
        quoted(&self.column)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: u32,
    profile: String,
    database: Database,
    role: Role,
    tables: Vec<TableSpec>,
    joins: Option<Vec<JoinSpec>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct JoinSpec {
    from: [u32; 2],
    to: [u32; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Database {
    id: u32,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Role {
    id: u32,
    postgres: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TableSpec {
    rename_from: Option<[String; 2]>,
    id: u32,
    logical: [String; 2],
    physical: [String; 2],
    primary_key: Vec<u32>,
    permissions: Vec<String>,
    columns: Vec<ColumnSpec>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ColumnSpec {
    rename_from: Option<String>,
    id: u32,
    name: String,
    column: String,
    pg: String,
    tds: String,
    nullable: bool,
    collation: Option<String>,
    text_ops: Option<String>,
    prefix: Option<String>,
    legacy_nvarchar: Option<bool>,
}

fn physical(s: &str) -> bool {
    (1..=63).contains(&s.len()) && !s.chars().any(char::is_control)
}

fn logical(s: &str) -> bool {
    physical(s)
        && !s.as_bytes()[0].is_ascii_digit()
        && s.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl ColumnSpec {
    fn validate(self, format: u32) -> Result<MappedColumn> {
        if self.id == 0
            || !logical(&self.name)
            || !physical(&self.column)
            || self
                .rename_from
                .as_ref()
                .is_some_and(|s| format < 2 || !logical(s))
        {
            return Err(INVALID);
        }
        let kind = match (
            self.pg.as_str(),
            self.tds.as_str(),
            self.collation.as_deref(),
            self.text_ops.as_deref(),
        ) {
            ("int4", "int", None, None) => Kind::Int,
            ("bool", "bit", None, None) => Kind::Bit,
            (pg, tds, collation, ops) if matches!(format, 3..=10) => {
                types::parse(pg, tds, collation, ops)?
            }
            ("varchar(50)", "nvarchar(50)", Some("pg_catalog.default"), Some("project")) => {
                Kind::NVarChar
            }
            ("varchar(50)", "nvarchar(50)", Some("pg_catalog.default"), Some("eq_cs_as_space"))
                if format >= 2 =>
            {
                Kind::NVarChar
            }

            _ => return Err(INVALID),
        };
        // New format-3 text mappings require a PG width constraint even at
        // n=50. An explicit compatibility marker preserves the old policy.
        let kind = match (format, self.legacy_nvarchar, kind) {
            (3..=10, Some(true), Kind::NVarCharN(50)) => Kind::NVarChar,
            (_, None, kind) => kind,
            _ => return Err(INVALID),
        };
        let text_equality = self.text_ops.as_deref() == Some("eq_cs_as_space");
        let ordinal_prefix = match self.prefix.as_deref() {
            None => false,
            Some("ordinal") if format >= 7 && text_equality => true,
            _ => return Err(INVALID),
        };
        Ok(MappedColumn {
            rename_from: self.rename_from,
            text_equality,
            ordinal_prefix,
            id: self.id,
            name: self.name,
            column: self.column,
            kind,
            nullable: self.nullable,
        })
    }
}

impl TableSpec {
    fn validate(self, format: u32, column_ids: &mut HashSet<u32>) -> Result<Table> {
        if self.id == 0
            || self
                .rename_from
                .as_ref()
                .is_some_and(|pair| format < 2 || pair.iter().any(|s| !logical(s)))
            || self.permissions != ["select"]
            || self.logical.iter().any(|s| !logical(s))
            || self.physical.iter().any(|s| !physical(s))
            || self.physical[0].starts_with("pg_")
            || self.physical[0] == "information_schema"
            || !(1..=128).contains(&self.columns.len())
            || !(1..=32).contains(&self.primary_key.len())
        {
            return Err(INVALID);
        }
        let mut names = HashSet::new();
        let mut fields = HashSet::new();
        let mut columns = Vec::new();
        for raw in self.columns {
            let c = raw.validate(format)?;
            if !column_ids.insert(c.id)
                || !names.insert(c.name.to_ascii_lowercase())
                || !fields.insert(c.column.clone())
            {
                return Err(INVALID);
            }
            columns.push(c);
        }
        columns.sort_by_key(|c| c.id);
        let mut keys = HashSet::new();
        for id in &self.primary_key {
            if !keys.insert(id)
                || !columns
                    .iter()
                    .any(|c| c.id == *id && !c.nullable && c.kind == Kind::Int)
            {
                return Err(INVALID);
            }
        }
        Ok(Table {
            rename_from: self.rename_from,
            id: self.id,
            logical: self.logical,
            physical: self.physical,
            primary_key: self.primary_key,
            columns,
        })
    }
}

impl CatalogSnapshot {
    pub fn parse(input: &str) -> Result<Self> {
        if input.len() > MAX_BYTES {
            return Err(INVALID);
        }
        let file: File = toml::from_str(input).map_err(|_| INVALID)?;
        if !matches!(file.format, 1..=10)
            || (file.format == 1 && file.joins.is_some())
            || file.profile != CATALOG_MAPPING_VERSION
            || file.database.id == 0
            || file.database.name != "Sales"
            || file.role.id == 0
            || !physical(&file.role.postgres)
            || !(1..=64).contains(&file.tables.len())
        {
            return Err(INVALID);
        }
        let mut table_ids = HashSet::new();
        let mut column_ids = HashSet::new();
        let mut names = HashSet::new();
        let mut relations = HashSet::new();
        let mut tables = Vec::new();
        for raw in file.tables {
            let table = raw.validate(file.format, &mut column_ids)?;
            if !table_ids.insert(table.id)
                || !names.insert(table.logical.each_ref().map(|s| s.to_ascii_lowercase()))
                || !relations.insert(table.physical.clone())
            {
                return Err(INVALID);
            }
            tables.push(table);
        }
        // Versions four and later use a single ID namespace for all dependencies.
        if matches!(file.format, 4..=10)
            && (!table_ids.is_disjoint(&column_ids)
                || file.database.id == file.role.id
                || [file.database.id, file.role.id]
                    .iter()
                    .any(|id| table_ids.contains(id) || column_ids.contains(id)))
        {
            return Err(INVALID);
        }
        tables.sort_by(|a, b| a.physical.cmp(&b.physical));
        let mut joins = Vec::new();
        for JoinSpec { from, to } in file.joins.unwrap_or_default() {
            if (from[0] == to[0] && (!matches!(file.format, 4..=10) || from[1] == to[1]))
                || !tables.iter().any(|t| {
                    t.id == from[0]
                        && t.columns
                            .iter()
                            .any(|c| c.id == from[1] && c.kind == Kind::Int)
                })
                || !tables
                    .iter()
                    .any(|t| t.id == to[0] && t.primary_key == [to[1]])
            {
                return Err(INVALID);
            }
            joins.push((from, to));
        }
        joins.sort_unstable();
        if joins.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(INVALID);
        }
        let digest = fingerprint(file.format, &file.database, &file.role, &tables, &joins);
        let mut snapshot = Self {
            format: file.format,
            epoch: 1,
            database_id: file.database.id,
            role_id: file.role.id,
            joins,
            retired: HashSet::new(),
            role: file.role.postgres,
            tables,
            digest,
        };
        snapshot.remember_renames()?;
        Ok(snapshot)
    }

    pub fn format(&self) -> u32 {
        self.format
    }
    pub fn epoch(&self) -> u64 {
        self.epoch
    }
    pub fn joins(&self) -> &[Join] {
        &self.joins
    }

    pub fn tables(&self) -> &[Table] {
        &self.tables
    }
    pub fn digest(&self) -> [u8; 32] {
        self.digest
    }
    pub fn role(&self) -> &str {
        &self.role
    }

    pub fn table(&self, schema: &str, name: &str) -> Option<&Table> {
        self.tables.iter().find(|t| {
            t.logical[0].eq_ignore_ascii_case(schema) && t.logical[1].eq_ignore_ascii_case(name)
        })
    }

    pub fn by_id(&self, id: u32) -> Option<&Table> {
        self.tables.iter().find(|t| t.id == id)
    }
}

// Canonical representation, independent of TOML whitespace, field order and
// declaration order. Key order is significant. Bump the domain on policy changes.
fn fingerprint(
    format: u32,
    db: &Database,
    role: &Role,
    tables: &[Table],
    joins: &[Join],
) -> [u8; 32] {
    fn string(hash: &mut Sha256, value: &str) {
        hash.update((value.len() as u32).to_be_bytes());
        hash.update(value.as_bytes());
    }
    let mut hash = Sha256::new();
    if format == 1 {
        hash.update(b"catalog-v1:1:select:int4:bool:varchar50:default:project");
    } else if format == 10 {
        hash.update(
            b"catalog-v1:10:select:typed:default:project:eq_cs_as_space:directed-fk:scoped:paged:ordinal-prefix:read:blocks:date-decimal:int-list",
        );
    } else if format == 9 {
        hash.update(
            b"catalog-v1:9:select:typed:default:project:eq_cs_as_space:directed-fk:scoped:paged:ordinal-prefix:read:blocks:date-decimal",
        );
    } else if format == 8 {
        hash.update(
            b"catalog-v1:8:select:typed:default:project:eq_cs_as_space:directed-fk:scoped:paged:ordinal-prefix:read:blocks",
        );
    } else if format == 7 {
        hash.update(
            b"catalog-v1:7:select:typed:default:project:eq_cs_as_space:directed-fk:scoped:paged:ordinal-prefix:read",
        );
    } else if format == 6 {
        hash.update(
            b"catalog-v1:6:select:typed:default:project:eq_cs_as_space:directed-fk:scoped:paged",
        );
    } else if format == 5 {
        hash.update(b"catalog-v1:5:select:typed:default:project:eq_cs_as_space:directed-fk:scoped");
    } else if format == 4 {
        hash.update(b"catalog-v1:4:select:typed:default:project:eq_cs_as_space:directed-fk");
    } else if format == 3 {
        hash.update(b"catalog-v1:3:select:typed:default:project:eq_cs_as_space:fk-pk");
    } else {
        hash.update(
            b"catalog-v1:2:select:int4:bool:varchar50:default:project:eq_cs_as_space:fk-pk",
        );
    }
    hash.update(db.id.to_be_bytes());
    string(&mut hash, &db.name);
    hash.update(role.id.to_be_bytes());
    string(&mut hash, &role.postgres);
    hash.update((tables.len() as u32).to_be_bytes());
    for table in tables {
        hash.update(table.id.to_be_bytes());
        for name in table.logical.iter().chain(&table.physical) {
            string(&mut hash, name);
        }
        hash.update((table.primary_key.len() as u32).to_be_bytes());
        for key in &table.primary_key {
            hash.update(key.to_be_bytes());
        }
        hash.update((table.columns.len() as u32).to_be_bytes());
        for c in &table.columns {
            hash.update(c.id.to_be_bytes());
            string(&mut hash, &c.name);
            string(&mut hash, &c.column);
            let tag = types::tag(c.kind);
            if matches!(format, 3..=10) {
                hash.update(tag);
            } else {
                hash.update([tag[0]]);
            }
            hash.update([c.nullable as u8]);
            if format >= 2 {
                hash.update([c.text_equality as u8]);
            }
            if format >= 7 {
                hash.update([c.ordinal_prefix as u8]);
            }
        }
    }
    if format >= 2 {
        hash.update((joins.len() as u32).to_be_bytes());
        for (from, to) in joins {
            for id in from.iter().chain(to) {
                hash.update(id.to_be_bytes())
            }
        }
    }
    hash.finalize().into()
}

mod reload;
mod types;

#[cfg(test)]
mod tests;
