//! Direct PostgreSQL counterpart of the SqlClient workload in tests/load.py.
//! Both measure a complete request including decoding and checking the rows.
use std::{env, io, time::Duration};
use tokio::{task::JoinSet, time::Instant};
use tokio_postgres::{Client, Config, NoTls};

const QUERIES: [&str; 2] = [
    r#"SELECT 1 AS "Value""#,
    r#"SELECT customer_id AS "Id", customer_name AS "Name" FROM ONLY public.customers ORDER BY customer_id"#,
];

fn names() -> Vec<Option<String>> {
    (1..=256)
        .map(|id| match id {
            1 => None,
            2 => Some("Huế".into()),
            3 => Some("Đà Nẵng".into()),
            _ => Some(format!("customer-{id}")),
        })
        .collect()
}

async fn measure(client: &Client, duration: Duration, record: bool) -> [Vec<u64>; 2] {
    let names = names();
    let mut times = [vec![], vec![]];
    let until = Instant::now() + duration;
    while Instant::now() < until {
        for (ix, sql) in QUERIES.iter().enumerate() {
            let start = Instant::now();
            let rows = client.query(*sql, &[]).await.expect("direct SELECT failed");
            assert_eq!(rows.len(), if ix == 0 { 1 } else { names.len() });
            assert_eq!(rows[0].columns().len(), ix + 1);
            assert_eq!(
                rows[0].columns()[0].name(),
                if ix == 0 { "Value" } else { "Id" }
            );
            if ix == 1 {
                assert_eq!(rows[0].columns()[1].name(), "Name");
            }
            for (j, row) in rows.iter().enumerate() {
                assert_eq!(row.get::<_, i32>(0), j as i32 + 1);
                if ix == 1 {
                    assert_eq!(row.get::<_, Option<&str>>(1), names[j].as_deref());
                }
            }
            if record {
                times[ix].push(start.elapsed().as_micros() as u64);
            }
        }
    }
    times
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let count: usize = args.next().ok_or("clients")?.parse()?;
    let warmup = Duration::from_secs(args.next().ok_or("warmup")?.parse()?);
    let duration = Duration::from_secs(args.next().ok_or("duration")?.parse()?);
    assert!((1..=16).contains(&count) && !duration.is_zero());
    let mut config = Config::new();
    config
        .host("127.0.0.1")
        .port(env::var("PGPORT")?.parse()?)
        .user(&env::var("PGUSER")?)
        .password(env::var("PGPASSWORD")?)
        .dbname(&env::var("PGDATABASE")?)
        .application_name("posql-baseline")
        .connect_timeout(Duration::from_secs(5));
    let mut setup = JoinSet::new();
    for _ in 0..count {
        let config = config.clone();
        setup.spawn(async move {
            let (client, connection) = config.connect(NoTls).await.expect("connect");
            tokio::spawn(connection);
            client
        });
    }
    let clients = setup.join_all().await;
    println!("READY");
    let mut signal = String::new();
    io::stdin().read_line(&mut signal)?;
    assert_eq!(signal.trim(), "GO");
    let mut workers = JoinSet::new();
    for client in clients {
        workers.spawn(async move {
            measure(&client, warmup, false).await;
            client
        });
    }
    let mut measured = JoinSet::new();
    for client in workers.join_all().await {
        measured.spawn(async move { measure(&client, duration, true).await });
    }
    for pair in measured.join_all().await {
        for (name, values) in ["small", "large"].into_iter().zip(pair) {
            println!(
                "{} {}",
                name,
                values
                    .iter()
                    .map(u64::to_string)
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
    }
    Ok(())
}
