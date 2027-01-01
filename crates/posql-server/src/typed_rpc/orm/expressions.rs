//! META-99. The independent application rows are inputs to a recording PG
//! stub. Exercise the actual session loop, metadata encoder and final tokens.
use super::*;
use posql_core::Kind;

const V9: &str = include_str!("../../../../posql-catalog/src/lab-v9.toml");

fn values(case: &Json) -> Vec<Vec<Value>> {
    case["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            row.as_array()
                .unwrap()
                .iter()
                .map(|v| match v {
                    Json::Null => Value::Null,
                    Json::Number(n) => Value::Int(n.as_i64().unwrap().try_into().unwrap()),
                    Json::String(d) if d == "0001-01-01" => Value::Date(0),
                    Json::String(d) if d == "2024-02-29" => Value::Date(738_944),
                    Json::String(d) if d == "2025-01-01" => Value::Date(739_251),
                    Json::String(d) => Value::Decimal(d.replace('.', "").parse().unwrap()),
                    _ => panic!("unknown application value"),
                })
                .collect()
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn exact_metadata_rows_and_done_for_every_orm_case_and_adjacent_legacy_scalars() {
    let cases: Json =
        serde_json::from_str(include_str!("../../../../../docs/g9.9/cases.json")).unwrap();
    let commands: Vec<Json> = include_str!("../../../../../docs/g9.9/commands.jsonl")
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let cases = cases["cases"].as_array().unwrap();
    assert_eq!((cases.len(), commands.len()), (40, 40));
    let previous: Json =
        serde_json::from_str(include_str!("../../../../../docs/g9.8/tsql.json")).unwrap();
    let previous = &previous[1];
    assert_eq!(previous["id"], "T98.02");
    let mut checks = vec![];
    let mut replies = VecDeque::new();
    for nocount in [false, true] {
        let mode = if nocount { "ON" } else { "OFF" };
        checks.push((
            catalog_frame(&format!("SET NOCOUNT {mode}"), None),
            posql_tds::set_ack(),
        ));
        for (command, case) in commands.iter().zip(cases) {
            assert_eq!(command["id"], case["id"]);
            let code = &case["id"].as_str().unwrap()[..3];
            let rows = values(case);
            let literal = command["sql"]
                .as_str()
                .unwrap()
                .replace("@n", &case["args"][0].to_string());
            checks.push((
                catalog_frame(&literal, None),
                expected(code, &rows, false, nocount),
            ));
            checks.push((
                frame(command, nocount),
                expected(code, &rows, true, nocount),
            ));
            replies.push_back(rows.clone());
            replies.push_back(rows);
        }
        for (command, case) in graphs::inputs()
            .into_iter()
            .filter(|(cmd, _)| matches!(&cmd["id"].as_str().unwrap()[..3], "R61" | "R62"))
        {
            let code = &case["id"].as_str().unwrap()[..3];
            let rows = values(&case);
            checks.push((
                frame(&command, nocount),
                expected(code, &rows, true, nocount),
            ));
            replies.push_back(rows);
        }
        for order in ["ASC", "DESC"] {
            let sql = previous["sql"]
                .as_str()
                .unwrap()
                .replace("b.Id DESC", &format!("b.DeliveredDay {order}, b.Id"));
            let mut rows = values(previous);
            if order == "DESC" {
                rows[0][2] = Value::Int(5);
            }
            checks.push((
                catalog_frame(&sql, None),
                expected("T98.02", &rows, false, nocount),
            ));
            replies.push_back(rows);
        }
    }
    let pinned = reload::fixture(QuerySurface::Catalog(
        CatalogSnapshot::parse(V9).unwrap().into(),
    ));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(8192);
    let (result, ()) = tokio::join!(
        requests(server, Executor(replies), 1, pinned, &metrics),
        async {
            for (input, reply) in checks {
                exchange(&mut client, &input, &reply).await;
            }
            client.shutdown().await.unwrap();
        }
    );
    result.unwrap();
    assert_eq!(metrics.queries_started.get(), 180);
    assert_eq!(metrics.queries_rejected.get(), 0);
}

#[tokio::test(start_paused = true)]
async fn reversed_typed_date_rpc_keeps_subtraction_order_and_reuses_session_after_rejection() {
    let sql = "SELECT DATEDIFF(day,@a,@b) AS Days FROM dbo.Products WHERE DATEPART(day,@a)=Id ORDER BY Id";
    let calendar = |day| BindValue::new(Kind::Date, day).unwrap();
    let mut pg = Checked {
        slots: VecDeque::new(),
        replies: Executor(VecDeque::new()),
    };
    let mut checks = vec![];
    for (a, b) in [(Some(1u8), 0u8), (Some(0), 1), (Some(1), 1), (None, 1)] {
        let mut args = vec![
            2, b'@', 0, b'b', 0, 0, 0x28, 3, b, 0, 0, 2, b'@', 0, b'a', 0, 0, 0x28,
        ];
        let mut malformed = args.clone();
        malformed.extend([3, 0xdb, 0xb9, 0x37]); // one day beyond 9999-12-31
        checks.push((
            catalog_frame(sql, Some(("@a date,@b date", &malformed))),
            posql_tds::error(50001, true),
        ));
        let rows = if let Some(day) = a {
            args.extend([3, day, 0, 0]);
            vec![vec![Value::Int(i32::from(b) - i32::from(day))]]
        } else {
            args.push(0);
            vec![]
        };
        pg.slots.push_back(vec![
            calendar(a.map_or(Value::Null, |day| Value::Date(day.into()))),
            calendar(Value::Date(b.into())),
        ]);
        let response = expected("dates", &rows, true, false);
        pg.replies.0.push_back(rows);
        checks.push((
            catalog_frame(sql, Some(("@a date,@b date", &args))),
            response,
        ));
    }
    let pinned = reload::fixture(QuerySurface::Catalog(
        CatalogSnapshot::parse(V9).unwrap().into(),
    ));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(4096);
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        for (input, reply) in checks {
            exchange(&mut client, &input, &reply).await;
        }
        client.shutdown().await.unwrap();
    });
    result.unwrap();
    assert_eq!(metrics.queries_rejected.get(), 4);
    assert_eq!(metrics.queries_started.get(), 4);
}
