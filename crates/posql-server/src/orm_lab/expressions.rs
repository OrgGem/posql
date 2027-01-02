//! Format 9 and 10 lab oracle. Preserve the precision and position of a slot even
//! when the value is zero or NULL. Never expose the compared values in logs.
use super::*;
use posql_core::{Column, ReadProof};

pub(super) fn cell(value: &Value, expected: &Json) -> bool {
    match value {
        Value::Decimal(n) => expected == &json!({"coefficient": n.to_string()}),
        Value::Date(days) => expected == &json!({"days": days}),
        Value::DateTime2 { days, ticks } => expected == &json!({"days": days, "ticks": ticks}),
        Value::Null => expected.is_null(),
        _ => false,
    }
}

fn type_info(kind: Kind) -> Option<(&'static str, u8, u8)> {
    Some(match kind {
        Kind::Int => ("int", 0, 0),
        Kind::Date => ("date", 0, 0),
        Kind::DateTime2(scale) => ("datetime2", 0, scale),
        Kind::Decimal { precision, scale } => ("decimal", precision, scale),
        _ => return None,
    })
}

pub(super) fn typed(kind: Kind, value: &Value, expected: &Json) -> bool {
    type_info(kind).is_some_and(|info| expected["type"] == json!(info))
        && expected.get("value").is_some_and(|val| cell(value, val))
}

pub(super) fn columns(columns: &[Column], expected: &Json) -> bool {
    let Some(schema) = expected.get("columns") else {
        return true; // Prior lab fixtures checked only the stream.
    };
    schema.as_array().is_some_and(|items| {
        columns.len() == items.len()
            && columns.iter().zip(items).all(|(col, spec)| {
                type_info(col.kind).is_some_and(|(name, p, s)| {
                    spec == &json!([col.name, name, col.nullable, p, s])
                })
            })
    })
}

/// Visit edges in source order, even for PG expressions that invert operands
/// such as end - start. Bounds are independent of parameter and node counts.
pub(super) fn slots(read: &ReadProof, roles: &mut Vec<Json>) -> bool {
    let mut stack = Vec::new();
    if let Some(id) = read.filter {
        stack.push((id, "where".to_owned()));
    }
    for (index, &id) in read.outputs.iter().enumerate().rev() {
        stack.push((id, format!("out{}", index + 1)));
    }
    let mut visited = 0;
    while let Some((id, path)) = stack.pop() {
        visited += 1;
        let Some(node) = read.nodes.get(id) else {
            return false;
        };
        if visited > 256 {
            return false;
        }
        match node.op {
            ReadOp::Field(_) => (),
            ReadOp::DecimalZero(slot) => roles.push(json!([path, "zero", slot])),
            ReadOp::Slot(slot) => roles.push(json!([path, "slot", slot])),
            ReadOp::Literal(slot) => roles.push(json!([path, "literal", slot])),
            ReadOp::NullInt(slot) => roles.push(json!([path, "null", slot])),
            ReadOp::IntList { field, slot, one } => {
                stack.push((field, format!("{path}.field")));
                if let Some(one) = one {
                    roles.push(json!([path, "exists-list", one, slot]));
                } else {
                    roles.push(json!([path, "list", slot]));
                }
            }
            ReadOp::In(field, ref items) => {
                if !(1..=32).contains(&items.len()) {
                    return false;
                }
                for (index, &item) in items.iter().enumerate().rev() {
                    stack.push((item, format!("{path}.{}", index + 1)));
                }
                stack.push((field, format!("{path}.field")));
            }
            ReadOp::DatePart(_, child)
            | ReadOp::ToDate(child)
            | ReadOp::ToDecimal(child)
            | ReadOp::IsNull(child)
            | ReadOp::IsNotNull(child)
            | ReadOp::Not(child) => stack.push((child, format!("{path}.arg"))),
            ReadOp::DateDiffDay(left, right)
            | ReadOp::DecimalAdd(left, right)
            | ReadOp::DecimalSub(left, right)
            | ReadOp::DecimalMul(left, right)
            | ReadOp::DecimalCoalesce(left, right)
            | ReadOp::Compare(_, left, right)
            | ReadOp::And(left, right)
            | ReadOp::Or(left, right) => {
                stack.push((right, format!("{path}.R")));
                stack.push((left, format!("{path}.L")));
            }
            _ => return false,
        }
    }
    true
}

#[test]
fn exact_lab_types_distinguish_null_scale_calendar_ticks_and_large_coefficients() {
    let decimal = Kind::Decimal {
        precision: 25,
        scale: 4,
    };
    let coeff: i128 = 999_999_999_998_000_000_000_001;
    let mut expected = json!({"type":["decimal",25,4],"value":{"coefficient":coeff.to_string()}});
    let value = BindValue::new(decimal, Value::Decimal(coeff)).unwrap();
    assert!(same(&value, &expected));
    expected["value"]["coefficient"] = json!((coeff - 1).to_string());
    assert!(!same(&value, &expected));
    expected["value"] = Json::Null;
    assert!(!same(&value, &expected));
    let null = BindValue::new(decimal, Value::Null).unwrap();
    assert!(same(&null, &expected));
    expected["type"][2] = json!(2);
    assert!(!same(&null, &expected));
    let stamp = BindValue::new(
        Kind::DateTime2(3),
        Value::DateTime2 {
            days: 738944,
            ticks: 123,
        },
    )
    .unwrap();
    let mut row = json!({"type":["datetime2",0,3],"value":{"days":738944,"ticks":123}});
    assert!(same(&stamp, &row));
    row["value"]["ticks"] = json!(122);
    assert!(!same(&stamp, &row));
    let cols = [Column {
        name: "Day".into(),
        kind: Kind::Date,
        nullable: false,
    }];
    let mut fixture = json!({"columns":[["Day","date",false,0,0]]});
    assert!(columns(&cols, &fixture));
    fixture["columns"][0][0] = json!("Other");
    assert!(!columns(&cols, &fixture));
}

#[test]
fn datediff_operand_roles_detect_swapped_and_reused_bind_slots() {
    use posql_core::ReadNode;
    let arg = |slot| ReadNode {
        op: ReadOp::Slot(slot),
        kind: Kind::Date,
        nullable: true,
    };
    let mut read = ReadProof {
        nodes: vec![
            arg(1),
            arg(2),
            ReadNode {
                op: ReadOp::DateDiffDay(0, 1),
                kind: Kind::Int,
                nullable: true,
            },
        ],
        outputs: vec![2],
        filter: None,
        groups: vec![],
        having: None,
        order: vec![],
    };
    let mut roles = Vec::new();
    assert!(slots(&read, &mut roles));
    let correct = vec![json!(["out1.L", "slot", 1]), json!(["out1.R", "slot", 2])];
    assert_eq!(roles, correct);
    for op in [ReadOp::DateDiffDay(1, 0), ReadOp::DateDiffDay(0, 0)] {
        read.nodes[2].op = op;
        roles.clear();
        assert!(slots(&read, &mut roles));
        assert_ne!(roles, correct);
    }
    read.nodes[2].op = ReadOp::DateDiffDay(0, 99);
    assert!(!slots(&read, &mut Vec::new()));
}

#[test]
fn list_roles_preserve_distinct_positions_and_explicit_null_compensation() {
    use posql_core::ReadNode;
    let node = |op, kind| ReadNode {
        op,
        kind,
        nullable: true,
    };
    let mut read = ReadProof {
        nodes: vec![
            node(ReadOp::Field((0, 1)), Kind::Int),
            node(ReadOp::Slot(1), Kind::Int),
            node(ReadOp::NullInt(2), Kind::Int),
            node(ReadOp::In(0, vec![1, 2, 1]), Kind::Bit),
            node(
                ReadOp::IntList {
                    field: 0,
                    slot: 4,
                    one: Some(3),
                },
                Kind::Bit,
            ),
            node(ReadOp::Not(4), Kind::Bit),
            node(ReadOp::And(3, 5), Kind::Bit),
        ],
        filter: Some(6),
        outputs: vec![0],
        groups: vec![],
        having: None,
        order: vec![],
    };
    let mut roles = vec![];
    assert!(slots(&read, &mut roles));
    assert_eq!(
        json!(roles),
        json!([
            ["where.L.1", "slot", 1],
            ["where.L.2", "null", 2],
            ["where.L.3", "slot", 1],
            ["where.R.arg", "exists-list", 3, 4]
        ])
    );
    read.nodes[4].op = ReadOp::IntList {
        field: 0,
        slot: 4,
        one: None,
    };
    roles.clear();
    assert!(slots(&read, &mut roles));
    assert_eq!(roles[3], json!(["where.R.arg", "list", 4]));
    read.nodes[3].op = ReadOp::In(0, vec![1; 33]);
    assert!(!slots(&read, &mut vec![]));
}
