//! Immutable, explicitly approved mappings for the read-only catalog profile.
//! PostgreSQL verifies this description before the server accepts connections.
use posql_core::{CATALOG_MAPPING_VERSION, Kind};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::collections::HashSet;

pub const MAX_BYTES: usize = 256 * 1024;
const INVALID: &str = "Invalid catalog";
type Result<T> = std::result::Result<T, &'static str>;

#[derive(Debug)]
pub struct CatalogSnapshot {
    role: String,
    tables: Vec<Table>,
    digest: [u8; 32],
}

#[derive(Debug)]
pub struct Table {
    pub id: u32,
    pub logical: [String; 2],
    pub physical: [String; 2],
    pub primary_key: Vec<u32>,
    pub columns: Vec<MappedColumn>,
}

#[derive(Debug)]
pub struct MappedColumn {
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
    id: u32,
    name: String,
    column: String,
    pg: String,
    tds: String,
    nullable: bool,
    collation: Option<String>,
    text_ops: Option<String>,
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
    fn validate(self) -> Result<MappedColumn> {
        if self.id == 0 || !logical(&self.name) || !physical(&self.column) {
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
            ("varchar(50)", "nvarchar(50)", Some("pg_catalog.default"), Some("project")) => {
                Kind::NVarChar
            }
            _ => return Err(INVALID),
        };
        Ok(MappedColumn {
            id: self.id,
            name: self.name,
            column: self.column,
            kind,
            nullable: self.nullable,
        })
    }
}

impl TableSpec {
    fn validate(self, column_ids: &mut HashSet<u32>) -> Result<Table> {
        if self.id == 0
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
            let c = raw.validate()?;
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
        if file.format != 1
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
            let table = raw.validate(&mut column_ids)?;
            if !table_ids.insert(table.id)
                || !names.insert(table.logical.each_ref().map(|s| s.to_ascii_lowercase()))
                || !relations.insert(table.physical.clone())
            {
                return Err(INVALID);
            }
            tables.push(table);
        }
        tables.sort_by(|a, b| a.physical.cmp(&b.physical));
        let digest = fingerprint(&file.database, &file.role, &tables);
        Ok(Self {
            role: file.role.postgres,
            tables,
            digest,
        })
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
fn fingerprint(db: &Database, role: &Role, tables: &[Table]) -> [u8; 32] {
    fn string(hash: &mut Sha256, value: &str) {
        hash.update((value.len() as u32).to_be_bytes());
        hash.update(value.as_bytes());
    }
    let mut hash = Sha256::new();
    hash.update(b"catalog-v1:1:select:int4:bool:varchar50:default:project");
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
            let kind = match c.kind {
                Kind::Int => 1,
                Kind::Bit => 2,
                Kind::NVarChar => 3,
            };
            hash.update([kind, c.nullable as u8]);
        }
    }
    hash.finalize().into()
}

#[cfg(test)]
mod tests;
