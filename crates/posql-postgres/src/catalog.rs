//! Validate catalog-v1 under the caller's real login, not an administrative role.
//! Only LOCK needs identifiers in the SQL text. All metadata inputs are binds.

mod blocks;
mod paging;
mod read;
mod relational;
mod scoped;

use super::{MISMATCH, Profile, ReadTransaction, Relations, Session, physical_type};
use posql_catalog::{CatalogSnapshot, MappedColumn, Table};
use posql_core::{BindValue, ComputeOp, Kind, OutputOrigin, QueryPlan, Source};
use tokio_postgres::{Client, Statement, types::Type};

const INVALID: &str = "PostgreSQL schema or permissions mismatch";

// Use relation names at execution time, never regclass constants folded at
// prepare time. Check every mapped column, including predicates and sort keys.
// PostgreSQL LOCK requires table SELECT. A write grant on ANY column, including
// an unmapped one, disqualifies this login. Inherited grants count too.
const CHECK: &str = r#"
    SELECT t.oid, a.attname::text, a.atttypid, a.atttypmod, NOT a.attnotnull,
           a.attcollation = 'pg_catalog."default"'::regcollation,
           cardinality(k.conkey), array_position(k.conkey, a.attnum), a.attnum
    FROM pg_catalog.pg_namespace n
    JOIN pg_catalog.pg_class t ON t.relnamespace = n.oid
    JOIN pg_catalog.pg_constraint k ON k.conrelid = t.oid AND k.contype = 'p'
    JOIN pg_catalog.pg_attribute a ON a.attrelid = t.oid
    JOIN pg_catalog.unnest($4::text[]) WITH ORDINALITY AS requested(name, ord)
      ON a.attname::text = requested.name
    WHERE n.nspname::text = $1 AND t.relname::text = $2
      AND t.relkind = 'r' AND t.relpersistence = 'p' AND NOT t.relispartition
      AND NOT (t.relrowsecurity OR t.relforcerowsecurity)
      AND k.convalidated AND a.attnum > 0 AND NOT a.attisdropped
      AND CASE WHEN ($5::text[])[requested.ord] IS NULL THEN true ELSE
        current_setting('server_version_num')::int = 170012
        AND EXISTS (
          SELECT 1 FROM pg_catalog.pg_constraint c
          WHERE c.conrelid = t.oid AND c.contype = 'c' AND c.convalidated
            AND c.conkey = ARRAY[a.attnum]
            AND pg_catalog.pg_get_expr(c.conbin, c.conrelid, false) COLLATE "C" =
                replace(($5::text[])[requested.ord], '@col', quote_ident(a.attname))
            -- Built-ins pinned by PG have no dependency rows. Reject all
            -- recorded dependencies outside this exact physical column.
            AND NOT EXISTS (
              SELECT 1 FROM pg_catalog.pg_depend d
              WHERE d.classid = 'pg_catalog.pg_constraint'::regclass
                AND d.objid = c.oid
                AND (d.refclassid <> 'pg_catalog.pg_class'::regclass
                     OR d.refobjid <> t.oid OR d.refobjsubid <> a.attnum)
            )
        ) END
      AND current_user = session_user AND current_user::text = $3
      AND EXISTS (
        SELECT 1 FROM pg_catalog.pg_roles r
        WHERE r.rolname = current_user AND r.rolcanlogin
          AND NOT (r.rolsuper OR r.rolcreaterole OR r.rolcreatedb
                   OR r.rolreplication OR r.rolbypassrls)
      )
      AND has_database_privilege(current_database(), 'CONNECT')
      AND NOT has_database_privilege(current_database(), 'CREATE')
      AND has_schema_privilege(n.oid, 'USAGE')
      AND NOT has_schema_privilege(n.oid, 'CREATE')
      AND NOT pg_has_role(t.relowner, 'USAGE')
      AND has_table_privilege(t.oid, 'SELECT')
      AND NOT has_table_privilege(t.oid, 'DELETE, TRUNCATE, TRIGGER')
      AND NOT has_any_column_privilege(t.oid, 'INSERT, UPDATE, REFERENCES, SELECT WITH GRANT OPTION')
      AND CASE WHEN current_setting('server_version_num')::int >= 170000
               THEN NOT has_table_privilege(t.oid, 'MAINTAIN') ELSE true END
    ORDER BY requested.ord
"#;

fn lock_sql<'a>(tables: impl IntoIterator<Item = &'a Table>) -> String {
    // Lock order is independent of the logical FROM/JOIN order.
    let mut tables: Vec<_> = tables.into_iter().collect();
    tables.sort_unstable_by_key(|table| &table.physical);
    tables.dedup_by_key(|table| &table.physical);
    let names = tables
        .into_iter()
        .map(Table::quoted)
        .collect::<Vec<_>>()
        .join(", ONLY ");
    format!(
        "BEGIN ISOLATION LEVEL READ COMMITTED READ ONLY; LOCK TABLE ONLY {names} IN ACCESS SHARE MODE"
    )
}

async fn prepare(client: &Client) -> Result<Statement, &'static str> {
    client
        .prepare_typed(
            CHECK,
            &[
                Type::TEXT,
                Type::TEXT,
                Type::TEXT,
                Type::TEXT_ARRAY,
                Type::TEXT_ARRAY,
            ],
        )
        .await
        .map_err(|_| INVALID)
}

struct Verified<'a> {
    table: &'a Table,
    oid: u32,
    attnums: Vec<i16>,
}

impl Verified<'_> {
    fn column(&self, id: u32) -> Result<(&MappedColumn, i16), &'static str> {
        self.table
            .columns
            .iter()
            .zip(self.attnums.iter().copied())
            .find(|(column, _)| column.id == id)
            .ok_or(MISMATCH)
    }
}

async fn verify<'a>(
    client: &Client,
    check: &Statement,
    snapshot: &CatalogSnapshot,
    table: &'a Table,
) -> Result<Verified<'a>, &'static str> {
    let role = snapshot.role();
    let [schema, name] = &table.physical;
    let names: Vec<_> = table.columns.iter().map(|c| c.column.as_str()).collect();
    let proofs: Vec<_> = table
        .columns
        .iter()
        .map(|c| super::domains::required(c.kind))
        .collect();
    let rows = client
        .query(check, &[schema, name, &role, &names, &proofs])
        .await
        .map_err(|_| INVALID)?;
    if rows.len() != table.columns.len() {
        return Err(INVALID);
    }
    let oid: u32 = rows
        .first()
        .ok_or(INVALID)?
        .try_get(0)
        .map_err(|_| INVALID)?;
    let mut attnums = Vec::with_capacity(rows.len());
    for (row, mapped) in rows.iter().zip(&table.columns) {
        let (ty, typmod) = physical_type(mapped.kind);
        let key_position = table
            .primary_key
            .iter()
            .position(|&id| id == mapped.id)
            .map(|i| (i + 1) as i32);
        if row.try_get::<_, u32>(0).map_err(|_| INVALID)? != oid
            || row.try_get::<_, &str>(1).map_err(|_| INVALID)? != mapped.column
            || row.try_get::<_, u32>(2).map_err(|_| INVALID)? != ty.oid()
            || row.try_get::<_, i32>(3).map_err(|_| INVALID)? != typmod
            || row.try_get::<_, bool>(4).map_err(|_| INVALID)? != mapped.nullable
            || row.try_get::<_, bool>(5).map_err(|_| INVALID)? != (ty == Type::VARCHAR)
            || row.try_get::<_, i32>(6).map_err(|_| INVALID)? != table.primary_key.len() as i32
            || row.try_get::<_, Option<i32>>(7).map_err(|_| INVALID)? != key_position
        {
            return Err(INVALID);
        }
        attnums.push(row.try_get(8).map_err(|_| INVALID)?);
    }
    Ok(Verified {
        table,
        oid,
        attnums,
    })
}

// Check the exact directed, single-column relationship under the same locks
// as the column checks. Use the unnamed statement; never cache this decision.
async fn verify_fk(
    client: &Client,
    from: &Verified<'_>,
    to: &Verified<'_>,
    from_id: u32,
    to_id: u32,
) -> Result<(), &'static str> {
    let (fk, fk_num) = from.column(from_id)?;
    let (pk, pk_num) = to.column(to_id)?;
    // A self-reference is legitimate only between distinct columns of the
    // same configured table. Both still have to match the physical FK.
    if (from.oid == to.oid && (from.table.id != to.table.id || fk_num == pk_num))
        || fk.kind != Kind::Int
        || pk.kind != Kind::Int
        || to.table.primary_key != [to_id]
    {
        return Err(INVALID);
    }
    let check = client
        .query_typed_one(
            "SELECT EXISTS (
            SELECT 1 FROM pg_catalog.pg_constraint
            WHERE contype = 'f' AND convalidated
              AND conrelid = $1 AND conkey = ARRAY[$2]
              AND confrelid = $3 AND confkey = ARRAY[$4])",
            &[
                (&from.oid, Type::OID),
                (&fk_num, Type::INT2),
                (&to.oid, Type::OID),
                (&pk_num, Type::INT2),
            ],
        )
        .await
        .map_err(|_| INVALID)?;
    if check.try_get::<_, bool>(0).map_err(|_| INVALID)? {
        Ok(())
    } else {
        Err(INVALID)
    }
}

/// Validate the complete snapshot atomically for startup and readiness. Never
/// let the probe lend a permissions decision to another session.
pub(super) async fn probe(
    session: &mut Session,
    snapshot: &CatalogSnapshot,
) -> Result<(), &'static str> {
    let tx = ReadTransaction::new(session);
    let client = tx.client();
    let result = async {
        client
            .batch_execute(&lock_sql(snapshot.tables()))
            .await
            .map_err(|_| INVALID)?;
        let check = prepare(client).await?;
        let mut tables = std::collections::HashMap::new();
        for table in snapshot.tables() {
            tables.insert(table.id, verify(client, &check, snapshot, table).await?);
        }
        for &([from, fk], [to, pk]) in snapshot.joins() {
            verify_fk(
                client,
                tables.get(&from).ok_or(INVALID)?,
                tables.get(&to).ok_or(INVALID)?,
                fk,
                pk,
            )
            .await?;
        }
        Ok(())
    }
    .await;
    tx.finish(result).await
}

#[cfg(test)]
fn valid_plan(snapshot: Option<&CatalogSnapshot>, plan: &QueryPlan) -> bool {
    validate(snapshot, plan).is_ok()
}

pub(super) use read::ListBinds;

/// Run structural and collection-slot checks before opening the transaction.
/// Every request, including a cache hit, constructs its own array payloads.
pub(super) fn validate(
    snapshot: Option<&CatalogSnapshot>,
    plan: &QueryPlan,
) -> Result<Option<ListBinds>, &'static str> {
    if !valid_shape(snapshot, plan) {
        return Err(MISMATCH);
    }
    if let (Some(snapshot), Some(spec)) = (snapshot, plan.catalog.as_deref())
        && let Some(rel) = spec.relation.as_ref()
        && rel.collection_read
    {
        return ListBinds::decode(snapshot, spec, rel, &plan.columns).map(Some);
    }
    Ok(None)
}

fn valid_shape(snapshot: Option<&CatalogSnapshot>, plan: &QueryPlan) -> bool {
    match (snapshot, plan.catalog.as_deref()) {
        (Some(snapshot), Some(spec)) => {
            let typed = matches!(snapshot.format(), 3..=10);
            matches!(snapshot.format(), 2..=10)
                && plan.columns.iter().all(|c| c.kind.valid())
                && snapshot.epoch() == spec.epoch
                && match &spec.scoped {
                    Some(graph) => matches!(snapshot.format(), 5..=10)
                        && spec.relation.is_none()
                        && spec.join.is_none()
                        && graph.valid_shape()
                        && matches!(plan.source, Source::Catalog { table_id, .. }
                            if graph.tables.first() == Some(&table_id)),
                    None => !spec.outputs.iter().any(|o| matches!(o, OutputOrigin::Scoped { .. })),
                }
                // v4 and newer joins always carry occurrence dependencies, including
                // R06. Never downgrade an occurrence join to the older two-source path.
                && (!matches!(snapshot.format(), 4..=10) || spec.join.is_none())
                && spec.relation.as_ref().is_none_or(|r| {
                    matches!(snapshot.format(), 4..=10)
                        && r.valid_shape()
                        && matches!(plan.source, Source::Catalog { table_id, .. }
                            if r.tables.first() == Some(&table_id))
                })
                && plan.params.is_empty()
                && spec.params.len() <= 32
                && (typed || spec.dependencies.is_empty())
                && spec.dependencies.len() <= 256
                && spec
                    .params
                    .iter()
                    .all(|p| (typed || !matches!(p, BindValue::Typed(_))) && p.valid())
                && (1..=posql_core::MAX_COLUMNS).contains(&plan.columns.len())
                && spec.outputs.len() == plan.columns.len()
                && match &spec.blocks {
                    Some(graph) => matches!(snapshot.format(), 8..=10) && blocks::valid_shape(graph, spec, plan),
                    None => !spec.outputs.iter().any(|o| matches!(o, OutputOrigin::Block { .. })),
                }
                && match &spec.read {
                    Some(proof) => matches!(snapshot.format(), 7..=10) && read::valid_shape(spec, proof),
                    None => spec.page.as_ref().is_none_or(|page| {
                        matches!(snapshot.format(), 6..=10) && paging::valid_shape(page, spec)
                    }),
                }
                && read::valid_route(snapshot.format(), spec, &plan.columns)
        }
        (None, Some(_)) => false,
        (snapshot, None) => snapshot.is_none_or(|s| s.format() == 1),
    }
}

type Origin = (Option<u32>, Option<i16>);

pub(super) struct Checked {
    pub ids: Relations,
    // Includes non-projected inputs, in exact logical dependency order.
    pub physical: Vec<(u32, i16)>,
    pub typed_rows: bool,
    // Scalar and CTE counts are not global aggregates of the outer SELECT.
    pub scoped_counts: Vec<usize>,
    // Formats 2–10 declare a logical origin per column.
    origins: Option<Vec<Origin>>,
}

impl Checked {
    pub fn legacy(ids: Relations) -> Self {
        Self {
            ids,
            physical: Vec::new(),
            typed_rows: false,
            scoped_counts: Vec::new(),
            origins: None,
        }
    }

    fn with_dependencies(
        mut self,
        snapshot: &CatalogSnapshot,
        plan: &QueryPlan,
        sources: &[&Verified<'_>],
    ) -> Result<Self, &'static str> {
        if matches!(snapshot.format(), 8..=10) {
            let spec = plan.catalog.as_deref().ok_or(MISMATCH)?;
            for &(occ, id) in &spec.dependencies {
                let source = sources.get(usize::from(occ)).ok_or(MISMATCH)?;
                self.physical.push((source.oid, source.column(id)?.1));
            }
        }
        Ok(self)
    }

    pub fn check_origins(&self, statement: &Statement) -> Result<(), &'static str> {
        let mut actual = statement
            .columns()
            .iter()
            .map(|c| (c.table_oid(), c.column_id()));
        let matches = match &self.origins {
            Some(expected) => actual.eq(expected.iter().copied()),
            None => actual.all(|(oid, _)| oid == Some(self.ids.first())),
        };
        if matches { Ok(()) } else { Err(MISMATCH) }
    }
}

/// Check every column's storage type and modifier before reading the stream.
/// Computed text deliberately uses TEXT. CASE/COALESCE can lose typmod
/// in PostgreSQL, so their numeric/date precision is rechecked per value.
/// Format 9 arithmetic and DecimalCoalesce have explicit final casts.
/// Never relax their NUMERIC modifier check, even with no result rows.
pub(super) fn check_types(plan: &QueryPlan, statement: &Statement) -> bool {
    plan.columns.len() == statement.columns().len()
        && plan
            .columns
            .iter()
            .zip(statement.columns())
            .enumerate()
            .all(|(i, (column, actual))| {
                let computed = plan
                    .catalog
                    .as_ref()
                    .and_then(|p| p.outputs.get(i))
                    .and_then(|origin| match origin {
                        OutputOrigin::Computed { op, .. } => Some(*op),
                        _ => None,
                    });
                let (ty, modifier) = if computed.is_some() && column.kind.units().is_some() {
                    (Type::TEXT, -1)
                } else {
                    physical_type(column.kind)
                };
                *actual.type_() == ty
                    && (actual.type_modifier() == modifier
                        || (actual.type_modifier() == -1
                            && matches!(
                                computed,
                                Some(ComputeOp::Case | ComputeOp::IsNull | ComputeOp::Coalesce)
                            )
                            && matches!(ty, Type::NUMERIC | Type::TIMESTAMP)))
            })
}

fn distinct<T: PartialEq>(items: &[T]) -> bool {
    items
        .iter()
        .enumerate()
        .all(|(i, value)| !items[..i].contains(value))
}

// The compiler owns the typed scalar tree, including nullability of each
// CASE arm. PostgreSQL reports neither those arms nor their dependencies.
// Check all declared inputs and the independent output schema in both paths.
fn scalar(
    output: &OutputOrigin,
    dependencies: &std::collections::HashSet<(u8, u32)>,
    params: usize,
) -> bool {
    let OutputOrigin::Computed {
        op,
        kind,
        columns,
        slots,
        ..
    } = output
    else {
        return false;
    };
    if (columns.is_empty() && slots.is_empty())
        || columns.len() > dependencies.len()
        || !distinct(columns)
        || slots.len() > params
        || !distinct(slots)
        || columns.iter().any(|id| !dependencies.contains(id))
        || slots.iter().any(|n| !(1..=params).contains(n))
    {
        return false;
    }
    match op {
        ComputeOp::Add | ComputeOp::Subtract => matches!(kind, Kind::Int | Kind::BigInt),
        ComputeOp::Cast => matches!(
            kind,
            Kind::TinyInt
                | Kind::SmallInt
                | Kind::Int
                | Kind::BigInt
                | Kind::Bit
                | Kind::Decimal { .. }
        ),
        ComputeOp::Case | ComputeOp::IsNull => !matches!(kind, Kind::VarBinary(_)),
        ComputeOp::Coalesce => true,
        ComputeOp::Sum
        | ComputeOp::Avg
        | ComputeOp::Min
        | ComputeOp::Max
        | ComputeOp::Count
        | ComputeOp::SumOrZero
        | ComputeOp::DatePart(_)
        | ComputeOp::ToDate
        | ComputeOp::DateDiffDay
        | ComputeOp::ToDecimal
        | ComputeOp::DecimalAdd
        | ComputeOp::DecimalSub
        | ComputeOp::DecimalMul
        | ComputeOp::DecimalCoalesce
        | ComputeOp::Set => false,
    }
}

fn outputs(
    typed_rows: bool,
    plan: &QueryPlan,
    first: &Verified<'_>,
    second: Option<&Verified<'_>>,
) -> Result<Checked, &'static str> {
    let ids = Relations::legacy(first.oid, second.map(|t| t.oid));
    let Some(spec) = plan.catalog.as_deref() else {
        return Ok(Checked::legacy(ids));
    };
    let lookup = |occurrence, id| match occurrence {
        0 => first.column(id),
        1 => second.ok_or(MISMATCH)?.column(id),
        _ => Err(MISMATCH),
    };
    let mut seen = std::collections::HashSet::new();
    for &(occurrence, id) in &spec.dependencies {
        if !seen.insert((occurrence, id)) {
            return Err(MISMATCH);
        }
        lookup(occurrence, id)?;
    }
    if typed_rows
        && spec.join.is_some_and(|j| {
            !seen.contains(&(0, j.from_column)) || !seen.contains(&(1, j.to_column))
        })
    {
        return Err(MISMATCH);
    }
    let mut origins = Vec::with_capacity(plan.columns.len());
    for (output, column) in spec.outputs.iter().zip(&plan.columns) {
        match *output {
            OutputOrigin::Scoped { .. } | OutputOrigin::Block { .. } => return Err(MISMATCH),
            OutputOrigin::Computed { kind, nullable, .. } => {
                if !typed_rows
                    || second.is_some()
                    || kind != column.kind
                    || nullable != column.nullable
                    || !scalar(output, &seen, spec.params.len())
                {
                    return Err(MISMATCH);
                }
                origins.push((None, None));
            }
            OutputOrigin::Mapped {
                occurrence,
                column_id,
            } => {
                if typed_rows && !seen.contains(&(occurrence, column_id)) {
                    return Err(MISMATCH);
                }
                let table = match occurrence {
                    0 => first,
                    1 => second.ok_or(MISMATCH)?,
                    _ => return Err(MISMATCH),
                };
                let (mapped, attnum) = table.column(column_id)?;
                let extended = occurrence == 1 && spec.join.is_some_and(|j| j.left);
                if column.kind != mapped.kind || column.nullable != (mapped.nullable || extended) {
                    return Err(MISMATCH);
                }
                origins.push((Some(table.oid), Some(attnum)));
            }
            OutputOrigin::CountStar => {
                if second.is_some()
                    || plan.columns.len() != 1
                    || column.kind != Kind::Int
                    || !column.nullable
                {
                    return Err(MISMATCH);
                }
                origins.push((None, None));
            }
        }
    }
    Ok(Checked {
        physical: Vec::new(),
        typed_rows,
        scoped_counts: Vec::new(),
        ids,
        origins: Some(origins),
    })
}

/// Keep the transaction open until the final row and COMMIT or ROLLBACK.
pub(super) async fn begin_locked(
    client: &Client,
    snapshot: &CatalogSnapshot,
    plan: &QueryPlan,
    cache: &mut Option<(Source, Statement)>,
    profile: &mut Profile,
) -> Result<Checked, &'static str> {
    let source = plan.source;
    let Source::Catalog { table_id, digest } = source else {
        return Err(MISMATCH);
    };
    let table = snapshot.by_id(table_id).ok_or(MISMATCH)?;
    let join = plan.catalog.as_deref().and_then(|spec| spec.join);
    let joined = if let Some(join) = join {
        if join.table_id == table_id
            || !snapshot.joins().contains(&(
                [table_id, join.from_column],
                [join.table_id, join.to_column],
            ))
        {
            return Err(MISMATCH);
        }
        Some(snapshot.by_id(join.table_id).ok_or(MISMATCH)?)
    } else {
        None
    };
    let spec = plan.catalog.as_deref();
    let relation = spec.and_then(|spec| spec.relation.as_ref());
    let scoped = spec.and_then(|spec| spec.scoped.as_ref());
    let blocks = spec.and_then(|spec| spec.blocks.as_ref());
    let occurrences = relation
        .map(|rel| &rel.tables)
        .or_else(|| scoped.map(|graph| &graph.tables))
        .or_else(|| blocks.map(|graph| &graph.tables));
    let mut batch = if let Some(ids) = occurrences {
        let sources = ids
            .iter()
            .map(|id| snapshot.by_id(*id).ok_or(MISMATCH))
            .collect::<Result<Vec<_>, _>>()?;
        lock_sql(sources)
    } else {
        lock_sql(std::iter::once(table).chain(joined))
    };
    // Custom plans can substitute bound literals at planning time and
    // overflow while folding a CASE/COALESCE arm that no row will take.
    // These expressions may also occur inside WHERE or another expression,
    // so inspecting just the projection is insufficient. The compiler binds
    // all literals. Retain them as Params until the executor selects an arm.
    if (matches!(snapshot.format(), 4..=10) || (snapshot.format() == 3 && joined.is_none()))
        && plan.catalog.as_ref().is_some_and(|s| !s.params.is_empty())
    {
        batch.push_str("; SET LOCAL plan_cache_mode = force_generic_plan");
    }
    client.batch_execute(&batch).await.map_err(|_| INVALID)?;
    profile.lock = profile.elapsed();

    // The verifier's SQL and bind types are identical for every mapped table.
    profile.catalog_hit =
        matches!(cache, Some((Source::Catalog{digest: cached,..}, _)) if *cached == digest);
    if !profile.catalog_hit {
        *cache = Some((source, prepare(client).await?));
    }
    let (_, check) = cache.as_ref().ok_or(INVALID)?;
    if let Some(ids) = occurrences {
        // Verify each physical relation only once under the ordered locks,
        // including sources that PG could optimize away on an empty input.
        let mut physical = std::collections::HashMap::new();
        for &id in ids {
            if let std::collections::hash_map::Entry::Vacant(entry) = physical.entry(id) {
                let table = snapshot.by_id(id).ok_or(MISMATCH)?;
                entry.insert(verify(client, check, snapshot, table).await?);
            }
        }
        // Preserve logical occurrence order and repeated OIDs for the cache.
        let sources = ids.iter().map(|id| &physical[id]).collect::<Vec<_>>();
        let checked = match (relation, scoped, blocks) {
            (Some(rel), None, None) => {
                relational::verify_sources(client, &sources, snapshot, rel, plan).await?
            }
            (None, None, Some(graph)) => {
                blocks::verify_sources(client, &sources, snapshot, graph, plan).await?
            }
            (None, Some(graph), None) => {
                scoped::verify_sources(client, &sources, snapshot, graph, plan).await?
            }
            _ => return Err(MISMATCH),
        };
        if let Some(spec) = spec
            && spec.read.is_none()
            && let Some(page) = &spec.page
        {
            paging::verify_keys(page, spec, &sources)?;
        }
        profile.catalog = profile.elapsed() - profile.lock;
        return checked.with_dependencies(snapshot, plan, &sources);
    }
    let first = verify(client, check, snapshot, table).await?;
    let second = if let Some((table, join)) = joined.zip(join) {
        let second = verify(client, check, snapshot, table).await?;
        verify_fk(client, &first, &second, join.from_column, join.to_column).await?;
        Some(second)
    } else {
        None
    };
    profile.catalog = profile.elapsed() - profile.lock;
    outputs(
        matches!(snapshot.format(), 3..=10),
        plan,
        &first,
        second.as_ref(),
    )?
    .with_dependencies(snapshot, plan, &[&first])
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::allowed;
    use posql_core::{CATALOG_MAPPING_VERSION, MAPPING_VERSION, SqlProfile};

    const LAB: &str = include_str!("../../posql-catalog/src/lab.toml");

    #[test]
    fn previous_routes_on_format_eight_do_not_accept_block_origins() {
        let snapshot =
            CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v8.toml")).unwrap();
        for sql in [
            "SELECT a.Id,(SELECT COUNT(*) FROM dbo.Orders b WHERE b.CustomerId=a.Id) AS C FROM dbo.Customers a ORDER BY a.Id",
            "SELECT DISTINCT RegionId FROM dbo.Customers ORDER BY RegionId",
            "SELECT TOP(2) Id FROM dbo.Customers WHERE Id=1",
            "SELECT Id FROM dbo.Customers WHERE 1=1 ORDER BY Id",
        ] {
            let mut plan = posql_compiler::compile_catalog(&snapshot, sql, &[]).unwrap();
            assert!(valid_plan(Some(&snapshot), &plan), "{sql}");
            plan.catalog.as_mut().unwrap().outputs[0] = OutputOrigin::Block { ordinal: 0 };
            assert!(!valid_plan(Some(&snapshot), &plan));
        }
    }

    #[test]
    fn format_nine_preserves_previous_proofs_and_rejects_a_downgrade() {
        let v9 =
            CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v9.toml")).unwrap();
        for sql in [
            "SELECT Id, Price FROM dbo.Products WHERE Id <= @n ORDER BY Id",
            "SELECT c.Id, (SELECT COUNT(*) FROM dbo.Orders o WHERE o.CustomerId=c.Id) AS C FROM dbo.Customers c ORDER BY c.Id",
            "SELECT DISTINCT RegionId FROM dbo.Customers ORDER BY RegionId",
            "SELECT TOP(2) Id FROM dbo.Customers WHERE Id=1",
            "SELECT Id FROM dbo.Customers WHERE 1=1 ORDER BY Id",
        ] {
            let params = [("@n".into(), BindValue::Int(Some(4)))];
            let args = if sql.contains("@n") { &params[..] } else { &[] };
            let mut plan = posql_compiler::compile_catalog_typed(&v9, sql, args).unwrap();
            assert!(valid_plan(Some(&v9), &plan), "{sql}");
            plan.catalog.as_mut().unwrap().epoch += 1;
            assert!(!valid_plan(Some(&v9), &plan));
            plan.catalog = None;
            assert!(!valid_plan(Some(&v9), &plan));
        }
    }

    #[test]
    fn locks_quote_both_components_and_follow_physical_order() {
        let input = LAB.replace(r#"["public", "regions"]"#, r#"['A.B', 'Mixed "Regions"']"#);
        let catalog = CatalogSnapshot::parse(&input).unwrap();
        assert_eq!(
            lock_sql(catalog.tables().iter().rev()),
            lock_sql(catalog.tables())
        );
        assert_eq!(
            lock_sql(catalog.tables()),
            r#"BEGIN ISOLATION LEVEL READ COMMITTED READ ONLY; LOCK TABLE ONLY "A.B"."Mixed ""Regions""", ONLY "public"."customers" IN ACCESS SHARE MODE"#
        );
    }

    #[test]
    fn self_joins_lock_one_copy_of_each_relation() {
        let catalog = CatalogSnapshot::parse(LAB).unwrap();
        let tables = catalog.tables();
        assert_eq!(
            lock_sql(tables.iter().rev().chain(tables)),
            lock_sql(tables)
        );
    }

    #[test]
    fn r06_keeps_legacy_shape_only_before_format_four() {
        let sql = "SELECT c.Id,r.Id AS RegionId,r.Code,r.Active FROM dbo.Customers c
                 LEFT JOIN dbo.Regions r ON c.RegionId=r.Id WHERE c.Id <= @n ORDER BY c.Id";
        let compile = |catalog: &CatalogSnapshot| {
            posql_compiler::compile_catalog_typed(
                catalog,
                sql,
                &[("@n".into(), BindValue::Int(Some(4)))],
            )
            .unwrap()
        };
        let v3 =
            CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v3.toml")).unwrap();
        let old = compile(&v3);
        assert!(valid_plan(Some(&v3), &old));
        let edge = old.catalog.as_ref().unwrap().join.unwrap();
        let v4 =
            CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v4.toml")).unwrap();
        let mut plan = compile(&v4);
        assert!(valid_plan(Some(&v4), &plan));
        let spec = plan.catalog.as_ref().unwrap();
        assert!(spec.join.is_none());
        assert_eq!(spec.relation.as_ref().unwrap().tables, [10, 20]);
        plan.catalog.as_mut().unwrap().join = Some(edge);
        assert!(!valid_plan(Some(&v4), &plan));
        plan.catalog.as_mut().unwrap().relation = None;
        assert!(!valid_plan(Some(&v4), &plan));
    }

    #[test]
    fn format_six_keeps_unpaged_and_single_source_shapes() {
        let snapshot =
            CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v6.toml")).unwrap();
        for sql in [
            "SELECT TOP(1) Id FROM dbo.Customers ORDER BY Id",
            "SELECT o.Id,l.LineNo FROM dbo.Orders o INNER JOIN dbo.OrderLines l ON o.Id=l.OrderId",
            "SELECT o.Id FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE s.OrderId=o.Id)",
        ] {
            let plan = posql_compiler::compile_catalog_typed(&snapshot, sql, &[]).unwrap();
            assert!(valid_plan(Some(&snapshot), &plan));
            assert!(plan.catalog.as_ref().unwrap().page.is_none());
        }
    }

    #[test]
    fn format_seven_keeps_legacy_proofs_without_reusing_the_snapshot() {
        let v6 =
            CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v6.toml")).unwrap();
        let v7 =
            CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v7.toml")).unwrap();
        for sql in [
            "SELECT TOP (1) Id FROM dbo.Customers ORDER BY Id",
            "SELECT TOP (2) o.Id,l.LineNo FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId ORDER BY o.Id,l.LineNo",
            "SELECT o.Id FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE s.OrderId=o.Id)",
        ] {
            let compile =
                |catalog| posql_compiler::compile_catalog_typed(catalog, sql, &[]).unwrap();
            let plan = compile(&v7);
            assert!(valid_plan(Some(&v7), &plan));
            assert_ne!(plan.source, compile(&v6).source);
            assert!(plan.catalog.as_ref().unwrap().read.is_none());
        }
    }

    #[test]
    fn format_two_rejects_stale_epoch_mixed_binds_and_incomplete_origins() {
        let old = CatalogSnapshot::parse(LAB).unwrap();
        let current =
            CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v2.toml")).unwrap();
        let mut plan = posql_compiler::compile_catalog_typed(
            &current,
            "SELECT COUNT(*) FROM dbo.Customers",
            &[],
        )
        .unwrap();
        assert!(valid_plan(Some(&current), &plan));
        assert!(!valid_plan(Some(&old), &plan));
        assert!(!valid_plan(None, &plan));
        plan.params.push(Some(1));
        assert!(!valid_plan(Some(&current), &plan));
        plan.params.clear();
        plan.catalog.as_mut().unwrap().epoch += 1;
        assert!(!valid_plan(Some(&current), &plan));
        let spec = plan.catalog.as_mut().unwrap();
        spec.epoch = current.epoch();
        spec.outputs.clear();
        assert!(!valid_plan(Some(&current), &plan));
        plan.catalog = None;
        assert!(!valid_plan(Some(&current), &plan));
    }

    #[test]
    fn a_plan_must_belong_to_the_session_role_snapshot_and_table() {
        let catalog = CatalogSnapshot::parse(LAB).unwrap();
        let other = CatalogSnapshot::parse(&LAB.replace("posql_reader", "other_reader")).unwrap();
        let table_id = catalog.tables()[0].id;
        let digest = catalog.digest();
        let source = Source::Catalog { table_id, digest };
        for profile in [SqlProfile::CustomersV1, SqlProfile::SalesV2] {
            let accepts =
                |snapshot, source| allowed(profile, snapshot, source, CATALOG_MAPPING_VERSION);
            assert!(accepts(Some(&catalog), source));
            assert!(!accepts(None, source));
            assert!(!accepts(Some(&other), source));
            assert!(!accepts(
                Some(&catalog),
                Source::Catalog {
                    table_id: 0,
                    digest
                }
            ));
            assert!(!allowed(profile, Some(&catalog), source, MAPPING_VERSION));
            assert!(!allowed(
                profile,
                Some(&catalog),
                Source::Customers,
                MAPPING_VERSION
            ));
            assert!(!allowed(
                profile,
                Some(&catalog),
                Source::NoTable,
                MAPPING_VERSION
            ));
        }
    }
}
