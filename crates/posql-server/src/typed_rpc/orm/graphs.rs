//! META-98. Provider RPCs in one session. Compare every COLMETADATA, ROW,
//! DONEINPROC, RETURNSTATUS and DONEPROC byte before the next request.
use super::*;

const V8: &str = include_str!("../../../../posql-catalog/src/lab-v8.toml");

fn inputs() -> Vec<(Json, Json)> {
    let source: Json =
        serde_json::from_str(include_str!("../../../../../docs/g9.8/cases.json")).unwrap();
    let cases = source["cases"].as_array().unwrap();
    let commands: Vec<Json> = include_str!("../../../../../docs/g9.8/commands.jsonl")
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect();
    assert_eq!((cases.len(), commands.len()), (32, 32));
    commands.into_iter().zip(cases.iter().cloned()).collect()
}

fn flat(code: &str, rows: &Json) -> Vec<Vec<Value>> {
    let mut result = vec![];
    for root in rows.as_array().unwrap() {
        match code {
            "R55" | "R60" => {
                let customer = &root[3];
                let mut values = row(&json!([
                    root[0],
                    root[1],
                    root[2],
                    customer[0],
                    customer[1]
                ]));
                if code == "R60" {
                    values.extend(row(&json!([customer[2][0], customer[2][1]])));
                }
                result.push(values);
            }
            "R61" | "R62" => result.push(row(root)),
            _ => {
                let orders = root[2].as_array().unwrap();
                if orders.is_empty() {
                    result.push(row(&json!([root[0], root[1], null, null, null])));
                }
                for order in orders {
                    result.push(row(&json!([
                        root[0], root[1], order[0], order[1], order[2]
                    ])));
                }
            }
        }
    }
    result
}

struct Checked {
    slots: VecDeque<Vec<BindValue>>,
    replies: Executor,
}

impl Backend for Checked {
    async fn execute(
        &mut self,
        plan: &QueryPlan,
        tx: mpsc::Sender<Vec<Value>>,
    ) -> Result<usize, &'static str> {
        assert_eq!(
            plan.catalog.as_ref().unwrap().params,
            self.slots.pop_front().unwrap()
        );
        self.replies.execute(plan, tx).await
    }
    async fn send_cancel(&mut self) -> bool {
        panic!("unexpected cancellation")
    }
}

#[tokio::test(start_paused = true)]
async fn ordinal_labels_nulls_and_done_count_survive_both_rpc_options() {
    let mut requests_and_answers = vec![];
    let mut backend = Checked {
        slots: VecDeque::new(),
        replies: Executor(VecDeque::new()),
    };
    for nocount in [false, true] {
        let mode = if nocount { "ON" } else { "OFF" };
        requests_and_answers.push((
            catalog_frame(&format!("SET NOCOUNT {mode}"), None),
            posql_tds::set_ack(),
        ));
        for (mut command, case) in inputs() {
            assert_eq!(command["id"], case["id"]);
            let code = &case["id"].as_str().unwrap()[..3];
            if matches!(code, "R59" | "R62") {
                continue;
            }
            let mut args = case["args"].as_array().unwrap().clone();
            if code == "R59" {
                args.reverse();
            }
            if code == "R62" {
                args.insert(0, json!(1));
            }
            let slots: Vec<_> = args
                .iter()
                .map(|v| BindValue::Int(Some(v.as_i64().unwrap().try_into().unwrap())))
                .collect();
            // Replay the same projection as a literal SQLBatch too. Substitute
            // the longer placeholder first, so @p never consumes part of @p1.
            let mut sql = command["sql"].as_str().unwrap().to_owned();
            let mut binds = command["binds"]
                .as_array()
                .unwrap()
                .iter()
                .collect::<Vec<_>>();
            binds.sort_by_key(|b| std::cmp::Reverse(b["name"].as_str().unwrap().len()));
            for bind in binds {
                sql = sql.replace(bind["name"].as_str().unwrap(), &bind["value"].to_string());
            }
            let values = flat(code, &case["rows"]);
            requests_and_answers.push((
                catalog_frame(&sql, None),
                expected(code, &values, false, nocount),
            ));
            backend.slots.push_back(slots.clone());
            backend.replies.0.push_back(values.clone());
            backend.slots.push_back(slots);
            if nocount {
                // Reverse the declaration, independently of argument order on the wire.
                command["binds"].as_array_mut().unwrap().reverse();
            }
            requests_and_answers.push((
                frame(&command, nocount),
                expected(code, &values, true, nocount),
            ));
            backend.replies.0.push_back(values);
        }
    }
    let pinned = reload::fixture(QuerySurface::Catalog(
        CatalogSnapshot::parse(V8).unwrap().into(),
    ));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(8192);
    let (result, ()) = tokio::join!(requests(server, backend, 1, pinned, &metrics), async {
        for (input, reply) in requests_and_answers {
            exchange(&mut client, &input, &reply).await;
        }
        client.shutdown().await.unwrap();
    });
    result.unwrap();
    assert_eq!(metrics.queries_rejected.get(), 0);
    assert_eq!(metrics.queries_started.get(), 96);
    assert_eq!(metrics.rows.get(), 324);
}

#[tokio::test(start_paused = true)]
async fn shared_page_argument_must_meet_both_domains_before_any_pg_call() {
    let (mut cmd, _) = inputs()
        .into_iter()
        .find(|(cmd, _)| cmd["id"] == "R58.02")
        .unwrap();
    cmd["sql"] = json!(cmd["sql"].as_str().unwrap().replace("@p1", "@p"));
    cmd["binds"].as_array_mut().unwrap().pop();
    let pinned = reload::fixture(QuerySurface::Catalog(
        CatalogSnapshot::parse(V8).unwrap().into(),
    ));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(8192);
    let backend = Checked {
        slots: VecDeque::from(vec![vec![BindValue::Int(Some(2))]; 4]),
        replies: Executor(VecDeque::from([vec![], vec![], vec![], vec![]])),
    };
    let (result, ()) = tokio::join!(requests(server, backend, 1, pinned, &metrics), async {
        for (i, bad) in [json!(null), json!(-1), json!(0), json!(1001)]
            .into_iter()
            .enumerate()
        {
            cmd["binds"][0]["value"] = bad;
            exchange(
                &mut client,
                &frame(&cmd, false),
                &posql_tds::error(50001, true),
            )
            .await;
            assert_eq!(metrics.queries_started.get(), i as u64);
            cmd["binds"][0]["value"] = json!(2);
            exchange(
                &mut client,
                &frame(&cmd, true),
                &expected("R58", &[], true, false),
            )
            .await;
        }
        client.shutdown().await.unwrap();
    });
    result.unwrap();
    assert_eq!(metrics.queries_rejected.get(), 4);
    assert_eq!(metrics.queries_started.get(), 4);
}
