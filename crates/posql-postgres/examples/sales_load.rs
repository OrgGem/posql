//! Direct PostgreSQL reference for LOAD-07. Use only on the disposable TLS lab.
//! The SQL and expected values below are independent of the gateway/compiler.
use futures_util::{TryStreamExt, pin_mut};
use postgres_native_tls::MakeTlsConnector;
use std::{env, fs, io, sync::Arc, time::Duration};
use tokio::{sync::Barrier, task::JoinSet, time::Instant};
use tokio_native_tls::native_tls::{Certificate, Protocol, TlsConnector};
use tokio_postgres::{
    Client, Config, Statement,
    config::SslMode,
    types::{ToSql, Type},
};

type Result<T> = std::result::Result<T, &'static str>;
const ROWS: usize = 2501;
const JOIN: &str = "FROM ONLY public.customers AS c INNER JOIN ONLY public.orders AS o
    ON c.customer_id = o.customer_id";
const COLUMNS: &str = r#"SELECT o.order_id AS "OrderId", c.customer_id AS "CustomerId",
    c.customer_name AS "Name", COALESCE(c.sort_key, 0) AS "RankKey", o.is_paid AS "Paid""#;
const ORDER: &str = "ORDER BY o.order_id ASC LIMIT $1::integer";

fn queries() -> [String; 3] {
    [
        format!(r#"SELECT count(*)::integer AS "Total" {JOIN}"#),
        format!("{COLUMNS} {JOIN} {ORDER}"),
        format!("{COLUMNS} {JOIN} WHERE o.order_id > $2::integer {ORDER}"),
    ]
}

fn settings() -> Result<(Config, MakeTlsConnector)> {
    let get = |key| env::var(key).map_err(|_| "missing lab setting");
    let host = get("PGHOST")?;
    let user = get("PGUSER")?;
    let database = get("PGDATABASE")?;
    if host != "127.0.0.1" || user != "posql_reader" || database != "postgres" {
        return Err("expected local lab reader");
    }
    let mut config = Config::new();
    config
        .host(host)
        .port(get("PGPORT")?.parse().map_err(|_| "invalid lab port")?)
        .user(user)
        .password(get("PGPASSWORD")?)
        .dbname(database)
        .application_name("posql-sales-direct")
        .connect_timeout(Duration::from_secs(5))
        .ssl_mode(SslMode::Require);
    let ca = fs::read(get("POSQL_PG_CA")?).map_err(|_| "missing lab CA")?;
    let mut builder = TlsConnector::builder();
    builder
        .disable_built_in_roots(true)
        .min_protocol_version(Some(Protocol::Tlsv12))
        .add_root_certificate(Certificate::from_pem(&ca).map_err(|_| "invalid lab CA")?);
    Ok((
        config,
        MakeTlsConnector::new(builder.build().map_err(|_| "TLS setup")?),
    ))
}

struct Reader {
    db: Client,
    count: Statement,
    first: Statement,
    next: Statement,
    names: Vec<Option<String>>,
}

impl Reader {
    async fn open(config: Config, tls: MakeTlsConnector) -> Result<Self> {
        let (db, connection) = config.connect(tls).await.map_err(|_| "TLS connection")?;
        tokio::spawn(connection);
        db.batch_execute("SET default_transaction_read_only = on; SET search_path TO pg_catalog; SET statement_timeout = '5s'")
            .await.map_err(|_| "lab session")?;
        let [count, first, next] = queries();
        let count = db.prepare(&count).await.map_err(|_| "prepare K1")?;
        let first = db.prepare(&first).await.map_err(|_| "prepare J1")?;
        let next = db.prepare(&next).await.map_err(|_| "prepare J2")?;
        let names = (1..=ROWS.div_ceil(2))
            .map(|id| match id {
                1 => None,
                2 => Some("Huế".to_owned()),
                3 => Some("Đà Nẵng".to_owned()),
                _ => Some(format!("customer-{id}")),
            })
            .collect();
        Ok(Self {
            db,
            count,
            first,
            next,
            names,
        })
    }

    async fn walk(&self, size: usize, samples: &mut Samples, record: bool) -> Result<()> {
        let begin = Instant::now();
        let row = self
            .db
            .query_one(&self.count, &[])
            .await
            .map_err(|_| "K1 read")?;
        if row.len() != 1
            || row.columns()[0].name() != "Total"
            || *row.columns()[0].type_() != Type::INT4
            || row.try_get::<_, i32>(0).ok() != Some(ROWS as i32)
        {
            return Err("K1 schema or count");
        }
        if record {
            samples.count.push(micros(begin));
        }
        let mut offset = 0;
        let mut after = 0_i32;
        let take = size as i32;
        for i in 0..samples.pages.len() {
            let start = Instant::now();
            let params: [&(dyn ToSql + Sync); 2] = [&take, &after];
            let (statement, n) = if i == 0 {
                (&self.first, 1)
            } else {
                (&self.next, 2)
            };
            let columns = statement
                .columns()
                .iter()
                .map(|c| (c.name(), c.type_().clone(), c.type_modifier()));
            if !columns.eq([
                ("OrderId", Type::INT4, -1),
                ("CustomerId", Type::INT4, -1),
                ("Name", Type::VARCHAR, 54),
                ("RankKey", Type::INT4, -1),
                ("Paid", Type::BOOL, -1),
            ]) {
                return Err("page schema");
            }
            let stream = self
                .db
                .query_raw(statement, params[..n].iter().copied())
                .await
                .map_err(|_| "page read")?;
            pin_mut!(stream);
            let end = (offset + size).min(ROWS);
            for index in offset..end {
                let row = stream
                    .try_next()
                    .await
                    .map_err(|_| "page stream")?
                    .ok_or("short page")?;
                if index == offset && record {
                    samples.first[i].push(micros(start));
                }
                let id = row.try_get::<_, i32>(0).map_err(|_| "expected order ID")?;
                let customer = (index / 2 + 1) as i32;
                let rank = match customer {
                    1 => 0,
                    3 => 1,
                    n => n,
                };
                let paid = [Some(true), Some(false), None][index % 3];
                if id != (index + 1) as i32
                    || row.try_get::<_, i32>(1).ok() != Some(customer)
                    || row.try_get::<_, Option<&str>>(2).ok()
                        != Some(self.names[index / 2].as_deref())
                    || row.try_get::<_, i32>(3).ok() != Some(rank)
                    || row.try_get::<_, Option<bool>>(4).ok() != Some(paid)
                {
                    return Err("incorrect row or order");
                }
                after = id;
            }
            if stream.try_next().await.map_err(|_| "page end")?.is_some() {
                return Err("extra row");
            }
            offset = end;
            if record {
                samples.pages[i].push(micros(start));
            }
        }
        if record {
            samples.walk.push(micros(begin));
        }
        Ok(())
    }
}

fn micros(start: Instant) -> u64 {
    start.elapsed().as_micros() as u64
}

struct Samples {
    walk: Vec<u64>,
    count: Vec<u64>,
    pages: Vec<Vec<u64>>,
    first: Vec<Vec<u64>>,
}

impl Samples {
    fn new(size: usize) -> Self {
        let nonempty = ROWS.div_ceil(size);
        Self {
            walk: vec![],
            count: vec![],
            pages: vec![vec![]; nonempty + 1],
            first: vec![vec![]; nonempty],
        }
    }

    fn dump(&self) {
        fn line(name: &str, samples: &[u64]) {
            println!(
                "{} {}",
                name,
                samples
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
        line("walk", &self.walk);
        line("count", &self.count);
        for (index, page) in self.pages.iter().enumerate() {
            line(&format!("page{index}"), page);
        }
        for (index, first) in self.first.iter().enumerate() {
            line(&format!("first{index}"), first);
        }
    }
}

fn signal(want: &str) -> Result<()> {
    let mut input = String::new();
    io::stdin()
        .read_line(&mut input)
        .map_err(|_| "missing command")?;
    if input.trim() != want {
        return Err("unexpected command");
    }
    Ok(())
}

#[tokio::main]
async fn main() -> Result<()> {
    if env::args().skip(1).eq(["--sql"]) {
        // Emit the exact same generated bytes used for prepare, before timing.
        for (name, sql) in ["K1", "J1", "J2"].into_iter().zip(queries()) {
            print!("{name}\0{sql}\0");
        }
        return Ok(());
    }
    let args = env::args()
        .skip(1)
        .map(|s| s.parse::<usize>())
        .collect::<std::result::Result<Vec<_>, _>>()
        .map_err(|_| "numeric arguments required")?;
    let &[count @ (1 | 10), warm, duration, size @ (256 | 1000)] = args.as_slice() else {
        return Err("expected count warmup duration size");
    };
    if warm == 0 || duration == 0 {
        return Err("zero duration");
    }
    let (config, tls) = settings()?;
    let mut clients = Vec::new();
    let mut setup = JoinSet::new();
    for _ in 0..count {
        setup.spawn(Reader::open(config.clone(), tls.clone()));
    }
    for reader in setup.join_all().await {
        clients.push(reader?);
    }
    println!("READY");
    for (record, seconds) in [(false, warm), (true, duration)] {
        signal(if record { "MEASURE" } else { "GO" })?;
        let barrier = Arc::new(Barrier::new(count + 1));
        let mut workers = JoinSet::new();
        for client in clients.drain(..) {
            let ready = barrier.clone();
            workers.spawn(async move {
                let mut samples = Samples::new(size);
                ready.wait().await;
                let end = Instant::now() + Duration::from_secs(seconds as u64);
                while Instant::now() < end {
                    client.walk(size, &mut samples, record).await?;
                }
                Ok::<_, &'static str>((client, samples))
            });
        }
        let start = Instant::now();
        barrier.wait().await;
        let mut all = Vec::new();
        for result in workers.join_all().await {
            let (reader, samples) = result?;
            clients.push(reader);
            all.push(samples);
        }
        if record {
            println!("FINISHED {}", micros(start));
            signal("DUMP")?;
            for samples in all {
                samples.dump();
            }
        } else {
            println!("WARMED");
        }
    }
    Ok(())
}
