//! Validate catalog-v1 under the caller's real login, not an administrative role.
//! Only LOCK needs identifiers in the SQL text. All metadata inputs are binds.

use super::{MISMATCH, Profile, ReadTransaction, Relations, Session, physical_type};
use posql_catalog::{CatalogSnapshot, Table};
use posql_core::Source;
use tokio_postgres::{Client, Statement, types::Type};

const INVALID: &str = "PostgreSQL schema or permissions mismatch";

// Use relation names at execution time, never regclass constants folded at
// prepare time. Check every mapped column, including predicates and sort keys.
// PostgreSQL LOCK requires table SELECT. A write grant on ANY column, including
// an unmapped one, disqualifies this login. Inherited grants count too.
const CHECK: &str = r#"
    SELECT t.oid, a.attname::text, a.atttypid, a.atttypmod, NOT a.attnotnull,
           a.attcollation = 'pg_catalog."default"'::regcollation,
           cardinality(k.conkey), array_position(k.conkey, a.attnum)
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

fn lock_sql(tables: &[Table]) -> String {
    // The snapshot provides unique tables sorted by physical (schema, table).
    let names = tables
        .iter()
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
            &[Type::TEXT, Type::TEXT, Type::TEXT, Type::TEXT_ARRAY],
        )
        .await
        .map_err(|_| INVALID)
}

async fn verify(
    client: &Client,
    check: &Statement,
    role: &str,
    table: &Table,
) -> Result<u32, &'static str> {
    let [schema, name] = &table.physical;
    let names: Vec<_> = table.columns.iter().map(|c| c.column.as_str()).collect();
    let rows = client
        .query(check, &[schema, name, &role, &names])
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
    }
    Ok(oid)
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
        for table in snapshot.tables() {
            verify(client, &check, snapshot.role(), table).await?;
        }
        Ok(())
    }
    .await;
    tx.finish(result).await
}

/// Catalog-v1 plans reference exactly one table. The caller holds the
/// transaction until the last row and confirmation of COMMIT or ROLLBACK.
pub(super) async fn begin_locked(
    client: &Client,
    snapshot: &CatalogSnapshot,
    source: Source,
    cache: &mut Option<(Source, Statement)>,
    profile: &mut Profile,
) -> Result<Relations, &'static str> {
    let Source::Catalog { table_id, digest } = source else {
        return Err(MISMATCH);
    };
    let table = snapshot.by_id(table_id).ok_or(MISMATCH)?;
    client
        .batch_execute(&lock_sql(std::slice::from_ref(table)))
        .await
        .map_err(|_| INVALID)?;
    profile.lock = profile.elapsed();

    // The verifier's SQL and bind types are identical for every mapped table.
    profile.catalog_hit =
        matches!(cache, Some((Source::Catalog{digest: cached,..}, _)) if *cached == digest);
    if !profile.catalog_hit {
        *cache = Some((source, prepare(client).await?));
    }
    let (_, check) = cache.as_ref().ok_or(INVALID)?;
    let first = verify(client, check, snapshot.role(), table).await?;
    profile.catalog = profile.elapsed() - profile.lock;
    Ok(Relations {
        first,
        joined: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::allowed;
    use posql_core::{CATALOG_MAPPING_VERSION, MAPPING_VERSION, SqlProfile};

    const LAB: &str = include_str!("../../posql-catalog/src/lab.toml");

    #[test]
    fn locks_quote_both_components_and_follow_physical_order() {
        let input = LAB.replace(r#"["public", "regions"]"#, r#"['A.B', 'Mixed "Regions"']"#);
        let catalog = CatalogSnapshot::parse(&input).unwrap();
        assert_eq!(
            lock_sql(catalog.tables()),
            r#"BEGIN ISOLATION LEVEL READ COMMITTED READ ONLY; LOCK TABLE ONLY "A.B"."Mixed ""Regions""", ONLY "public"."customers" IN ACCESS SHARE MODE"#
        );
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
