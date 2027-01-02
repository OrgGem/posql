//! One read-only PostgreSQL connection per TDS session. Only execute plans
//! from the PoSQL compiler. The Backend owns the transport policy.
mod backend;
mod catalog;
#[cfg(all(test, feature = "catalog-lab"))]
mod catalog_lab;
mod codec;
mod domains;
#[cfg(test)]
mod pagination;
mod prepared;
mod profile;
#[cfg(test)]
mod sales;
mod transaction;

pub use backend::Backend;
use codec::physical_type;
use posql_catalog::CatalogSnapshot;
use postgres_native_tls::MakeTlsConnector;
use prepared::{Prepared, Relations};
use profile::Profile;
use std::sync::Arc;
use transaction::{Cleanup, ReadTransaction};

use futures_util::{Stream, StreamExt, TryStreamExt, pin_mut};
use posql_core::{Column, Kind, MAX_ROWS, OutputOrigin, QueryPlan, Source, SqlProfile, Value};
use tokio::{
    runtime::Handle,
    sync::mpsc::{Sender, error::TrySendError},
    task::JoinHandle,
    time::{Duration, timeout},
};
use tokio_postgres::{Client, GenericClient, NoTls, Row, Statement, types::Type};

const MAX_ROW_BYTES: usize = 1 << 20;
const MAX_NAME_UNITS: usize = 50;
const MISMATCH: &str = "Unexpected PostgreSQL result type";
const CLOSED: &str = "Result consumer disconnected";
const TOO_LARGE: &str = "Result exceeds the PoC limit";

pub struct Session {
    client: Arc<Client>,
    runtime: Handle,
    cleanup: Cleanup,
    #[cfg(all(test, feature = "catalog-lab"))]
    lifecycle: Option<transaction::Lifecycle>,
    driver: JoinHandle<()>,
    sql_profile: SqlProfile,
    catalog: Option<Arc<CatalogSnapshot>>,
    tls: Option<MakeTlsConnector>,
    prepared: Prepared,
    profiling: bool,
}

impl Drop for Session {
    fn drop(&mut self) {
        // Never leave a connection task detached if the frontend disappears.
        if let Cleanup::Pending(task) = &self.cleanup {
            task.abort();
        }
        self.driver.abort();
    }
}

impl Session {
    pub async fn connect(backend: &Backend) -> Result<Self, &'static str> {
        // Config::connect_timeout applies to individual socket attempts only.
        timeout(Duration::from_secs(5), Self::open(backend))
            .await
            .map_err(|_| "PostgreSQL session setup timed out")?
    }

    async fn open(backend: &Backend) -> Result<Self, &'static str> {
        let (client, driver) = backend.open().await?;
        let session = Self {
            client: Arc::new(client),
            runtime: Handle::current(),
            cleanup: Cleanup::Idle,
            #[cfg(all(test, feature = "catalog-lab"))]
            lifecycle: None,
            driver,
            sql_profile: backend.sql_profile,
            catalog: backend.catalog.clone(),
            tls: backend.tls.clone(),
            prepared: Prepared::default(),
            profiling: std::env::var("POSQL_PROFILE").as_deref() == Ok("1"),
        };
        session
            .client
            .batch_execute(
                "SET default_transaction_read_only = on;
                 SET search_path TO pg_catalog;
                 SET DateStyle TO 'ISO, YMD';
                 SET quote_all_identifiers TO off;
                 SET statement_timeout = '5s';",
            )
            .await
            .map_err(|_| "PostgreSQL session setup failed")?;
        Ok(session)
    }

    /// CancelToken preserves the original socket address, hostname and SSL
    /// mode. Never retry a failed TLS cancellation with a plaintext connection.
    pub async fn cancel(&self) -> Result<(), &'static str> {
        let token = self.client.cancel_token();
        match &self.tls {
            Some(tls) => token.cancel_query(tls.clone()).await,
            None => token.cancel_query(NoTls).await,
        }
        .map_err(|_| "PostgreSQL cancellation failed")
    }

    /// The consumer must drain the channel concurrently. Only a successful
    /// return confirms completion; individual rows can precede a late error.
    pub async fn execute(
        &mut self,
        plan: &QueryPlan,
        output: Sender<Vec<Value>>,
    ) -> Result<usize, &'static str> {
        // Only restore statements on success. Any error or dropped future
        // invalidates both, without retrying a possibly partially sent result.
        let mut prepared = std::mem::take(&mut self.prepared);
        if let Err(error) = self.cleanup.wait().await {
            self.driver.abort();
            return Err(error);
        }
        if !allowed(
            self.sql_profile,
            self.catalog.as_deref(),
            plan.source,
            plan.mapping_version,
        ) {
            return Err(MISMATCH);
        }
        let lists = catalog::validate(self.catalog.as_deref(), plan)?;
        let mut profile = Profile::new(self.profiling);
        let count = if plan.source != Source::NoTable {
            let (tx, relations) = self
                .checked_tables(Some(plan), &mut prepared.catalog, &mut profile)
                .await?;
            #[cfg(all(test, feature = "catalog-lab"))]
            tx.gate("LOCKED").await;
            let count = read_rows(
                tx.client(),
                plan,
                &output,
                lists,
                Some(relations),
                &mut prepared,
                &mut profile,
            )
            .await;
            let start = profile.elapsed();
            let count = tx.finish(count).await?;
            profile.commit = profile.elapsed() - start;
            count
        } else {
            read_rows(
                self.client.as_ref(),
                plan,
                &output,
                lists,
                None,
                &mut prepared,
                &mut profile,
            )
            .await?
        };
        self.prepared = prepared;
        profile.report(count);
        Ok(count)
    }

    async fn checked_tables(
        &mut self,
        plan: Option<&QueryPlan>,
        catalog: &mut Option<(Source, Statement)>,
        profile: &mut Profile,
    ) -> Result<(ReadTransaction<'_>, catalog::Checked), &'static str> {
        let snapshot = self.catalog.clone();
        let sql_profile = self.sql_profile;
        let tx = ReadTransaction::new(self);
        #[cfg(all(test, feature = "catalog-lab"))]
        tx.gate("BEGIN").await;
        let result = match (snapshot.as_deref(), plan) {
            (Some(snapshot), Some(plan)) => {
                catalog::begin_locked(tx.client(), snapshot, plan, catalog, profile).await
            }
            // Catalog probes use catalog::probe to check the entire snapshot.
            (Some(_), None) => Err(MISMATCH),
            (None, plan) => {
                let source = plan.map_or(
                    match sql_profile {
                        SqlProfile::CustomersV1 => Source::Customers,
                        SqlProfile::SalesV2 => Source::CustomersOrders,
                    },
                    |plan| plan.source,
                );
                begin_locked(tx.client(), source, catalog, profile)
                    .await
                    .map(catalog::Checked::legacy)
            }
        };
        match result {
            Ok(relations) => Ok((tx, relations)),
            Err(error) => tx.finish(Err(error)).await,
        }
    }
}

async fn begin_locked(
    client: &Client,
    source: Source,
    catalog: &mut Option<(Source, Statement)>,
    profile: &mut Profile,
) -> Result<Relations, &'static str> {
    // PostgreSQL locks the listed tables in order. Customers-only reads
    // never touch Orders, even on a SalesV2 connection.
    let (lock_sql, check_sql) = match source {
        Source::NoTable | Source::Catalog { .. } => return Err(MISMATCH),
        Source::Customers => (
            "BEGIN READ ONLY; LOCK TABLE ONLY public.customers IN ACCESS SHARE MODE",
            CHECK_CUSTOMERS,
        ),
        Source::CustomersOrders => (
            "BEGIN READ ONLY; LOCK TABLE ONLY public.customers, ONLY public.orders IN ACCESS SHARE MODE",
            CHECK_SALES.as_str(),
        ),
    };
    // Even an unprojected column can change the semantics of WHERE or
    // ORDER BY. Hold the lock through execution so DDL cannot race the check.
    // The first batch and the catalog request are sent in first-poll
    // order. A failed lock aborts the transaction. Never submit a data
    // SELECT before BOTH checks succeed.
    let catalog_hit = matches!(catalog, Some((cached, _)) if *cached == source);
    profile.catalog_hit = catalog_hit;
    let lock = async {
        let result = client.batch_execute(lock_sql).await;
        // BEGIN is part of lock_us. begin_us remains zero.
        profile.lock = profile.elapsed();
        result
    };
    let check = async {
        if !catalog_hit {
            *catalog = Some((
                source,
                client
                    .prepare_typed(check_sql, &[Type::INT4])
                    .await
                    .map_err(|_| MISMATCH)?,
            ));
        }
        let (_, statement) = catalog.as_ref().ok_or(MISMATCH)?;
        let max_units = MAX_NAME_UNITS as i32;
        client
            .query_one(statement, &[&max_units])
            .await
            .map_err(|_| MISMATCH)
    };
    let (locked, result) = tokio::join!(biased; lock, check);
    profile.catalog = profile.elapsed() - profile.lock;
    locked.map_err(|error| match error.code() {
        Some(&tokio_postgres::error::SqlState::QUERY_CANCELED) => {
            "PostgreSQL lock wait cancelled or timed out"
        }
        Some(&tokio_postgres::error::SqlState::INSUFFICIENT_PRIVILEGE) => {
            "PostgreSQL table access denied"
        }
        _ => "PostgreSQL table lock failed",
    })?;
    let row = result?;
    if !row.try_get::<_, bool>(0).map_err(|_| MISMATCH)? {
        return Err("PostgreSQL schema or permissions mismatch");
    }
    let customers = row.try_get(1).map_err(|_| MISMATCH)?;
    let orders = if source == Source::CustomersOrders {
        Some(row.try_get(2).map_err(|_| MISMATCH)?)
    } else {
        None
    };
    Ok(Relations::legacy(customers, orders))
}

fn allowed(
    profile: SqlProfile,
    catalog: Option<&CatalogSnapshot>,
    source: Source,
    mapping: &str,
) -> bool {
    if let Some(snapshot) = catalog {
        return mapping == posql_core::CATALOG_MAPPING_VERSION
            && matches!(source, Source::Catalog { table_id, digest }
                if snapshot.digest() == digest && snapshot.by_id(table_id).is_some());
    }
    match source {
        Source::Catalog { .. } => false,
        Source::NoTable | Source::Customers => mapping == posql_core::MAPPING_VERSION,
        Source::CustomersOrders => {
            profile == SqlProfile::SalesV2 && mapping == posql_core::SALES_MAPPING_VERSION
        }
    }
}

// Resolve the current relation every execution. A regclass literal in a
// prepared statement could retain the old OID after a rename and replacement.
// Column names are unique on a relation. Ignore unrelated, unmapped columns.
const CHECK_CUSTOMERS: &str = "
    SELECT count(*) = 3
      AND EXISTS (
        SELECT 1 FROM pg_catalog.pg_roles AS r
        WHERE r.rolname = current_user
          AND NOT (r.rolsuper OR r.rolcreaterole OR r.rolcreatedb
                   OR r.rolreplication OR r.rolbypassrls)
      )
      AND has_schema_privilege('public', 'USAGE')
      AND NOT has_schema_privilege('public', 'CREATE')
      AND has_database_privilege(current_database(), 'CONNECT')
      AND NOT has_database_privilege(current_database(), 'CREATE')
      AND has_table_privilege('public.customers', 'SELECT')
      AND NOT has_table_privilege('public.customers', 'DELETE, TRUNCATE, TRIGGER')
      AND NOT has_any_column_privilege('public.customers', 'INSERT, UPDATE, REFERENCES'),
      pg_catalog.to_regclass('public.customers')::oid
    FROM pg_catalog.pg_attribute AS a
    JOIN pg_catalog.pg_class AS t ON t.oid = a.attrelid AND t.relkind = 'r'
    WHERE a.attrelid = pg_catalog.to_regclass('public.customers')
      AND a.attnum > 0 AND NOT a.attisdropped
      AND (
        (a.attname = 'customer_id' AND a.atttypid = 'int4'::regtype AND a.attnotnull
         AND EXISTS (
            SELECT 1 FROM pg_catalog.pg_constraint AS c
            WHERE c.conrelid = a.attrelid AND c.contype = 'p'
              AND c.conkey = ARRAY[a.attnum]
         ))
        OR (a.attname = 'customer_name' AND a.atttypid = 'varchar'::regtype
            AND a.atttypmod = $1::int4 + 4 AND NOT a.attnotnull
            AND a.attcollation = 'pg_catalog.\"default\"'::regcollation)
        OR (a.attname = 'sort_key' AND a.atttypid = 'int4'::regtype AND NOT a.attnotnull)
      )";

// Only static catalog queries are composed here. CHECK_CUSTOMERS already
// checks the role, schema and database shared by both tables.
static CHECK_SALES: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| {
    format!(
        "
    SELECT c.valid AND o.valid, c.oid, o.oid
    FROM ({CHECK_CUSTOMERS}) AS c(valid, oid)
    CROSS JOIN (
        SELECT count(*) = 3
          AND has_table_privilege('public.orders', 'SELECT')
          AND NOT has_table_privilege('public.orders', 'DELETE, TRUNCATE, TRIGGER')
          AND NOT has_any_column_privilege('public.orders', 'INSERT, UPDATE, REFERENCES'),
          pg_catalog.to_regclass('public.orders')::oid
        FROM pg_catalog.pg_attribute AS a
        JOIN pg_catalog.pg_class AS t ON t.oid = a.attrelid AND t.relkind = 'r'
        WHERE a.attrelid = pg_catalog.to_regclass('public.orders')
          AND a.attnum > 0 AND NOT a.attisdropped
          AND (
            (a.attname = 'order_id' AND a.atttypid = 'int4'::regtype AND a.attnotnull
             AND EXISTS (
                SELECT 1 FROM pg_catalog.pg_constraint AS k
                WHERE k.conrelid = a.attrelid AND k.contype = 'p'
                  AND k.conkey = ARRAY[a.attnum]
             ))
            OR (a.attname = 'customer_id' AND a.atttypid = 'int4'::regtype AND a.attnotnull)
            OR (a.attname = 'is_paid' AND a.atttypid = 'bool'::regtype AND NOT a.attnotnull)
          )
    ) AS o(valid, oid)"
    )
});

/// Validate metadata even on zero-row results before sending the first row.
async fn read_rows(
    client: &impl GenericClient,
    plan: &QueryPlan,
    output: &Sender<Vec<Value>>,
    lists: Option<catalog::ListBinds>,
    relations: Option<catalog::Checked>,
    prepared: &mut Prepared,
    profile: &mut Profile,
) -> Result<usize, &'static str> {
    let start = profile.elapsed();
    let (statement, hit) = prepared.select(client, relations.as_ref(), plan).await?;
    profile.select_hit = hit;
    let typed_rows = if matches!(plan.source, Source::Catalog { .. }) {
        let checked = relations.as_ref().ok_or(MISMATCH)?;
        checked.check_origins(&statement)?;
        checked.typed_rows
    } else {
        false
    };
    if !catalog::check_types(plan, &statement) {
        return Err(MISMATCH);
    }
    let read_start = profile.elapsed();
    profile.prepare = read_start - start;
    let stream = match (lists, plan.catalog.as_deref()) {
        (Some(binds), _) => client.query_raw(&statement, binds.values()).await,
        (None, Some(spec)) => {
            client
                .query_raw(&statement, spec.params.iter().map(codec::Param))
                .await
        }
        (None, None) => client.query_raw(&statement, plan.params.iter()).await,
    }
    .map_err(|_| "PostgreSQL query failed")?;
    profile.stream_wait = profile.elapsed() - read_start;
    let mut budget = MAX_ROW_BYTES;
    let rows = stream.map(|row| row.map_err(|_| "PostgreSQL read failed"));
    // SQL Server exposes nullable metadata for both counts, but each
    // returned value is non-negative and non-NULL. GROUP BY may produce
    // several rows and HAVING can discard the one implicit global group.
    let counts: Vec<_> = plan
        .catalog
        .iter()
        .flat_map(|spec| spec.outputs.iter())
        .enumerate()
        .filter_map(|(i, origin)| {
            matches!(
                origin,
                OutputOrigin::CountStar
                    | OutputOrigin::Computed {
                        op: posql_core::ComputeOp::Count,
                        ..
                    }
            )
            .then_some(i)
        })
        .collect();
    let scoped_counts = relations
        .as_ref()
        .map(|r| r.scoped_counts.as_slice())
        .unwrap_or_default();
    let global_count = !counts.is_empty()
        && !plan
            .catalog
            .as_ref()
            .and_then(|spec| spec.relation.as_ref())
            .is_some_and(|r| r.grouped);
    // On the v7 read path EXISTS is a non-null scalar, even when its
    // verified child is empty. A PK lookup may legitimately yield zero.
    let spec = plan.catalog.as_deref();
    let scalar_exists = spec.and_then(|s| s.read.as_ref()).is_some_and(|r| {
        matches!(
            r.outputs
                .first()
                .and_then(|id| r.nodes.get(*id))
                .map(|n| &n.op),
            Some(posql_core::ReadOp::Exists { .. })
        )
    });
    let unique_lookup = spec
        .and_then(|s| s.page.as_ref())
        .is_some_and(|p| p.domain == posql_core::PageDomain::UniqueLookup);
    let at_most_one = global_count || scalar_exists || unique_lookup;
    let require_one = scalar_exists
        || (global_count && spec.is_some_and(|s| s.relation.is_none() || s.read.is_some()));
    let mut seen = false;
    let count = forward_rows(rows, output, profile, |row| {
        let values = if typed_rows {
            codec::decode_row(&row, &plan.columns, &mut budget)?
        } else {
            decode_row(&row, &plan.columns, &mut budget)?
        };
        if (at_most_one && seen)
            || counts
                .iter()
                .chain(scoped_counts)
                .any(|&i| !matches!(values.get(i), Some(Value::Int(0..))))
        {
            return Err(MISMATCH);
        }
        seen = true;
        Ok(values)
    })
    .await?;
    if require_one && !seen {
        return Err(MISMATCH);
    }
    profile.read = profile.elapsed() - read_start;
    Ok(count)
}

async fn forward_rows<R>(
    rows: impl Stream<Item = Result<R, &'static str>>,
    output: &Sender<Vec<Value>>,
    profile: &mut Profile,
    mut decode: impl FnMut(R) -> Result<Vec<Value>, &'static str>,
) -> Result<usize, &'static str> {
    let forward = async {
        pin_mut!(rows);
        let mut count = 0;
        // Keep all per-row Duration arithmetic off the normal path.
        let timed = profile.enabled();
        let mut mark = Duration::ZERO;
        loop {
            if timed {
                mark = profile.elapsed();
            }
            // Reserve available slots in one operation, but wait for only one
            // when full. Never poll PG without a slot or buffer a partial batch.
            let slots = match output.try_reserve_many(output.capacity().max(1)) {
                Ok(slots) => slots,
                Err(TrySendError::Full(())) => output.reserve_many(1).await.map_err(|_| CLOSED)?,
                Err(TrySendError::Closed(())) => return Err(CLOSED),
            };
            if timed {
                let reserved = profile.elapsed();
                profile.channel_wait += reserved - mark;
            }
            for slot in slots {
                if output.is_closed() {
                    return Err(CLOSED);
                }
                if timed {
                    mark = profile.elapsed();
                }
                let next = rows.try_next().await?;
                if timed {
                    let received = profile.elapsed();
                    profile.stream_wait += received - mark;
                    mark = received;
                }
                let Some(row) = next else {
                    return Ok(count);
                };
                let values = decode(row)?;
                if timed {
                    let decoded = profile.elapsed();
                    profile.decode += decoded - mark;
                    if count == 0 {
                        profile.first_row = decoded;
                    }
                }
                if count == MAX_ROWS {
                    return Err(TOO_LARGE);
                }
                slot.send(values);
                count += 1;
            }
        }
    };
    // Register one disconnect waiter per stream instead of per row.
    tokio::select! {
        biased;
        _ = output.closed() => Err(CLOSED),
        result = forward => result,
    }
}

fn decode_row(
    row: &Row,
    columns: &[Column],
    budget: &mut usize,
) -> Result<Vec<Value>, &'static str> {
    let mut values = Vec::with_capacity(columns.len());
    charge(budget, 1)?; // Row token
    for (index, col) in columns.iter().enumerate() {
        let value = match col.kind {
            Kind::Int => row
                .try_get::<_, Option<i32>>(index)
                .map_err(|_| MISMATCH)?
                .map(Value::Int)
                .unwrap_or(Value::Null),
            Kind::Bit => row
                .try_get::<_, Option<bool>>(index)
                .map_err(|_| MISMATCH)?
                .map(Value::Bit)
                .unwrap_or(Value::Null),
            Kind::NVarChar => decode_name(
                row.try_get::<_, Option<&str>>(index)
                    .map_err(|_| MISMATCH)?,
                budget,
            )?,
            _ => return Err(MISMATCH),
        };
        if matches!(value, Value::Null) && !col.nullable {
            return Err(MISMATCH);
        }
        // INTN uses up to five bytes. BITN reserves two bytes including
        // length. NVARCHAR carries a two-byte length in addition to text.
        charge(budget, if matches!(col.kind, Kind::Int) { 5 } else { 2 })?;
        values.push(value);
    }
    Ok(values)
}

fn decode_name(text: Option<&str>, budget: &mut usize) -> Result<Value, &'static str> {
    let Some(text) = text else {
        return Ok(Value::Null);
    };
    // PostgreSQL counts characters. SQL Server nvarchar(50) counts UTF-16 units.
    let units = if text.len() <= MAX_NAME_UNITS && text.is_ascii() {
        text.len()
    } else {
        text.encode_utf16().take(MAX_NAME_UNITS + 1).count()
    };
    if units > MAX_NAME_UNITS {
        return Err(MISMATCH);
    }
    charge(budget, 2 * units)?;
    Ok(Value::Text(text.to_owned()))
}

fn charge(budget: &mut usize, bytes: usize) -> Result<(), &'static str> {
    *budget = budget.checked_sub(bytes).ok_or(TOO_LARGE)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_and_mapping_must_match_the_session_profile() {
        use posql_core::{MAPPING_VERSION, SALES_MAPPING_VERSION};
        for profile in [SqlProfile::CustomersV1, SqlProfile::SalesV2] {
            for source in [Source::NoTable, Source::Customers, Source::CustomersOrders] {
                let sales = source == Source::CustomersOrders;
                assert_eq!(allowed(profile, None, source, MAPPING_VERSION), !sales);
                assert_eq!(
                    allowed(profile, None, source, SALES_MAPPING_VERSION),
                    sales && profile == SqlProfile::SalesV2
                );
                assert!(!allowed(profile, None, source, "unknown"));
            }
        }
    }

    async fn forward_decoded(
        rows: impl Stream<Item = Result<Vec<Value>, &'static str>>,
        output: &Sender<Vec<Value>>,
    ) -> Result<usize, &'static str> {
        forward_rows(rows, output, &mut Profile::default(), Ok).await
    }

    #[test]
    fn preserves_unicode_null_and_empty_string() {
        let mut budget = 6;
        assert_eq!(
            decode_name(Some("Huế"), &mut budget),
            Ok(Value::Text("Huế".into()))
        );
        assert_eq!(budget, 0);
        assert_eq!(decode_name(None, &mut budget), Ok(Value::Null));
        assert_eq!(
            decode_name(Some(""), &mut budget),
            Ok(Value::Text(String::new()))
        );
        assert_eq!(decode_name(Some("A"), &mut budget), Err(TOO_LARGE));
    }

    #[test]
    fn supplementary_characters_use_two_utf16_units_each() {
        let mut budget = 100;
        let at_limit = "🌏".repeat(25);
        assert_eq!(
            decode_name(Some(&at_limit), &mut budget),
            Ok(Value::Text(at_limit))
        );
        assert_eq!(budget, 0);
        assert_eq!(
            decode_name(Some(&"🌏".repeat(26)), &mut budget),
            Err(MISMATCH)
        );
    }

    #[test]
    fn ascii_and_multibyte_names_use_the_same_utf16_budget() {
        for text in ["a".repeat(50), "é".repeat(50), "🌊a".repeat(16) + "ab"] {
            let mut budget = 100;
            assert_eq!(
                decode_name(Some(&text), &mut budget),
                Ok(Value::Text(text.clone()))
            );
            assert_eq!(budget, 0);
            assert_eq!(decode_name(Some(&(text + "x")), &mut budget), Err(MISMATCH));
        }
    }

    #[tokio::test]
    async fn full_channel_pauses_source_until_the_consumer_reads() {
        use std::cell::Cell;
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let polled = Cell::new(0);
        let rows = futures_util::stream::iter((1..=2).map(|n| {
            polled.set(n);
            Ok(vec![Value::Int(n)])
        }));
        let send = forward_decoded(rows, &tx);
        pin_mut!(send);
        assert!(futures_util::poll!(&mut send).is_pending());
        assert_eq!(polled.get(), 1);
        assert_eq!(rx.recv().await, Some(vec![Value::Int(1)]));
        assert!(futures_util::poll!(&mut send).is_pending());
        assert_eq!(rx.recv().await, Some(vec![Value::Int(2)]));
        assert_eq!(send.await, Ok(2));
    }

    #[tokio::test]
    async fn a_single_free_slot_resumes_a_full_window() {
        for timed in [false, true] {
            let (tx, mut rx) = tokio::sync::mpsc::channel(8);
            let mut profile = Profile::new(timed);
            let rows = futures_util::stream::iter((1..=9).map(|n| Ok(vec![Value::Int(n)])));
            let send = forward_rows(rows, &tx, &mut profile, Ok);
            pin_mut!(send);
            assert!(futures_util::poll!(&mut send).is_pending());
            assert_eq!(rx.len(), 8);
            assert_eq!(rx.try_recv(), Ok(vec![Value::Int(1)]));
            assert!(futures_util::poll!(&mut send).is_pending());
            assert_eq!(rx.len(), 8);
            for n in 2..=9 {
                assert_eq!(rx.try_recv(), Ok(vec![Value::Int(n)]));
            }
            assert_eq!(send.await, Ok(9));
            assert_eq!(tx.capacity(), 8);
        }
    }

    #[tokio::test]
    async fn partial_window_delivers_immediately_and_releases_slots_on_drop() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        {
            let rows = futures_util::stream::iter([Ok(vec![Value::Int(1)])])
                .chain(futures_util::stream::pending());
            let send = forward_decoded(rows, &tx);
            pin_mut!(send);
            assert!(futures_util::poll!(&mut send).is_pending());
            assert_eq!(rx.try_recv(), Ok(vec![Value::Int(1)]));
        }
        assert_eq!(tx.capacity(), 8);
    }

    #[tokio::test]
    async fn disconnected_consumer_stops_pending_reader() {
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let send = forward_decoded(futures_util::stream::pending(), &tx);
        pin_mut!(send);
        assert!(futures_util::poll!(&mut send).is_pending());
        drop(rx);
        assert_eq!(send.await, Err(CLOSED));
    }

    #[tokio::test]
    async fn late_error_after_first_row_is_not_success() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(8);
        let rows = futures_util::stream::iter([Ok(vec![Value::Int(1)]), Err(MISMATCH)]);
        assert_eq!(forward_decoded(rows, &tx).await, Err(MISMATCH));
        assert_eq!(rx.try_recv().unwrap(), vec![Value::Int(1)]);
        assert!(rx.is_empty());
        assert_eq!(tx.capacity(), 8);
    }

    #[tokio::test]
    async fn row_limit_rejects_excess_instead_of_truncating() {
        for (n, result) in [(MAX_ROWS, Ok(MAX_ROWS)), (MAX_ROWS + 1, Err(TOO_LARGE))] {
            let (tx, mut rx) = tokio::sync::mpsc::channel(4);
            let rows = futures_util::stream::iter((0..n).map(|_| Ok(vec![Value::Null])));
            let consumer = async {
                let mut count = 0;
                while rx.recv().await.is_some() {
                    count += 1;
                }
                count
            };
            let producer = async move { forward_decoded(rows, &tx).await };
            assert_eq!(tokio::join!(producer, consumer), (result, MAX_ROWS));
        }
    }
}
