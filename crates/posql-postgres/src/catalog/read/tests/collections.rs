use super::*;
use std::sync::LazyLock;
use tokio_postgres::types::Type as PgType;

const V10: &str = include_str!("../../../../../posql-catalog/src/lab-v10.toml");
static CATALOG: LazyLock<CatalogSnapshot> = LazyLock::new(|| CatalogSnapshot::parse(V10).unwrap());
const IN: &str = "o.PreviousOrderId IN (SELECT x.i FROM OPENJSON(@bag) WITH (i int '$') AS x)";
const EXISTS: &str = "EXISTS (SELECT 1 FROM OPENJSON(@bag) WITH (i int '$') AS x
    WHERE x.i=o.PreviousOrderId OR (x.i IS NULL AND o.PreviousOrderId IS NULL))";

fn bag(text: &str) -> BindValue {
    BindValue::NVarChar {
        units: 4000,
        value: Some(text.to_owned()),
    }
}

fn checked(sql: &str, args: &[(String, BindValue)]) -> QueryPlan {
    let p = posql_compiler::compile_catalog_typed(&CATALOG, sql, args).unwrap();
    assert!(accepts(&CATALOG, &p), "{sql}");
    p
}

fn query(test: &str, args: &[(String, BindValue)]) -> QueryPlan {
    checked(
        &format!("SELECT o.Id FROM dbo.Orders o WHERE {test} ORDER BY o.Id"),
        args,
    )
}

fn bad(plan: &QueryPlan, alter: impl FnOnce(&mut CatalogPlan)) {
    let mut x = plan.clone();
    alter(x.catalog.as_mut().unwrap());
    assert!(!valid_plan(Some(&CATALOG), &x));
}

#[test]
fn collection_proofs_must_match_the_marker_grammar_and_format_before_begin() {
    for test in [
        IN,
        EXISTS,
        &format!("NOT ({IN}) OR o.PreviousOrderId IS NULL"),
    ] {
        let p = query(test, &[("@bag".into(), bag("[101,null]"))]);
        bad(&p, |s| s.relation.as_mut().unwrap().collection_read = false);
        bad(&p, |s| s.relation.as_mut().unwrap().expression_read = true);
        bad(&p, |s| s.read = None);
        bad(&p, |s| s.read.as_mut().unwrap().order.clear());
        bad(&p, |s| s.params.push(BindValue::Int(None)));
        for slot in [0, 5, usize::MAX] {
            bad(&p, |s| {
                for n in &mut s.read.as_mut().unwrap().nodes {
                    if let Op::IntList { slot: n, .. } = &mut n.op {
                        *n = slot;
                    }
                }
            });
        }
        for value in [
            bag("[1.5]"),
            bag("[[1]]"),
            bag("[2147483648]"),
            bag("null"),
            bag(&format!("[{}]", vec!["1"; 257].join(","))),
            BindValue::NVarChar {
                units: 4000,
                value: None,
            },
            BindValue::Int(None),
        ] {
            bad(&p, |s| *s.params.last_mut().unwrap() = value);
        }
        bad(&p, |s| {
            for n in &mut s.read.as_mut().unwrap().nodes {
                if matches!(n.op, Op::IntList { .. }) {
                    n.nullable = !n.nullable;
                }
            }
        });
        let prior =
            CatalogSnapshot::parse(include_str!("../../../../../posql-catalog/src/lab-v9.toml"))
                .unwrap();
        assert!(!valid_plan(Some(&prior), &p));
    }
    let exists = query(EXISTS, &[("@bag".into(), bag("[]"))]);
    bad(&exists, |s| s.params[0] = BindValue::Int(Some(0)));
    bad(&exists, |s| s.params.swap(0, 1));
    let scalar = checked(
        "SELECT DATEPART(year,Published) AS Y FROM dbo.Products ORDER BY Id",
        &[],
    );
    bad(&scalar, |s| {
        s.relation.as_mut().unwrap().collection_read = true
    });
}

#[test]
fn large_expansions_preserve_integer_null_literals_and_budget_under_not() {
    for (count, negated) in [(17, true), (21, false), (32, true)] {
        let vals = vec!["42"; count].join(",");
        let p = query(
            &format!("o.Id {} IN ({vals})", if negated { "NOT" } else { "" }),
            &[],
        );
        bad(&p, |s| s.relation.as_mut().unwrap().collection_read = false);
        bad(&p, |s| {
            let mut slots = s.read.as_mut().unwrap().nodes.iter_mut().filter_map(|n| {
                if let Op::Literal(slot) = &mut n.op {
                    Some(slot)
                } else {
                    None
                }
            });
            let first = *slots.next().unwrap();
            *slots.next().unwrap() = first;
        });
    }
    let vals = vec!["@n"; 16].join(",");
    let p = query(
        &format!("o.Id IN ({vals},NULL)"),
        &[("@n".into(), BindValue::Int(None))],
    );
    bad(&p, |s| s.relation.as_mut().unwrap().collection_read = false);
    bad(&p, |s| s.params[1] = BindValue::Int(Some(0)));
    bad(&p, |s| s.params.push(BindValue::Int(None)));
}

#[test]
fn order_of_arrays_and_scalar_roles_is_checked_independently_of_wire_order() {
    let a = ("@bag".into(), bag("[]"));
    let b = ("@skip".into(), bag("[]"));
    let rhs = IN.replace("@bag", "@skip");
    let test = format!("({IN} OR {rhs}) AND o.Id IN (@n, 2)");
    let p = query(&test, &[("@n".into(), BindValue::Int(None)), b, a.clone()]);
    let types = |p: &QueryPlan| {
        crate::prepared::catalog_types(p.catalog.as_deref().unwrap()).collect::<Vec<_>>()
    };
    assert_eq!(
        types(&p),
        [
            PgType::INT4_ARRAY,
            PgType::INT4_ARRAY,
            PgType::INT4,
            PgType::INT4
        ]
    );
    bad(&p, |s| {
        for n in &mut s.read.as_mut().unwrap().nodes {
            if let Op::IntList { slot, .. } = &mut n.op {
                *slot = 3 - *slot;
            }
        }
    });
    bad(&p, |s| {
        for n in &mut s.read.as_mut().unwrap().nodes {
            if let Op::Slot(slot) = &mut n.op {
                *slot = 1;
            }
        }
    });
    let shared = query(&format!("{IN} OR {EXISTS}"), &[a]);
    assert_eq!(types(&shared), [PgType::INT4_ARRAY, PgType::INT4]);
    bad(&shared, |s| {
        let rd = s.read.as_mut().unwrap();
        let first = rd.nodes.len();
        rd.nodes.push(ReadNode {
            op: Op::Field((0, 403)),
            kind: Kind::Int,
            nullable: true,
        });
        rd.nodes.push(ReadNode {
            op: Op::IntList {
                field: first,
                slot: 1,
                one: None,
            },
            kind: Kind::Bit,
            nullable: true,
        });
        rd.nodes.push(ReadNode {
            op: Op::Or(rd.filter.unwrap(), first + 1),
            kind: Kind::Bit,
            nullable: true,
        });
        rd.filter = Some(first + 2);
    });
}

#[test]
fn reverse_join_checks_snapshot_origins_nullability_and_key_order_before_begin() {
    let p = checked(
        "SELECT c.Id, o.Id AS Child FROM dbo.Customers c LEFT JOIN dbo.Orders o
        ON c.Id=o.CustomerId WHERE c.RegionId IN (SELECT x.i FROM OPENJSON(@bag) WITH (i int '$') x)
        ORDER BY c.Id,o.Id",
        &[("@bag".into(), bag("[]"))],
    );
    let mutate = |f: fn(&mut QueryPlan)| {
        let mut q = p.clone();
        f(&mut q);
        assert!(!valid_plan(Some(&CATALOG), &q));
    };
    mutate(|q| q.columns[1].nullable = false);
    mutate(|q| q.columns[1].name = q.columns[0].name.clone());
    mutate(|q| {
        q.columns[1].kind = Kind::BigInt;
        let read = q.catalog.as_mut().unwrap().read.as_mut().unwrap();
        read.nodes[read.outputs[1]].kind = Kind::BigInt;
    });
    mutate(|q| {
        let read = q.catalog.as_mut().unwrap().read.as_mut().unwrap();
        let node = read.nodes[0].clone();
        read.nodes.resize(129, node);
    });
    mutate(|q| {
        // Mutate the output and its node together. The LEFT JOIN still requires NULL.
        q.columns[1].nullable = false;
        let read = q.catalog.as_mut().unwrap().read.as_mut().unwrap();
        read.nodes[read.outputs[1]].nullable = false;
    });
    mutate(|q| {
        let spec = q.catalog.as_mut().unwrap();
        spec.relation.as_mut().unwrap().tables[1] = 30;
    });
    mutate(|q| {
        // All columns exist and dependencies match, but this is not a declared FK.
        let spec = q.catalog.as_mut().unwrap();
        spec.relation.as_mut().unwrap().joins[0].from = (1, 403);
        *spec
            .dependencies
            .iter_mut()
            .find(|f| **f == (1, 402))
            .unwrap() = (1, 403);
    });
    mutate(|q| {
        let spec = q.catalog.as_mut().unwrap();
        let read = spec.read.as_mut().unwrap();
        read.order[1].field = (1, 402);
    });
    mutate(|q| {
        let spec = q.catalog.as_mut().unwrap();
        let read = spec.read.as_mut().unwrap();
        let field = read
            .nodes
            .iter_mut()
            .find(|n| n.op == Op::Field((0, 103)))
            .unwrap();
        field.nullable = !field.nullable;
    });
    mutate(|q| {
        q.catalog
            .as_mut()
            .unwrap()
            .read
            .as_mut()
            .unwrap()
            .order
            .pop();
    });
    mutate(|q| q.catalog.as_mut().unwrap().dependencies.swap(1, 2));
    mutate(|q| {
        q.catalog
            .as_mut()
            .unwrap()
            .dependencies
            .retain(|&f| f != (0, 103))
    });
}
