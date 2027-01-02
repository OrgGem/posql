//! META-97. Replay the provider commands with real framing, decode, compile
//! and response encoding. The executor only supplies the frozen PG rows.
mod collections;
mod expressions;
mod graphs;
use super::{relational::exchange, *};
use serde_json::{Value as Json, json};
use std::collections::VecDeque;

const CATALOG: &str = include_str!("../../../posql-catalog/src/lab-v7.toml");

fn commands() -> Vec<Json> {
    include_str!("../../../../docs/g9.7/commands.jsonl")
        .lines()
        .map(|s| serde_json::from_str(s).unwrap())
        .collect()
}

fn unicode(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn frame(command: &Json, reverse: bool) -> Vec<u8> {
    let sql = command["sql"].as_str().unwrap();
    let args = command["binds"].as_array().unwrap();
    if args.is_empty() {
        return catalog_frame(sql, None);
    }
    let mut decl = Vec::new();
    let mut bytes = vec![];
    for arg in args {
        let name = arg["name"].as_str().unwrap();
        let mut wire = vec![name.len() as u8];
        wire.extend(unicode(name));
        wire.push(0); // input
        let v = &arg["value"];
        match arg["type"].as_str().unwrap() {
            "Int" => {
                decl.push(format!("{name} int"));
                wire.extend([0x26, 4]);
                if v.is_null() {
                    wire.push(0);
                } else {
                    wire.push(4);
                    wire.extend(i32::try_from(v.as_i64().unwrap()).unwrap().to_le_bytes());
                }
            }
            "NVarChar" => {
                let units = u16::try_from(arg["size"].as_u64().unwrap()).unwrap();
                decl.push(format!("{name} nvarchar({units})"));
                let [lo, hi] = (units * 2).to_le_bytes();
                wire.extend([0xe7, lo, hi, 9, 4, 0xd0, 0, 0x34]);
                if let Some(v) = v.as_str() {
                    let value = unicode(v);
                    wire.extend((value.len() as u16).to_le_bytes());
                    wire.extend(value);
                } else {
                    wire.extend(u16::MAX.to_le_bytes());
                }
            }
            "Decimal" => {
                decl.push(format!("{name} decimal(12,2)"));
                // Both inputs represent the identical decimal coefficient.
                let width = if reverse { 9 } else { 17 };
                let n: i128 = v.as_str().unwrap().replace('.', "").parse().unwrap();
                wire.extend([if reverse { 0x6a } else { 0x6c }, width, 12, 2, width, 1]);
                wire.extend_from_slice(&n.to_le_bytes()[..usize::from(width - 1)]);
            }
            _ => panic!("unrecognized fixture type"),
        }
        bytes.push(wire);
    }
    if reverse {
        bytes.reverse(); // Preserve declaration order.
    }
    let mut frame = catalog_frame(sql, Some((&decl.join(", "), &bytes.concat())));
    if reverse {
        frame[8 + 22 + 4] = 0; // No RPC_NOMETADATA.
    }
    frame
}

fn row(record: &Json) -> Vec<Value> {
    record
        .as_array()
        .unwrap()
        .iter()
        .map(|v| match v {
            Json::Null => Value::Null,
            Json::Bool(b) => Value::Bit(*b),
            Json::String(s) => Value::Text(s.clone()),
            Json::Number(n) => Value::Int(n.as_i64().unwrap().try_into().unwrap()),
            _ => panic!("unexpected column"),
        })
        .collect()
}

struct Executor(VecDeque<Vec<Vec<Value>>>);

impl Backend for Executor {
    async fn execute(
        &mut self,
        _: &QueryPlan,
        tx: mpsc::Sender<Vec<Value>>,
    ) -> Result<usize, &'static str> {
        let rows = self.0.pop_front().expect("unexpected backend call");
        let count = rows.len();
        for row in rows {
            tx.send(row).await.unwrap();
        }
        Ok(count)
    }

    async fn send_cancel(&mut self) -> bool {
        panic!("unexpected cancellation")
    }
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

// Fixed labels, TDS layouts and nullability, independent of the compiled plan.
fn columns(code: &str) -> &'static [&'static str] {
    match code {
        "R43" | "R45" => &["Id", "RegionId?"],
        "R44" => &["Id", "Name?"],
        "R46" => &[""],
        "R47" => &["?"],
        "R48" => &["Id", "Band"],
        "R49" => &["CustomerId", "Lines?"],
        "R50" => &["CustomerId", "Orders?"],
        "R51" => &["CustomerId", "OrderId"],
        "R52" => &["OrderId", "LineNo", "ProductId"],
        "R53" => &["OrderId", "PreviousOrderId?"],
        "R54" => &["Id", "Name?", "RegionId?"],
        "R55" => &["Id", "CustomerId", "PreviousOrderId?", "Id", "RegionId?"],
        "R56" | "R57" | "R58" | "R59" => {
            &["Id", "RegionId?", "Id?", "CustomerId?", "PreviousOrderId?"]
        }
        "R60" => &[
            "Id",
            "CustomerId",
            "PreviousOrderId?",
            "Id",
            "RegionId?",
            "Id?",
            "Active?",
        ],
        "R61" => &["Id", "OrderCount?"],
        "R62" => &["Id", "FirstOrderId?"],
        "T98.02" => &["Id", "N?", "LatestDay?"],
        "R63" => &["Id", "Price"],
        "R64" => &["Id", "Y?", "M?", "D?"],
        "R65" => &["Id", "DayValue"],
        "dates" => &["Days?"],
        "R66" => &["Id", "Days?"],
        "R67" => &["Id", "Twice"],
        "R68" => &["Id", "Squared"],
        "R69" => &["OrderId", "LineNo", "Total"],
        "R70" => &["Id", "Net"],
        "R71" => &["Id", "PaymentId?", "Net"],
        "R72" => &["OrderId", "LineNo", "Difference"],
        "R73" | "R74" | "R75" => &["Id", "RegionId?"],
        "R76" | "R77" => &["Id", "CustomerId"],
        "R78" | "R79" => &["Id", "PreviousOrderId?"],
        "R80" => &["OrderId", "LineNo", "CustomerId"],
        "T910.09" => &["Id", "OrderId?"],
        "T910.01" | "T910.02" | "T910.03" | "T910.04" | "T910.05" | "T910.06" | "T910.07"
        | "T910.08" | "T910.10" => &["Id"],
        _ => panic!("unknown result set"),
    }
}

fn expected(code: &str, rows: &[Vec<Value>], rpc: bool, nocount: bool) -> Vec<u8> {
    let columns = columns(code);
    let mut out = vec![0x81, columns.len() as u8, 0];
    for &col in columns {
        let label = col.trim_end_matches('?');
        out.extend([0, 0, 0, 0, u8::from(col.ends_with('?')), 0]);
        match col {
            "DayValue" => out.push(0x28),
            "Price" | "Net" => out.extend([0x6a, 9, 12, 2]),
            "Twice" | "Difference" => out.extend([0x6a, 9, 13, 2]),
            "Squared" | "Total" => out.extend([0x6a, 13, 25, 4]),
            "Name?" => out.extend([0xe7, 100, 0, 9, 4, 0xd0, 0, 0x34]),
            "" => out.push(0x32),
            "Active?" => out.extend([0x68, 1]),
            n if n.ends_with('?') => out.extend([0x26, 4]),
            _ => out.push(0x38),
        }
        out.push(label.len() as u8);
        out.extend(unicode(label));
    }
    for row in rows {
        out.push(0xd1);
        assert_eq!(columns.len(), row.len());
        for (&col, value) in columns.iter().zip(row) {
            match value {
                Value::Date(days) => {
                    out.push(3);
                    out.extend(&days.to_le_bytes()[..3]);
                }
                Value::Decimal(n) => {
                    let width = if matches!(col, "Squared" | "Total") {
                        13
                    } else {
                        9
                    };
                    out.extend([width, u8::from(*n >= 0)]);
                    out.extend(&n.unsigned_abs().to_le_bytes()[..usize::from(width - 1)]);
                }
                Value::Bit(b) if col == "Active?" => out.extend([1, u8::from(*b)]),
                Value::Bit(b) => out.push(u8::from(*b)),
                Value::Int(n) => {
                    if col.ends_with('?') {
                        out.push(4);
                    }
                    out.extend(n.to_le_bytes());
                }
                Value::Null if col == "Name?" => out.extend([0xff, 0xff]),
                Value::Null if col.ends_with('?') => out.push(0),
                Value::Text(s) => {
                    let text = unicode(s);
                    out.extend((text.len() as u16).to_le_bytes());
                    out.extend(text);
                }
                _ => panic!("unexpected result type"),
            }
        }
    }
    let flags = if nocount { 0 } else { 0x10 } | u8::from(rpc);
    out.extend([if rpc { 0xff } else { 0xfd }, flags, 0, 0xc1, 0]);
    out.extend(if nocount { 0 } else { rows.len() as u64 }.to_le_bytes());
    if rpc {
        out.extend([0x79, 0, 0, 0, 0, 0xfe]);
        out.extend([0; 12]);
    }
    out
}

#[tokio::test(start_paused = true)]
async fn provider_commands_match_exact_schema_rows_and_done_on_a_reused_session() {
    let cases: Json =
        serde_json::from_str(include_str!("../../../../docs/g9.7/cases.json")).unwrap();
    let cases = cases["cases"].as_array().unwrap();
    let commands = commands();
    assert_eq!((commands.len(), cases.len()), (48, 48));
    let mut frames = vec![];
    let mut replies = VecDeque::new();
    for nocount in [false, true] {
        for (command, case) in commands.iter().zip(cases) {
            assert_eq!(command["id"], case["id"]);
            let code = &case["id"].as_str().unwrap()[..3];
            let bytes = frame(command, nocount);
            let rows = case["rows"]
                .as_array()
                .unwrap()
                .iter()
                .map(row)
                .collect::<Vec<_>>();
            let answer = expected(code, &rows, bytes[0] == 3, nocount);
            frames.push((bytes, answer));
            replies.push_back(rows);
        }
    }
    let pinned = reload::fixture(QuerySurface::Catalog(
        CatalogSnapshot::parse(CATALOG).unwrap().into(),
    ));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(8192);
    let (result, ()) = tokio::join!(
        requests(server, Executor(replies), 1, pinned, &metrics),
        async {
            for (i, (bytes, answer)) in frames.iter().enumerate() {
                if i % 48 == 0 {
                    let mode = if i == 0 { "OFF" } else { "ON" };
                    exchange(
                        &mut client,
                        &catalog_frame(&format!("SET NOCOUNT {mode}"), None),
                        &posql_tds::set_ack(),
                    )
                    .await;
                }
                exchange(&mut client, bytes, answer).await;
            }
            client.shutdown().await.unwrap();
        }
    );
    result.unwrap();
    assert_eq!(metrics.queries_rejected.get(), 0);
    assert_eq!(metrics.queries_started.get(), 96);
    assert_eq!(metrics.rows.get(), 222);
}

#[tokio::test(start_paused = true)]
async fn bad_pattern_and_shared_bounds_fail_before_pg_but_allow_the_next_command() {
    let commands = commands();
    let by_id = |id: &str| commands.iter().find(|cmd| cmd["id"] == id).unwrap().clone();
    let prefix = by_id("R44.01");
    let mut invalid = vec![];
    for value in [
        json!(null),
        json!(""),
        json!("a%b%"),
        json!("_%"),
        json!("[%"),
        json!("x\\"),
        json!(format!("{}%", "😀".repeat(25))),
    ] {
        let mut cmd = prefix.clone();
        cmd["binds"][0]["value"] = value;
        invalid.push(frame(&cmd, false));
    }
    let mut mixed = prefix.clone();
    mixed["binds"][0]["type"] = json!("Int");
    mixed["binds"][0]["value"] = json!(1);
    invalid.push(frame(&mixed, false));
    for value in [json!(null), json!(-1), json!(0), json!(1001)] {
        let mut cmd = by_id("R49.02");
        cmd["binds"][1]["value"] = value;
        invalid.push(frame(&cmd, true));
    }
    let pinned = reload::fixture(QuerySurface::Catalog(
        CatalogSnapshot::parse(CATALOG).unwrap().into(),
    ));
    let metrics = Metrics::default();
    let (mut client, server) = duplex(8192);
    let pg = Executor(VecDeque::from([vec![], vec![vec![Value::Bit(false)]]]));
    let (result, ()) = tokio::join!(requests(server, pg, 1, pinned, &metrics), async {
        for bytes in &invalid {
            exchange(&mut client, bytes, &posql_tds::error(50001, true)).await;
        }
        assert_eq!(metrics.queries_started.get(), 0);
        let mut valid = prefix;
        valid["binds"][0]["value"] = json!(format!("{}x%", "😀".repeat(24)));
        exchange(
            &mut client,
            &frame(&valid, false),
            &expected("R44", &[], true, false),
        )
        .await;
        let cmd = by_id("R46.03");
        let sql = cmd["sql"].as_str().unwrap().replace("@cid", "5");
        exchange(
            &mut client,
            &catalog_frame(&sql, None),
            &expected("R46", &[vec![Value::Bit(false)]], false, false),
        )
        .await;
        client.shutdown().await.unwrap();
    });
    result.unwrap();
    assert_eq!(metrics.queries_started.get(), 2);
    assert_eq!(metrics.queries_rejected.get(), invalid.len() as u64);
}
