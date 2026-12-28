//! Independent PostgreSQL reference in the disposable benchmark lab.
//! The expectation file carries values only. All SQL is compiled into this CLI.
use futures_util::future::try_join_all;
use postgres_native_tls::MakeTlsConnector;
use serde_json::{Value, json};
use std::{
    env,
    error::Error,
    fs,
    io::{self, Write},
    path::Path,
    time::{Duration, Instant},
};
use tokio_native_tls::native_tls::{Certificate, Protocol, TlsConnector};
use tokio_postgres::{
    Client, Config, Row, Statement,
    config::SslMode,
    types::{FromSql, Type},
};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

macro_rules! sql {
    ($id:literal) => {
        include_str!(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../tests/performance/fixtures/r",
            $id,
            ".sql"
        ))
    };
}

struct Case {
    sql: &'static str,
    unit: Option<i16>,
    args: Vec<i32>,
    labels: &'static [&'static str],
    expected: Vec<Vec<Value>>,
    bag: bool,
}

impl Case {
    fn load(code: &str, path: &Path) -> Result<Self> {
        let op = match code {
            "R06v3" => "R06",
            "R12v3" | "R12v4" | "R12v5" => "R12",
            "R16v4" | "R16v5" | "R16v6" => "R16",
            "R17v4" | "R17v5" => "R17",
            _ => code,
        };
        let sql = match op {
            "R06" => sql!("06"),
            "R12" => sql!("12"),
            "R15" => sql!("15"),
            "R16" => sql!("16"),
            "R17" => sql!("17"),
            "R18" => sql!("18"),
            "R19" => sql!("19"),
            "R20" => sql!("20"),
            "R21" => sql!("21"),
            "R22" => sql!("22"),
            "R23" => sql!("23"),
            "R24" => sql!("24"),
            "R25" => sql!("25"),
            "R26" => sql!("26"),
            "R27" => sql!("27"),
            "R28" => sql!("28"),
            "R29" => sql!("29"),
            "R30" => sql!("30"),
            "R31" => sql!("31"),
            "R32" => sql!("32"),
            "R33" => sql!("33"),
            "R34" => sql!("34"),
            "R35" => sql!("35"),
            "R36" => sql!("36"),
            "R37" => sql!("37"),
            "R38" => sql!("38"),
            "R39" => sql!("39"),
            "R40" => sql!("40"),
            "R41" => sql!("41"),
            "R42" => sql!("42"),
            "O42" => include_str!("../../../tests/performance/fixtures/o42.sql"),
            "T1" => include_str!("../../../tests/performance/fixtures/t1.sql"),
            "T2" => include_str!("../../../tests/performance/fixtures/t2.sql"),
            _ => return Err("unknown PG reference case".into()),
        };
        let mut item: Value = serde_json::from_slice(&fs::read(path)?)?;
        if item["id"].as_str() != Some(op) {
            return Err("PG reference case mismatch".into());
        }
        let labels: &[&str] = match op {
            "R35" | "R42" | "O42" => &["OrderId", "LineNo", "Quantity"],
            "R36" => &["CustomerId", "OrderId"],
            "R37" => &["OrderId", "PriorId"],
            "R38" => &["OrderId", "LineNo", "PaymentId"],
            "R39" => &["CustomerId", "Orders"],
            "R40" => &["PreviousOrderId"],
            "R41" => &["OrderId"],
            _ => &[],
        };
        let (unit, args) = if op == "R12" {
            let (unit, n): (i16, i32) = serde_json::from_value(item["args"].take())?;
            (Some(unit), vec![n])
        } else {
            let args: Vec<i32> = serde_json::from_value(item["args"].take())?;
            let arity = match op {
                "R36" | "R39" | "R41" | "R42" => 3,
                "R35" | "R37" | "R38" | "R40" | "O42" => 2,
                _ => 1,
            };
            if args.len() != arity
                || (!labels.is_empty()
                    && (args.iter().any(|v| *v < 0) || !(1..=1000).contains(&args[arity - 1])))
            {
                return Err("invalid PG reference arguments".into());
            }
            (None, args)
        };
        let mut expected: Vec<Vec<Value>> = serde_json::from_value(item["rows"].take())?;
        if expected.len() > 1000 {
            return Err("too many reference rows".into());
        }
        let bag = matches!(op, "R22" | "R23" | "R24" | "R25" | "R26");
        if bag {
            order_bag(&mut expected)?;
        }
        Ok(Self {
            sql,
            unit,
            args,
            labels,
            expected,
            bag,
        })
    }

    async fn read(&self, worker: &Worker) -> Result<u64> {
        let start = Instant::now();
        let stmt = &worker.statement;
        let rows = match (&self.unit, self.args.as_slice()) {
            (Some(unit), [n]) => worker.client.query(stmt, &[unit, n]).await,
            (None, [a]) => worker.client.query(stmt, &[a]).await,
            (None, [a, b]) => worker.client.query(stmt, &[a, b]).await,
            (None, [a, b, c]) => worker.client.query(stmt, &[a, b, c]).await,
            _ => return Err("unexpected PG reference arity".into()),
        }
        .map_err(|_| "PG reference execution failed")?;
        // Read all DataRows first. As for the external clients, comparison is
        // outside latency but included in whole-phase elapsed time and rate.
        let elapsed = start.elapsed().as_micros().max(1) as u64;
        if rows.len() != self.expected.len() {
            return Err("PG reference cardinality mismatch".into());
        }
        let mut values = rows.iter().map(fields).collect::<Result<Vec<_>>>()?;
        if self.bag {
            order_bag(&mut values)?;
        }
        if values != self.expected {
            return Err("PG reference data mismatch".into());
        }
        Ok(elapsed)
    }
}

fn order_bag(rows: &mut [Vec<Value>]) -> Result<()> {
    if rows
        .iter()
        .any(|r| r.len() != 1 || !(r[0].is_null() || r[0].is_i64()))
    {
        return Err("expected a bag of nullable integer keys".into());
    }
    rows.sort_unstable_by_key(|r| r[0].as_i64());
    Ok(())
}

// Preserve the declared scale and all 38 digits of the lab's NUMERIC
// values without converting through float or using a PoSQL decoder.
struct Decimal(String);
impl<'a> FromSql<'a> for Decimal {
    fn accepts(t: &Type) -> bool {
        *t == Type::NUMERIC
    }
    fn from_sql(
        _: &Type,
        raw: &'a [u8],
    ) -> std::result::Result<Self, Box<dyn Error + Send + Sync>> {
        decimal(raw)
            .map(Decimal)
            .ok_or_else(|| "invalid PG reference decimal".into())
    }
}

fn decimal(raw: &[u8]) -> Option<String> {
    let mut words = raw
        .chunks_exact(2)
        .map(|b| u16::from_be_bytes([b[0], b[1]]));
    let count = usize::from(words.next()?);
    let weight = i32::from(words.next()? as i16);
    let sign = match words.next()? {
        0 => "",
        0x4000 => "-",
        _ => return None,
    };
    let scale = u32::from(words.next()?);
    if raw.len() != 8 + count * 2 || count > 11 || !matches!(scale, 2 | 6) {
        return None;
    }
    let mut magnitude = 0_u128;
    for (i, digit) in words.enumerate() {
        if digit >= 10000 {
            return None;
        }
        let digit = u128::from(digit);
        let exponent = (weight - i as i32) * 4 + scale as i32;
        let factor = 10_u128.checked_pow(exponent.unsigned_abs())?;
        let term = if exponent >= 0 {
            digit.checked_mul(factor)?
        } else if digit.is_multiple_of(factor) {
            digit / factor
        } else {
            return None;
        };
        magnitude = magnitude.checked_add(term)?;
    }
    if magnitude >= 10_u128.pow(38) {
        return None;
    }
    let divisor = 10_u128.pow(scale);
    Some(format!(
        "{sign}{}.{:0width$}",
        magnitude / divisor,
        magnitude % divisor,
        width = scale as usize
    ))
}

fn fields(row: &Row) -> Result<Vec<Value>> {
    row.columns()
        .iter()
        .enumerate()
        .map(|(i, c)| {
            Ok(match *c.type_() {
                Type::INT2 => Value::from(row.try_get::<_, Option<i16>>(i)?),
                Type::INT4 => Value::from(row.try_get::<_, Option<i32>>(i)?),
                Type::INT8 => Value::from(row.try_get::<_, Option<i64>>(i)?.map(|v| v.to_string())),
                Type::VARCHAR | Type::TEXT => Value::from(row.try_get::<_, Option<&str>>(i)?),
                Type::BOOL => Value::from(row.try_get::<_, Option<bool>>(i)?),
                Type::NUMERIC => Value::from(row.try_get::<_, Option<Decimal>>(i)?.map(|v| v.0)),
                _ => return Err("unexpected PG reference type".into()),
            })
        })
        .collect()
}

struct Worker {
    client: Client,
    statement: Statement,
    cold_us: u64,
    samples: Vec<u64>,
}

impl Worker {
    async fn open(config: &Config, tls: MakeTlsConnector, case: &Case) -> Result<Self> {
        let (client, connection) = config
            .connect(tls)
            .await
            .map_err(|_| "PG reference unavailable")?;
        tokio::spawn(async move {
            let _ = connection.await;
        });
        client
            .batch_execute(
                "SET default_transaction_read_only = on;
             SET search_path = pg_catalog, public;
             SET statement_timeout = '5s';",
            )
            .await
            .map_err(|_| "PG reference setup failed")?;
        // Without explicit types PostgreSQL infers int8 for LIMIT/OFFSET
        // and the COUNT comparison. Keep the logical bind order and int4.
        let statement = if case.labels.is_empty() {
            client.prepare(case.sql).await
        } else {
            client
                .prepare_typed(case.sql, &vec![Type::INT4; case.args.len()])
                .await
        }
        .map_err(|_| "PG reference prepare failed")?;
        if !case.labels.is_empty()
            && (!statement
                .columns()
                .iter()
                .map(|c| c.name())
                .eq(case.labels.iter().copied())
                || statement
                    .columns()
                    .iter()
                    .any(|c| c.type_() != &Type::INT4 || c.type_modifier() != -1))
        {
            return Err("PG page reference metadata mismatch".into());
        }
        let mut worker = Self {
            cold_us: 0,
            client,
            statement,
            samples: Vec::new(),
        };
        worker.cold_us = case.read(&worker).await?;
        Ok(worker)
    }
}

async fn phase(case: &Case, workers: &mut [Worker], duration: u64, record: bool) -> Result<u64> {
    let limit = Duration::from_secs(duration);
    let start = Instant::now();
    try_join_all(workers.iter_mut().map(|worker| async move {
        loop {
            let elapsed = case.read(worker).await?;
            if record {
                worker.samples.push(elapsed);
            }
            if start.elapsed() >= limit {
                break;
            }
        }
        Ok::<(), Box<dyn Error>>(())
    }))
    .await?;
    Ok(start.elapsed().as_micros() as u64)
}

fn wait(signal: &str, command: &str) -> Result<()> {
    println!("{signal}");
    io::stdout().flush()?;
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    if line.trim() != command {
        return Err("PG reference barrier mismatch".into());
    }
    Ok(())
}

pub async fn execute(
    code: &str,
    sessions: usize,
    warm: u64,
    measure: u64,
    expectation: &Path,
) -> Result<()> {
    let control = sessions == 10
        && warm == 5
        && measure == 30
        && matches!(code, "R12v4" | "R16v4" | "R17v4" | "R16v5");
    if !matches!(sessions, 1 | 10)
        || !(1..=5).contains(&warm)
        || (!control && !(1..=15).contains(&measure))
        || env::var("PGHOST")? != "127.0.0.1"
        || env::var("PGDATABASE")? != "postgres"
        || env::var("PGUSER")? != "posql_reader"
    {
        return Err("invalid PG reference settings".into());
    }
    let case = Case::load(code, expectation)?;
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT")?.parse()?)
        .dbname("postgres")
        .user("posql_reader")
        .password(env::var("PGPASSWORD")?)
        .application_name("posql-bench-native")
        .ssl_mode(SslMode::Require)
        .connect_timeout(Duration::from_secs(5));
    let mut tls = TlsConnector::builder();
    tls.disable_built_in_roots(true)
        .min_protocol_version(Some(Protocol::Tlsv12));
    let roots = Certificate::stack_from_pem(&fs::read(env::var("POSQL_PG_CA")?)?)?;
    if roots.is_empty() {
        return Err("missing PG reference root".into());
    }
    for cert in roots {
        tls.add_root_certificate(cert);
    }
    let tls = MakeTlsConnector::new(tls.build()?);
    let mut workers =
        try_join_all((0..sessions).map(|_| Worker::open(&config, tls.clone(), &case))).await?;
    wait("READY", "GO")?;
    phase(&case, &mut workers, warm, false).await?;
    wait("WARMED", "MEASURE")?;
    let elapsed = phase(&case, &mut workers, measure, true).await?;
    wait("FINISHED", "DUMP")?;
    println!(
        "{}",
        json!({
            "elapsed_us":elapsed,
            "cold_us":workers.iter().map(|w| w.cold_us).collect::<Vec<_>>(),
            "samples_us":workers.iter().flat_map(|w| &w.samples).collect::<Vec<_>>(),
            "workers":workers.iter().map(|w| w.samples.len()).collect::<Vec<_>>(),
        })
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pg_reference_decimals_preserve_sign_scale_and_precision() {
        let wire = |words: &[u16]| {
            decimal(
                &words
                    .iter()
                    .flat_map(|w| w.to_be_bytes())
                    .collect::<Vec<_>>(),
            )
        };
        assert_eq!(wire(&[0, 0, 0, 2]).as_deref(), Some("0.00"));
        assert_eq!(
            wire(&[2, 0, 0x4000, 2, 10, 2000]).as_deref(),
            Some("-10.20")
        );
        assert_eq!(wire(&[2, 65535, 0, 6, 0, 100]).as_deref(), Some("0.000001"));
        assert_eq!(wire(&[1, 0, 0xc000, 2, 1]), None);
        assert_eq!(wire(&[1, 65535, 0, 2, 1]), None);
    }
}
