use super::*;
use crate::catalog::valid_plan;
use posql_core::{
    BindValue, BlockJoin, BlockOrder, BlockOutput, CATALOG_MAPPING_VERSION, Column, OutputOrigin,
    ReadCmp,
};

const LAB: &str = include_str!("../../../../posql-catalog/src/lab-v8.toml");

// Build independently of the compiler. Includes a hidden FK and two Ids
// with different nullability despite both physical columns being NOT NULL.
fn joined(snapshot: &CatalogSnapshot) -> QueryPlan {
    let fields = [Field::Base(0, 101), Field::Base(1, 401)];
    let outputs = fields
        .into_iter()
        .enumerate()
        .map(|(i, field)| BlockOutput {
            column: Column {
                name: "Id".into(),
                kind: Kind::Int,
                nullable: i == 1,
            },
            value: Value::Field(field),
        })
        .collect::<Vec<_>>();
    let columns = outputs.iter().map(|o| o.column.clone()).collect();
    let root = SelectBlock {
        role: Role::Root,
        sources: vec![Source::Base(0), Source::Base(1)],
        joins: vec![BlockJoin {
            kind: JoinKind::Left,
            from: Field::Base(1, 402),
            to: fields[0],
        }],
        outputs,
        predicates: vec![],
        bounds: None,
        order: fields
            .into_iter()
            .map(|field| BlockOrder {
                field,
                descending: false,
            })
            .collect(),
    };
    QueryPlan {
        mapping_version: CATALOG_MAPPING_VERSION,
        source: posql_core::Source::Catalog {
            table_id: 10,
            digest: snapshot.digest(),
        },
        sql: String::new(),
        params: vec![],
        columns,
        catalog: Some(Box::new(CatalogPlan {
            epoch: snapshot.epoch(),
            params: vec![],
            join: None,
            page: None,
            read: None,
            relation: None,
            scoped: None,
            outputs: vec![
                OutputOrigin::Block { ordinal: 0 },
                OutputOrigin::Block { ordinal: 1 },
            ],
            dependencies: vec![(0, 101), (1, 401), (1, 402)],
            blocks: Some(BlockPlan {
                tables: vec![10, 40],
                blocks: vec![root],
            }),
        })),
    }
}

fn accepts(snapshot: &CatalogSnapshot, plan: &QueryPlan) -> bool {
    if !valid_plan(Some(snapshot), plan) {
        return false;
    }
    let spec = plan.catalog.as_deref().unwrap();
    let graph = spec.blocks.as_ref().unwrap();
    let physical = graph
        .tables
        .iter()
        .map(|&id| {
            let table = snapshot.by_id(id).unwrap();
            Verified {
                table,
                oid: id + 1000,
                attnums: (1..=table.columns.len() as i16).collect(),
            }
        })
        .collect::<Vec<_>>();
    let mut verifier = Verifier {
        graph,
        sources: &physical.iter().collect::<Vec<_>>(),
        fields: BTreeSet::new(),
        edges: vec![],
    };
    verifier.verify(spec).is_ok()
}

#[test]
fn shape_origin_key_and_dependency_are_independently_required() {
    let snapshot = CatalogSnapshot::parse(LAB).unwrap();
    let plan = joined(&snapshot);
    assert!(accepts(&snapshot, &plan));
    let bad = |change: fn(&mut CatalogPlan)| {
        let mut wrong = plan.clone();
        change(wrong.catalog.as_mut().unwrap());
        assert!(!accepts(&snapshot, &wrong));
    };
    bad(|s| s.blocks = None);
    bad(|s| s.outputs.swap(0, 1));
    bad(|s| {
        s.outputs[1] = OutputOrigin::Mapped {
            occurrence: 1,
            column_id: 401,
        }
    });
    bad(|s| s.dependencies.truncate(2));
    bad(|s| s.dependencies.push((1, 403)));
    bad(|s| s.dependencies.swap(1, 2));
    bad(|s| s.blocks.as_mut().unwrap().tables.push(70));
    bad(|s| s.blocks.as_mut().unwrap().blocks[0].order.truncate(1));
    bad(|s| s.blocks.as_mut().unwrap().blocks[0].order.reverse());
    bad(|s| s.blocks.as_mut().unwrap().blocks[0].joins[0].kind = JoinKind::Inner);
    bad(|s| s.blocks.as_mut().unwrap().blocks[0].joins[0].from = Field::Base(255, 402));
    bad(|s| s.blocks.as_mut().unwrap().blocks[0].sources[0] = Source::Derived(0));
    bad(|s| s.blocks.as_mut().unwrap().blocks[0].sources[1] = Source::Base(0));
    bad(|s| s.blocks.as_mut().unwrap().blocks[0].outputs[1].value = Value::Scalar(255));
}

#[test]
fn one_statement_shares_the_node_slot_and_dependency_budgets() {
    let snapshot = CatalogSnapshot::parse(LAB).unwrap();
    let mut plan = joined(&snapshot);
    let shape = |p: &QueryPlan| valid_plan(Some(&snapshot), p);
    let set = |p: &mut QueryPlan, slots: usize, null_tests: usize| {
        let spec = p.catalog.as_mut().unwrap();
        spec.params = vec![BindValue::Int(Some(1)); slots];
        let block = &mut spec.blocks.as_mut().unwrap().blocks[0];
        let field = Field::Base(0, 101);
        block.predicates = (1..=slots)
            .map(|slot| Predicate::Compare(ReadCmp::Ge, Atom::Field(field), Atom::Slot(slot)))
            .chain(std::iter::repeat_n(
                Predicate::IsNull {
                    field,
                    negated: true,
                },
                null_tests,
            ))
            .collect();
    };
    // Seven projection/order/join nodes and 121 predicate nodes.
    set(&mut plan, 29, 2);
    assert!(accepts(&snapshot, &plan));
    set(&mut plan, 30, 1);
    assert!(!shape(&plan));
    // Isolate the outer slot and dependency limits. Unused slots/fields
    // must still fail semantic verification even at a legal vector size.
    let mut spec = plan.catalog.take().unwrap();
    spec.blocks = None;
    spec.outputs = vec![
        OutputOrigin::Mapped {
            occurrence: 0,
            column_id: 101
        };
        2
    ];
    spec.params.resize(32, BindValue::Int(Some(1)));
    spec.dependencies.resize(256, (0, 101));
    plan.catalog = Some(spec);
    assert!(shape(&plan));
    plan.catalog
        .as_mut()
        .unwrap()
        .params
        .push(BindValue::Int(Some(1)));
    assert!(!shape(&plan));
    plan.catalog.as_mut().unwrap().params.pop();
    plan.catalog.as_mut().unwrap().dependencies.push((0, 101));
    assert!(!shape(&plan));
}

#[test]
fn duplicate_labels_keep_physical_positions_across_self_and_chained_joins() {
    let snapshot = CatalogSnapshot::parse(LAB).unwrap();
    for sql in [
        "SELECT o.Id,c.Id FROM dbo.Orders o INNER JOIN dbo.Customers c ON o.CustomerId=c.Id ORDER BY o.Id",
        "SELECT c.Id,o.Id FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId ORDER BY c.Id,o.Id DESC",
        "SELECT o.Id,c.Id,r.Id,r.Active FROM dbo.Orders o JOIN dbo.Customers c ON o.CustomerId=c.Id LEFT JOIN dbo.Regions r ON c.RegionId=r.Id WHERE o.Id<=105 ORDER BY o.Id",
        "SELECT cur.Id,prev.Id FROM dbo.Orders cur LEFT JOIN dbo.Orders prev ON prev.Id=cur.PreviousOrderId ORDER BY cur.Id",
    ] {
        let plan = posql_compiler::compile_catalog(&snapshot, sql, &[]).unwrap();
        assert!(accepts(&snapshot, &plan), "{sql}");
    }
}

#[test]
fn sibling_exports_are_local_and_bind_roles_are_global() {
    let snapshot = CatalogSnapshot::parse(LAB).unwrap();
    let sql = "SELECT p.K,s.Parcel FROM
        (SELECT x.Id AS K FROM dbo.Orders x ORDER BY x.Id
         OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY) p
        LEFT JOIN (SELECT x.OrderId AS OwnerId,x.Id AS Parcel FROM dbo.Shipments x
                   WHERE x.DeliveredDay>=@floor) s ON p.K=s.OwnerId ORDER BY p.K,s.Parcel DESC";
    let args = [
        ("@floor".into(), Some(9)),
        ("@take".into(), Some(3)),
        ("@skip".into(), Some(1)),
    ];
    let plan = posql_compiler::compile_catalog(&snapshot, sql, &args).unwrap();
    assert!(accepts(&snapshot, &plan));
    let bad = |change: fn(&mut [SelectBlock])| {
        let mut wrong = plan.clone();
        change(
            &mut wrong
                .catalog
                .as_mut()
                .unwrap()
                .blocks
                .as_mut()
                .unwrap()
                .blocks,
        );
        assert!(!accepts(&snapshot, &wrong));
    };
    bad(|b| b[0].sources[1] = Source::Derived(1));
    bad(|b| b[0].outputs[1].value = Value::Field(Field::Base(1, 701)));
    bad(|b| b[1].order[0].descending = true);
    bad(|b| b[2].outputs[0].value = Value::Field(Field::Derived(1, 0)));
    bad(|b| b[2].predicates.clear());
    bad(|b| {
        b[2].predicates[0] =
            Predicate::Compare(ReadCmp::Ge, Atom::Field(Field::Base(1, 703)), Atom::Slot(1))
    });
    bad(|b| {
        b[2].predicates[0] =
            Predicate::Compare(ReadCmp::Ge, Atom::Field(Field::Base(1, 702)), Atom::Slot(3))
    });
    bad(|b| b[2].outputs[1].column.name = b[2].outputs[0].column.name.clone());
    let same = sql.replace("@take", "@skip").replace("@floor", "@skip");
    let mut shared = posql_compiler::compile_catalog(&snapshot, &same, &args[2..]).unwrap();
    assert!(accepts(&snapshot, &shared));
    shared.catalog.as_mut().unwrap().params[0] = BindValue::Int(Some(0));
    assert!(!accepts(&snapshot, &shared));
}

#[test]
fn scalar_blocks_prove_correlation_top_literal_and_remaining_composite_key() {
    let snapshot = CatalogSnapshot::parse(LAB).unwrap();
    let sql = "SELECT o.Id,
        (SELECT COUNT(*) FROM dbo.OrderLines l WHERE l.OrderId=o.Id) AS N,
        (SELECT TOP(1) l.Quantity FROM dbo.OrderLines l WHERE l.OrderId=o.Id ORDER BY l.LineNo) AS Q
        FROM dbo.Orders o ORDER BY o.Id";
    let plan = posql_compiler::compile_catalog(&snapshot, sql, &[]).unwrap();
    assert!(accepts(&snapshot, &plan));
    let bad = |change: fn(&mut [SelectBlock])| {
        let mut wrong = plan.clone();
        change(
            &mut wrong
                .catalog
                .as_mut()
                .unwrap()
                .blocks
                .as_mut()
                .unwrap()
                .blocks,
        );
        assert!(!accepts(&snapshot, &wrong));
    };
    bad(|b| b[1].role = b[2].role);
    bad(|b| b[0].outputs[1].value = Value::Scalar(2));
    bad(|b| b[2].order[0].field = Field::Base(2, 504));
    bad(|b| b[2].order[0].field = Field::Base(1, 502));
    bad(|b| b[2].outputs[0].column.nullable = true);
    bad(|b| {
        b[2].role = Role::First(ScopeEdge {
            from: (2, 501),
            to: (1, 502),
        })
    });
    bad(|b| {
        b[2].predicates.push(Predicate::Compare(
            ReadCmp::Ge,
            Atom::Field(Field::Base(2, 504)),
            Atom::Slot(1),
        ))
    });
    bad(|b| b[2].bounds = None);
    for n in [None, Some(0), Some(2)] {
        let mut wrong = plan.clone();
        wrong.catalog.as_mut().unwrap().params[0] = BindValue::Int(n);
        assert!(!accepts(&snapshot, &wrong));
    }
}
