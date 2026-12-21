//! One local PostgreSQL reader per TDS session. Only execute plans from the
//! PoSQL compiler. The server enforces loopback for this NoTls lab backend.

use futures_util::{Stream, StreamExt, TryStreamExt, pin_mut};
use posql_core::{Column, Kind, QueryPlan, Value};
use tokio::{sync::mpsc::Sender, task::JoinHandle};
use tokio_postgres::{CancelToken, Client, Config, GenericClient, NoTls, Row, types::Type};

const MAX_ROWS: usize = 1_000;
const MAX_ROW_BYTES: usize = 1 << 20;
const MAX_NAME_UNITS: usize = 50;
const MISMATCH: &str = "Unexpected PostgreSQL result type";
const CLOSED: &str = "Result consumer disconnected";
const TOO_LARGE: &str = "Result exceeds the PoC limit";

pub struct Session {
    client: Client,
    driver: JoinHandle<()>,
}

impl Drop for Session {
    fn drop(&mut self) {
        // Never leave a connection task detached if the frontend disappears.
        self.driver.abort();
    }
}

impl Session {
    pub async fn connect(config: &Config) -> Result<Self, &'static str> {
        let (client, connection) = config
            .connect(NoTls)
            .await
            .map_err(|_| "PostgreSQL connection failed")?;
        let driver = tokio::spawn(async move {
            // Failures surface via Client. Do not forward raw PostgreSQL errors.
            let _ = connection.await;
        });
        let session = Self { client, driver };
        session
            .client
            .batch_execute(
                "SET default_transaction_read_only = on;
                 SET search_path TO pg_catalog;
                 SET statement_timeout = '5s';",
            )
            .await
            .map_err(|_| "PostgreSQL session setup failed")?;
        Ok(session)
    }

    pub fn cancel_token(&self) -> CancelToken {
        self.client.cancel_token()
    }

    /// The consumer must drain the channel concurrently. Only a successful
    /// return confirms completion; individual rows can precede a late error.
    pub async fn execute(
        &mut self,
        plan: &QueryPlan,
        output: Sender<Vec<Value>>,
    ) -> Result<usize, &'static str> {
        if plan.mapping_version != posql_core::MAPPING_VERSION {
            return Err(MISMATCH);
        }
        if !plan.reads_customers {
            return read_rows(&self.client, plan, &output).await;
        }

        // Even an unprojected column can change the semantics of WHERE or
        // ORDER BY. Hold the lock through execution so DDL cannot race the check.
        let tx = self
            .client
            .build_transaction()
            .read_only(true)
            .start()
            .await
            .map_err(|_| "PostgreSQL transaction failed")?;
        tx.batch_execute("LOCK TABLE public.customers IN ACCESS SHARE MODE")
            .await
            .map_err(|error| match error.code() {
                Some(&tokio_postgres::error::SqlState::QUERY_CANCELED) => {
                    "PostgreSQL lock wait cancelled or timed out"
                }
                Some(&tokio_postgres::error::SqlState::INSUFFICIENT_PRIVILEGE) => {
                    "PostgreSQL table access denied"
                }
                _ => "PostgreSQL table lock failed",
            })?;
        let valid: bool = tx
            .query_one(CHECK_CUSTOMERS, &[&(MAX_NAME_UNITS as i32)])
            .await
            .map_err(|_| MISMATCH)?
            .try_get(0)
            .map_err(|_| MISMATCH)?;
        if !valid {
            return Err(MISMATCH);
        }

        let count = read_rows(&tx, plan, &output).await?;
        tx.commit()
            .await
            .map_err(|_| "PostgreSQL transaction failed")?;
        Ok(count)
    }
}

// Column names are unique on a relation. Ignore unrelated, unmapped columns.
const CHECK_CUSTOMERS: &str = "
    SELECT count(*) = 3
    FROM pg_catalog.pg_attribute AS a
    WHERE a.attrelid = 'public.customers'::regclass
      AND a.attnum > 0 AND NOT a.attisdropped
      AND (
        (a.attname = 'customer_id' AND a.atttypid = 'int4'::regtype AND a.attnotnull
         AND EXISTS (
            SELECT 1 FROM pg_catalog.pg_constraint AS c
            WHERE c.conrelid = a.attrelid AND c.contype = 'p'
              AND c.conkey = ARRAY[a.attnum]
         ))
        OR (a.attname = 'customer_name' AND a.atttypid = 'varchar'::regtype
            AND a.atttypmod = $1::int4 + 4 AND NOT a.attnotnull)
        OR (a.attname = 'sort_key' AND a.atttypid = 'int4'::regtype AND NOT a.attnotnull)
      )";

/// Validate metadata even on zero-row results before sending the first row.
async fn read_rows(
    client: &impl GenericClient,
    plan: &QueryPlan,
    output: &Sender<Vec<Value>>,
) -> Result<usize, &'static str> {
    let statement = client
        .prepare_typed(&plan.sql, &vec![Type::INT4; plan.params.len()])
        .await
        .map_err(|_| "PostgreSQL prepare failed")?;
    let actual = statement
        .columns()
        .iter()
        .map(|col| (col.type_().clone(), col.type_modifier()));
    if !plan.columns.iter().map(physical_type).eq(actual) {
        return Err(MISMATCH);
    }
    let stream = client
        .query_raw(&statement, plan.params.iter())
        .await
        .map_err(|_| "PostgreSQL query failed")?;
    let mut budget = MAX_ROW_BYTES;
    let rows = stream.map(|row| {
        let row = row.map_err(|_| "PostgreSQL read failed")?;
        decode_row(&row, &plan.columns, &mut budget)
    });
    forward_rows(rows, output).await
}

async fn forward_rows(
    rows: impl Stream<Item = Result<Vec<Value>, &'static str>>,
    output: &Sender<Vec<Value>>,
) -> Result<usize, &'static str> {
    pin_mut!(rows);
    let mut count = 0;
    loop {
        // Reserve before polling so a slow TDS client stops the PG reader.
        let slot = output.reserve().await.map_err(|_| CLOSED)?;
        let next = tokio::select! {
            biased;
            _ = output.closed() => return Err(CLOSED),
            row = rows.try_next() => row?,
        };
        let Some(values) = next else {
            return Ok(count);
        };
        if count == MAX_ROWS {
            return Err(TOO_LARGE);
        }
        slot.send(values);
        count += 1;
    }
}

fn physical_type(col: &Column) -> (Type, i32) {
    match col.kind {
        Kind::Int => (Type::INT4, -1),
        // PostgreSQL varchar typmod includes its 4-byte varlena header.
        Kind::NVarChar => (Type::VARCHAR, MAX_NAME_UNITS as i32 + 4),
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
            Kind::NVarChar => decode_name(
                row.try_get::<_, Option<&str>>(index)
                    .map_err(|_| MISMATCH)?,
                budget,
            )?,
        };
        if matches!(value, Value::Null) && !col.nullable {
            return Err(MISMATCH);
        }
        // intn uses up to five bytes. NVARCHAR carries a two-byte length.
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
    let units = text.encode_utf16().take(MAX_NAME_UNITS + 1).count();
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

    #[tokio::test]
    async fn full_channel_pauses_source_until_the_consumer_reads() {
        use std::cell::Cell;
        let (tx, mut rx) = tokio::sync::mpsc::channel(1);
        let polled = Cell::new(0);
        let rows = futures_util::stream::iter((1..=2).map(|n| {
            polled.set(n);
            Ok(vec![Value::Int(n)])
        }));
        let send = forward_rows(rows, &tx);
        pin_mut!(send);
        assert!(futures_util::poll!(&mut send).is_pending());
        assert_eq!(polled.get(), 1);
        assert_eq!(rx.recv().await, Some(vec![Value::Int(1)]));
        assert!(futures_util::poll!(&mut send).is_pending());
        assert_eq!(rx.recv().await, Some(vec![Value::Int(2)]));
        assert_eq!(send.await, Ok(2));
    }

    #[tokio::test]
    async fn disconnected_consumer_stops_pending_reader() {
        let (tx, rx) = tokio::sync::mpsc::channel(1);
        let send = forward_rows(futures_util::stream::pending(), &tx);
        pin_mut!(send);
        assert!(futures_util::poll!(&mut send).is_pending());
        drop(rx);
        assert_eq!(send.await, Err(CLOSED));
    }

    #[tokio::test]
    async fn late_error_after_first_row_is_not_success() {
        let (tx, mut rx) = tokio::sync::mpsc::channel(2);
        let rows = futures_util::stream::iter([Ok(vec![Value::Int(1)]), Err(MISMATCH)]);
        assert_eq!(forward_rows(rows, &tx).await, Err(MISMATCH));
        assert_eq!(rx.try_recv().unwrap(), vec![Value::Int(1)]);
        assert!(rx.is_empty());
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
            let producer = async move { forward_rows(rows, &tx).await };
            assert_eq!(tokio::join!(producer, consumer), (result, MAX_ROWS));
        }
    }
}
