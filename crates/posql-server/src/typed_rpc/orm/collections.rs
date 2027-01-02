//! META-910. Exercise real session frames, including 0/2 RPC options and
//! reversed arguments. The executor supplies only frozen independent rows.
use super::*;

const V10: &str = include_str!("../../../../posql-catalog/src/lab-v10.toml");

fn packetize(input: &[u8]) -> Vec<u8> {
    // Odd chunks deliberately cut through SQL and data UTF-16 code units.
    let chunks = input[8..].chunks(139);
    let count = chunks.len();
    let mut data = Vec::new();
    for (i, part) in chunks.enumerate() {
        data.extend([
            input[0],
            u8::from(i + 1 == count),
            0,
            (part.len() + 8) as u8,
            0,
            0,
            (i + 1) as u8,
            0,
        ]);
        data.extend(part);
    }
    data
}

fn packed(name: &str, text: Option<String>) -> Json {
    json!({"name":format!("@{name}"),"type":"NVarChar","size":4000,"value":text})
}

fn commands() -> Vec<(Json, Json)> {
    let cases: Json =
        serde_json::from_str(include_str!("../../../../../docs/g9.10/cases.json")).unwrap();
    let mut inputs: Vec<(Json, Json)> = include_str!("../../../../../docs/g9.10/commands.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .zip(cases["cases"].as_array().unwrap().iter().cloned())
        .collect();
    let controls: Vec<Json> =
        serde_json::from_str(include_str!("../../../../../docs/g9.10/tsql.json")).unwrap();
    for case in controls {
        let binds: Vec<_> = case["binds"]
            .as_object()
            .unwrap()
            .iter()
            .map(|(k, v)| packed(k, Some(v.to_string())))
            .collect();
        inputs.push((
            json!({"id":case["id"],"sql":case["sql"],"binds":binds}),
            case,
        ));
    }
    assert_eq!(inputs.len(), 42);
    inputs
}

#[tokio::test(start_paused = true)]
async fn int_collection_metadata_rows_and_final_tokens_on_reused_session() {
    let catalog = CatalogSnapshot::parse(V10).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(16 * 1024);
    let mut replies = VecDeque::new();
    let mut checks = vec![];
    let inputs = commands();
    for nocount in [true, false] {
        let set = if nocount {
            "SET NOCOUNT ON"
        } else {
            "SET NOCOUNT OFF"
        };
        checks.push((catalog_frame(set, None), posql_tds::set_ack()));
        for (cmd, case) in &inputs {
            assert_eq!(cmd["id"], case["id"]);
            let key = case["id"].as_str().unwrap();
            let code = if key.starts_with('R') { &key[..3] } else { key };
            let rows: Vec<_> = case["rows"].as_array().unwrap().iter().map(row).collect();
            let message = frame(cmd, nocount);
            checks.push((
                packetize(&message),
                expected(code, &rows, message[0] == 3, nocount),
            ));
            replies.push_back(rows);
        }
    }
    let (result, ()) = tokio::join!(
        requests(server, Executor(replies), 1, pinned, &metrics),
        async {
            for (message, reply) in checks {
                exchange(&mut client, &message, &reply).await;
            }
            client.shutdown().await.unwrap();
        }
    );
    result.unwrap();
    assert_eq!(
        (
            metrics.queries_started.get(),
            metrics.queries_rejected.get()
        ),
        (84, 0)
    );
}

fn expanded(count: usize, extra: bool) -> Vec<u8> {
    let names: Vec<_> = (1..=count).map(|i| format!("@p{i}")).collect();
    let params: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(i, k)| json!({"name":k,"type":"Int","value":i}))
        .collect();
    let other = if extra { " OR c.RegionId IN (0)" } else { "" };
    let sql = format!(
        "SELECT c.Id FROM dbo.Customers c WHERE c.Id IN ({}){other} ORDER BY c.Id",
        names.join(",")
    );
    frame(&json!({"sql":sql,"binds":params}), true)
}

fn array(text: Option<String>) -> Vec<u8> {
    let sql = "SELECT c.Id FROM dbo.Customers c WHERE c.Id IN (SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') AS j) ORDER BY c.Id";
    frame(&json!({"sql":sql,"binds":[packed("bag",text)]}), false)
}

#[tokio::test(start_paused = true)]
async fn typed_int_lists_reject_before_pg_and_keep_first_use_order_on_recovery() {
    let catalog = CatalogSnapshot::parse(V10).unwrap();
    let pinned = reload::fixture(QuerySurface::Catalog(catalog.into()));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(16 * 1024);
    let longest = format!("[{}0]", " ".repeat(3997));
    let ints: Vec<_> = (0..32).map(|i| BindValue::Int(Some(i))).collect();
    let bag = |s: &str| BindValue::NVarChar {
        units: 4000,
        value: Some(s.to_owned()),
    };
    let sql = "SELECT o.Id FROM dbo.Orders o WHERE o.CustomerId IN (SELECT j.v FROM OPENJSON(@first) WITH (v int '$') AS j) AND o.Id NOT IN (SELECT x.v FROM OPENJSON(@second) WITH (v int '$') AS x) ORDER BY o.Id";
    let pair = |a: &str, b: &str| {
        frame(
            &json!({"sql":sql,"binds":[packed("first",Some(a.to_owned())),packed("second",Some(b.to_owned()))]}),
            true,
        )
    };
    let good = [
        (expanded(32, false), ints),
        (array(Some(longest.clone())), vec![bag(&longest)]),
        (pair("[1]", "[2]"), vec![bag("[1]"), bag("[2]")]),
        (pair("[1]", "[1]"), vec![bag("[1]"), bag("[1]")]),
    ];
    let bad = [
        expanded(33, false),
        expanded(40, false),
        expanded(32, true),
        array(None),
        array(Some(String::new())),
        array(Some("[1.0]".into())),
        array(Some(format!("[{}0]", "0,".repeat(256)))),
        array(Some(format!("[{}0]", " ".repeat(3998)))),
    ];
    let pg = Checked {
        slots: good.iter().map(|(_, values)| values.clone()).collect(),
        replies: Executor(vec![vec![]; good.len()].into()),
    };
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        for bytes in &bad {
            exchange(
                &mut client,
                &packetize(bytes),
                &posql_tds::error(50001, true),
            )
            .await;
        }
        assert_eq!(metrics.queries_started.get(), 0);
        for (bytes, _) in &good {
            exchange(
                &mut client,
                &packetize(bytes),
                &expected("T910.01", &[], true, false),
            )
            .await;
        }
        client.shutdown().await.unwrap();
    });
    result.unwrap();
    assert_eq!(metrics.queries_started.get(), good.len() as u64);
    assert_eq!(metrics.queries_rejected.get(), bad.len() as u64);
}
