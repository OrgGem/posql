use super::*;
use crate::catalog::valid_plan;
use posql_catalog::CatalogSnapshot;
use posql_core::{QueryPlan, Value};

const LAB: &str = include_str!("../../../../posql-catalog/src/lab-v7.toml");

fn plan(sql: &str, args: &[(&str, BindValue)]) -> QueryPlan {
    let catalog = CatalogSnapshot::parse(LAB).unwrap();
    let params = args
        .iter()
        .map(|(name, value)| (name.to_string(), value.clone()))
        .collect::<Vec<_>>();
    let plan = posql_compiler::compile_catalog_typed(&catalog, sql, &params).unwrap();
    assert!(accepts(&catalog, &plan));
    plan
}

// Mock the result of the physical catalog check, independently of the
// compiler output. The TLS lab checks actual FK edges, OIDs and attnums.
fn accepts(catalog: &CatalogSnapshot, plan: &QueryPlan) -> bool {
    if !valid_plan(Some(catalog), plan) {
        return false;
    }
    let spec = plan.catalog.as_ref().unwrap();
    let read = spec.read.as_ref().unwrap();
    let rel = spec.relation.as_ref().unwrap();
    let verified = rel
        .tables
        .iter()
        .map(|&id| {
            let table = catalog.by_id(id).unwrap();
            Verified {
                table,
                oid: id,
                attnums: (1..=table.columns.len() as i16).collect(),
            }
        })
        .collect::<Vec<_>>();
    verify(
        read,
        spec,
        rel,
        &verified.iter().collect::<Vec<_>>(),
        &plan.columns,
    )
    .is_ok()
}

fn rejected(plan: &QueryPlan, mutate: impl FnOnce(&mut CatalogPlan)) {
    let mut invalid = plan.clone();
    mutate(invalid.catalog.as_mut().unwrap());
    assert!(!accepts(&CatalogSnapshot::parse(LAB).unwrap(), &invalid));
}

#[test]
fn expressions_form_a_bounded_tree_with_no_dangling_links() {
    let p = plan("SELECT Id FROM dbo.Customers WHERE 0=1 ORDER BY Id", &[]);
    let old =
        CatalogSnapshot::parse(include_str!("../../../../posql-catalog/src/lab-v6.toml")).unwrap();
    assert!(!valid_plan(Some(&old), &p));
    rejected(&p, |s| s.relation = None);
    rejected(&p, |s| s.read.as_mut().unwrap().outputs[0] = usize::MAX);
    rejected(&p, |s| s.read.as_mut().unwrap().filter = None);
    rejected(&p, |s| s.read.as_mut().unwrap().nodes[1].op = Op::Slot(0));
    rejected(&p, |s| {
        s.read.as_mut().unwrap().nodes[1].op = Op::Literal(usize::MAX)
    });
    rejected(&p, |s| {
        // Even a type-consistent named slot cannot replace one operand
        // of an equality between two integer literals.
        let proof = s.read.as_mut().unwrap();
        proof.nodes[1].op = Op::Slot(1);
        proof.nodes[1].nullable = true;
        proof.nodes[3].nullable = true;
    });
    rejected(&p, |s| s.read.as_mut().unwrap().nodes[3].op = Op::Not(3));
    rejected(&p, |s| s.read.as_mut().unwrap().nodes[3].op = Op::And(1, 1));
    rejected(&p, |s| s.params.push(BindValue::Int(Some(0))));
    rejected(&p, |s| s.dependencies.push((0, 103)));
    rejected(&p, |s| {
        s.read.as_mut().unwrap().nodes[0].op = Op::Field((u8::MAX, 101))
    });
    rejected(&p, |s| {
        s.read.as_mut().unwrap().nodes[0].kind = Kind::BigInt
    });
    rejected(&p, |s| s.read.as_mut().unwrap().nodes[3].nullable = true);
    rejected(&p, |s| {
        let rd = s.read.as_mut().unwrap();
        for _ in 0..15 {
            let id = rd.nodes.len();
            rd.nodes.push(ReadNode {
                op: Op::Not(id - 1),
                kind: Kind::Bit,
                nullable: false,
            });
            rd.filter = Some(id);
        }
    });
}

#[test]
fn case_named_result_can_be_null_on_rebind_but_literals_cannot() {
    let sql = "SELECT CASE WHEN Id=1 THEN @v WHEN Id=2 THEN 2 ELSE 0 END AS Band FROM dbo.Orders";
    let bind = |value| plan(sql, &[("@v", BindValue::Int(value))]);
    let first = bind(Some(7));
    let second = bind(None);
    assert!(first.columns[0].nullable);
    assert_eq!(first.columns, second.columns);
    let proof = |p: QueryPlan| p.catalog.unwrap().read.unwrap();
    assert_eq!(proof(first.clone()), proof(second));
    rejected(&first, |s| s.params[0] = BindValue::Int(None));
    rejected(&first, |s| {
        let nodes = &mut s.read.as_mut().unwrap().nodes;
        nodes
            .iter_mut()
            .find(|n| n.op == Op::Slot(2))
            .unwrap()
            .nullable = false;
    });
    rejected(&first, |s| {
        let nodes = &mut s.read.as_mut().unwrap().nodes;
        nodes
            .iter_mut()
            .find(|n| n.op == Op::Literal(1))
            .unwrap()
            .op = Op::Slot(1);
    });
}

#[test]
fn case_checks_arm_sources_nullability_and_projection_inputs() {
    let p = plan(
        "SELECT Id, CASE WHEN PreviousOrderId IS NULL THEN 0
        WHEN PreviousOrderId < @pivot THEN 1 ELSE 2 END AS Band
        FROM dbo.Orders WHERE Id <= @n ORDER BY Id",
        &[
            ("@n", BindValue::Int(Some(105))),
            ("@pivot", BindValue::Int(Some(102))),
        ],
    );
    rejected(&p, |s| s.dependencies.retain(|&f| f != (0, 403)));
    rejected(&p, |s| s.read.as_mut().unwrap().nodes[1].nullable = false);
    rejected(&p, |s| {
        let OutputOrigin::Computed { slots, .. } = &mut s.outputs[1] else {
            panic!()
        };
        slots.swap(0, 1);
    });
    rejected(&p, |s| {
        let OutputOrigin::Computed { columns, .. } = &mut s.outputs[1] else {
            panic!()
        };
        columns[0] = (0, 401);
    });
    let list = (1..=20)
        .map(|n| n.to_string())
        .collect::<Vec<_>>()
        .join(",");
    let sql = format!("SELECT Id FROM dbo.Customers WHERE Id IN ({list}) ORDER BY RegionId");
    let p = plan(&sql, &[]);
    rejected(&p, |s| s.dependencies.retain(|&f| f != (0, 103)));
    rejected(&p, |s| {
        let proof = s.read.as_mut().unwrap();
        let inner = proof.filter.unwrap();
        proof.filter = Some(proof.nodes.len());
        proof.nodes.push(ReadNode {
            op: Op::Not(inner),
            kind: Kind::Bit,
            nullable: false,
        });
    });
    rejected(&p, |s| {
        let Op::In(_, args) = &mut s.read.as_mut().unwrap().nodes.last_mut().unwrap().op else {
            panic!()
        };
        args.push(2);
    });
}

#[test]
fn typed_pages_separate_prefix_from_order_and_validate_every_bound() {
    let sql = r"SELECT c.Id AS C, o.Id AS O FROM dbo.Customers c
        LEFT JOIN dbo.Orders o ON o.CustomerId=c.Id
        WHERE c.Name IS NOT NULL AND c.Name LIKE @p ESCAPE N'\'
        ORDER BY c.Id,o.Id OFFSET @i ROWS FETCH NEXT @i ROWS ONLY";
    let text = |units, value| BindValue::NVarChar { units, value };
    let p = plan(
        sql,
        &[
            ("@p", text(50, Some("Huế%".into()))),
            ("@i", BindValue::Int(Some(1))),
        ],
    );
    rejected(&p, |s| s.params[0] = text(40, Some("Huế".into())));
    rejected(&p, |s| s.params[0] = text(50, None));
    rejected(&p, |s| s.params[0] = text(50, Some("%".repeat(25))));
    rejected(&p, |s| s.params[1] = BindValue::Int(Some(0)));
    rejected(&p, |s| s.dependencies.retain(|&key| key != (0, 102)));
    rejected(&p, |s| s.page.as_mut().unwrap().order.truncate(1));
    rejected(&p, |s| s.page.as_mut().unwrap().order[0].field = (0, 102));
    rejected(&p, |s| {
        s.page.as_mut().unwrap().bounds = PageBounds::OffsetFetch { skip: 1, take: 2 }
    });
    rejected(&p, |s| {
        s.relation.as_mut().unwrap().joins[0].kind = JoinKind::Inner
    });
    let disabled = CatalogSnapshot::parse(&LAB.replace(r#", prefix = "ordinal""#, "")).unwrap();
    assert!(!accepts(&disabled, &p));

    let sql = "SELECT l.OrderId,l.LineNo,l.ProductId FROM dbo.OrderLines l
        JOIN dbo.Products p ON p.Id=l.ProductId WHERE p.Price>=@price
        ORDER BY l.OrderId,l.LineNo,p.Id OFFSET 0 ROWS FETCH NEXT 9 ROWS ONLY";
    let price = |scale| {
        BindValue::new(
            Kind::Decimal {
                precision: 12,
                scale,
            },
            Value::Decimal(999),
        )
        .unwrap()
    };
    let p = plan(sql, &[("@price", price(2))]);
    rejected(&p, |s| s.params[0] = price(3));
    rejected(&p, |s| s.dependencies.retain(|&field| field != (1, 306)));
    rejected(&p, |s| s.page.as_mut().unwrap().order[2].field = (1, 306));
}

#[test]
fn exists_uses_its_child_source_and_distinct_fixed_integer_slots() {
    let sql = "SELECT CASE WHEN EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=@n)
        THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END";
    let p = plan(sql, &[("@n", BindValue::Int(Some(1)))]);
    rejected(&p, |s| s.dependencies.clear());
    rejected(&p, |s| s.params[0] = BindValue::Int(Some(0)));
    rejected(&p, |s| s.params[2] = BindValue::Int(Some(0)));
    rejected(&p, |s| s.params[3] = BindValue::Int(Some(1)));
    rejected(&p, |s| {
        let proof = s.read.as_mut().unwrap();
        proof.nodes[proof.outputs[0]].op = Op::Exists {
            one: 1,
            yes: 2,
            no: 4,
        };
        let OutputOrigin::Computed { slots, .. } = &mut s.outputs[0] else {
            panic!()
        };
        slots[1] = 2; // even if both values are 1, the filter cannot supply THEN
    });
    rejected(&p, |s| {
        let proof = s.read.as_mut().unwrap();
        proof.nodes[proof.outputs[0]].nullable = true;
    });
}

#[test]
fn unique_lookup_requires_every_non_nullable_pk_under_and() {
    let sql = "SELECT TOP (2) Quantity FROM dbo.OrderLines WHERE OrderId=@n AND 1=LineNo";
    let p = plan(sql, &[("@n", BindValue::Int(Some(101)))]);
    rejected(&p, |s| s.params[0] = BindValue::Int(Some(1)));
    rejected(&p, |s| s.params[1] = BindValue::Int(None));
    rejected(&p, |s| s.page.as_mut().unwrap().domain = PageDomain::Join);
    rejected(&p, |s| {
        let proof = s.read.as_mut().unwrap();
        let root = &mut proof.nodes[proof.filter.unwrap()];
        let Op::And(a, b) = root.op else { panic!() };
        root.op = Op::Or(a, b);
    });
    for field in [(0, 501), (0, 503)] {
        rejected(&p, |s| {
            let proof = s.read.as_mut().unwrap();
            let key = proof
                .nodes
                .iter_mut()
                .find(|n| n.op == Op::Field((0, 502)))
                .unwrap();
            key.op = Op::Field(field);
            s.dependencies.retain(|&f| f != (0, 502));
            if !s.dependencies.contains(&field) {
                s.dependencies.push(field);
            }
        });
    }
    rejected(&p, |s| {
        let proof = s.read.as_mut().unwrap();
        let term = proof
            .nodes
            .iter_mut()
            .find(|n| n.op == Op::Slot(2))
            .unwrap();
        term.op = Op::Slot(1);
    });
}

#[test]
fn grouped_page_covers_the_group_keys_and_all_inputs_of_having() {
    let p = plan(
        "SELECT o.CustomerId, COUNT(*) AS Lines FROM dbo.Orders o
        INNER JOIN dbo.OrderLines l ON o.Id=l.OrderId GROUP BY o.CustomerId,l.ProductId
        HAVING COUNT(*)>=@minimum ORDER BY o.CustomerId,l.ProductId
        OFFSET @k ROWS FETCH NEXT @k ROWS ONLY",
        &[
            ("@k", BindValue::Int(Some(2))),
            ("@minimum", BindValue::Int(Some(1))),
        ],
    );
    rejected(&p, |s| s.page.as_mut().unwrap().order.truncate(1));
    rejected(&p, |s| s.page.as_mut().unwrap().domain = PageDomain::Join);
    rejected(&p, |s| s.page.as_mut().unwrap().order[1].field = (0, 401));
    rejected(&p, |s| s.read.as_mut().unwrap().groups[1] = (0, 401));
    rejected(&p, |s| s.read.as_mut().unwrap().groups[1] = (0, 402));
    rejected(&p, |s| s.dependencies.retain(|&f| f != (1, 503)));
    rejected(&p, |s| s.relation.as_mut().unwrap().grouped = false);
    rejected(&p, |s| {
        let read = s.read.as_mut().unwrap();
        let Op::Compare(_, left, _) = read.nodes[read.having.unwrap()].op else {
            panic!()
        };
        read.nodes[left].op = Op::Field((0, 402));
    });
}

#[test]
fn conditional_count_uses_only_its_own_guarded_field_and_one_slot() {
    let p = plan(
        "SELECT c.Id, COUNT(CASE WHEN o.Id IS NOT NULL THEN 1 END) AS N
        FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId
        WHERE c.Id<=@n GROUP BY c.Id ORDER BY c.Id",
        &[("@n", BindValue::Int(Some(9)))],
    );
    rejected(&p, |s| s.params[0] = BindValue::Int(Some(0)));
    rejected(&p, |s| s.params[0] = BindValue::Int(None));
    rejected(&p, |s| s.outputs[1] = OutputOrigin::CountStar);
    rejected(&p, |s| {
        s.read.as_mut().unwrap().nodes[1].op = Op::CountIf((0, 101), 1)
    });
    rejected(&p, |s| s.read.as_mut().unwrap().nodes[1].nullable = false);
    rejected(&p, |s| s.dependencies.retain(|&f| f != (1, 401)));
}

#[test]
fn independent_parents_must_not_share_a_child() {
    let p = plan("SELECT Id FROM dbo.Customers WHERE 0=1 ORDER BY Id", &[]);
    let mut spec = *p.catalog.unwrap();
    let mut proof = spec.read.take().unwrap();
    // The original comparison (3) is reachable from two different nodes.
    // All indices are backward and no node is orphaned.
    for op in [Op::Not(3), Op::Not(3), Op::And(4, 5)] {
        proof.nodes.push(ReadNode {
            op,
            kind: Kind::Bit,
            nullable: false,
        });
    }
    proof.filter = Some(6);
    assert!(!valid_shape(&spec, &proof));
}

#[test]
fn size_is_checked_before_indexing_the_fixed_depth_and_visit_arrays() {
    let p = plan("SELECT Id FROM dbo.Customers WHERE 0=1 ORDER BY Id", &[]);
    let mut spec = *p.catalog.unwrap();
    let mut proof = spec.read.take().unwrap();
    proof.filter = None;
    // Isolate the two shape limits, independent of types or logical origins.
    for (depths, expected) in [
        (vec![16; 8], true),
        (vec![16, 16, 16, 16, 16, 16, 16, 16, 1], false),
        (vec![16, 16, 16, 16, 16, 16, 15, 17], false),
    ] {
        spec.outputs.resize(depths.len(), OutputOrigin::CountStar);
        proof.outputs.clear();
        proof.nodes.clear();
        for depth in depths {
            for level in 0..depth {
                proof.nodes.push(ReadNode {
                    op: if level == 0 {
                        Op::Field((0, 101))
                    } else {
                        Op::Not(proof.nodes.len() - 1)
                    },
                    kind: Kind::Bit,
                    nullable: false,
                });
            }
            proof.outputs.push(proof.nodes.len() - 1);
        }
        assert_eq!(valid_shape(&spec, &proof), expected);
    }
}

const LAB9: &str = include_str!("../../../../posql-catalog/src/lab-v9.toml");

fn scalar_plan(sql: &str, args: &[(String, BindValue)]) -> QueryPlan {
    let catalog = CatalogSnapshot::parse(LAB9).unwrap();
    let query = posql_compiler::compile_catalog_typed(&catalog, sql, args).unwrap();
    assert!(accepts(&catalog, &query), "{sql}");
    let older =
        CatalogSnapshot::parse(include_str!("../../../../posql-catalog/src/lab-v8.toml")).unwrap();
    assert!(!valid_plan(Some(&older), &query));
    query
}

fn corrupt(plan: &QueryPlan, mutate: impl FnOnce(&mut CatalogPlan)) {
    let mut invalid = plan.clone();
    mutate(invalid.catalog.as_mut().unwrap());
    assert!(!accepts(&CatalogSnapshot::parse(LAB9).unwrap(), &invalid));
}

#[test]
fn temporal_inputs_have_ordered_sources_nullable_dates_and_complete_keys() {
    let plan = scalar_plan(
        "SELECT p.Id, DATEDIFF(day,p.Published,CAST(p.Updated AS date)) AS Days
        FROM dbo.Products p WHERE DATEPART(year,p.Updated)=@n ORDER BY p.Id",
        &[("@n".into(), BindValue::Int(Some(2024)))],
    );
    corrupt(&plan, |s| s.read = None);
    corrupt(&plan, |s| s.read.as_mut().unwrap().order.clear());
    corrupt(&plan, |s| {
        s.read.as_mut().unwrap().order[0].field = (0, 308)
    });
    corrupt(&plan, |s| s.dependencies.retain(|&f| f != (0, 307)));
    corrupt(&plan, |s| {
        let OutputOrigin::Computed { columns, .. } = &mut s.outputs[1] else {
            panic!()
        };
        columns.reverse();
    });
    corrupt(&plan, |s| {
        let read = s.read.as_mut().unwrap();
        let id = read.outputs[1];
        let Op::DateDiffDay(a, b) = read.nodes[id].op else {
            panic!()
        };
        read.nodes[id].op = Op::DateDiffDay(b, a);
    });
    corrupt(&plan, |s| {
        let read = s.read.as_mut().unwrap();
        let node = read
            .nodes
            .iter_mut()
            .find(|n| matches!(n.op, Op::ToDate(_)))
            .unwrap();
        node.kind = Kind::DateTime2(3);
    });
    corrupt(&plan, |s| {
        let read = s.read.as_mut().unwrap();
        read.nodes[read.filter.unwrap()].nullable = false;
    });
    let hidden = scalar_plan(
        "SELECT Id FROM dbo.Products WHERE DATEPART(month,Published) IS NOT NULL ORDER BY Id",
        &[],
    );
    corrupt(&hidden, |s| s.dependencies.retain(|&f| f != (0, 307)));
    corrupt(&hidden, |s| {
        let read = s.read.as_mut().unwrap();
        let id = read.filter.unwrap();
        read.nodes[id].op = Op::Not(id - 1);
    });
}

#[test]
fn temporal_slots_keep_tsql_input_order_and_cannot_claim_a_non_nullable_rpc() {
    let date = |v| BindValue::new(Kind::Date, v).unwrap();
    let plan = scalar_plan(
        "SELECT DATEDIFF(day,@a,@b) AS Days FROM dbo.Products
        WHERE DATEPART(month,@b)=Id ORDER BY Id",
        &[
            ("@b".into(), date(Value::Date(0))),
            ("@a".into(), date(Value::Null)),
        ],
    );
    corrupt(&plan, |s| {
        let OutputOrigin::Computed { slots, .. } = &mut s.outputs[0] else {
            panic!()
        };
        slots.reverse();
    });
    corrupt(&plan, |s| s.params[1] = BindValue::Int(Some(5)));
    corrupt(&plan, |s| {
        s.read.as_mut().unwrap().nodes[0].nullable = false
    });
    corrupt(&plan, |s| {
        let read = s.read.as_mut().unwrap();
        read.nodes[read.outputs[0]].op = Op::DateDiffDay(0, 0);
    });
}

#[test]
fn decimal_provenance_is_checked_even_when_nulls_are_filled() {
    let plan = scalar_plan(
        "SELECT COALESCE(Amount,0.0)+COALESCE(Amount,0.0) AS Twice
        FROM dbo.Payments ORDER BY Id",
        &[],
    );
    corrupt(&plan, |s| {
        let OutputOrigin::Computed { slots, .. } = &mut s.outputs[0] else {
            panic!()
        };
        slots.reverse();
    });
    corrupt(&plan, |s| {
        let zero = s.params[0].kind();
        s.params[1] = BindValue::new(zero, Value::Decimal(1)).unwrap();
    });
    corrupt(&plan, |s| {
        let zero = s.params[0].kind();
        s.params[1] = BindValue::new(zero, Value::Null).unwrap();
    });
    corrupt(&plan, |s| {
        let nodes = &mut s.read.as_mut().unwrap().nodes;
        nodes
            .iter_mut()
            .find(|n| n.op == Op::DecimalZero(2))
            .unwrap()
            .op = Op::DecimalZero(1);
        s.params.pop();
        let OutputOrigin::Computed { slots, .. } = &mut s.outputs[0] else {
            panic!()
        };
        slots.pop();
    });
    corrupt(&plan, |s| {
        let nodes = &mut s.read.as_mut().unwrap().nodes;
        nodes
            .iter_mut()
            .find(|n| matches!(n.op, Op::DecimalCoalesce(..)))
            .unwrap()
            .nullable = true;
    });
    corrupt(&plan, |s| {
        let read = s.read.as_mut().unwrap();
        let Op::DecimalAdd(a, b) = read.nodes[read.outputs[0]].op else {
            panic!()
        };
        read.nodes[read.outputs[0]].op = Op::DecimalMul(a, b);
        let OutputOrigin::Computed { op, .. } = &mut s.outputs[0] else {
            panic!()
        };
        *op = ComputeOp::DecimalMul;
    });
}

#[test]
fn numeric_precision_is_recomputed_in_both_projection_and_filter() {
    for (operand, p, s) in [("Id", 23, 2), ("CAST(Id AS decimal(12,2))", 25, 4)] {
        let q = scalar_plan(
            &format!(
                "SELECT {operand}*Price AS Product FROM dbo.Products WHERE Price+Price<=Price ORDER BY Id"
            ),
            &[],
        );
        assert_eq!(
            q.columns[0].kind,
            Kind::Decimal {
                precision: p,
                scale: s
            }
        );
        corrupt(&q, |spec| {
            let nodes = &mut spec.read.as_mut().unwrap().nodes;
            nodes
                .iter_mut()
                .find(|n| matches!(n.op, Op::DecimalAdd(..)))
                .unwrap()
                .kind = Kind::Decimal {
                precision: 12,
                scale: 2,
            };
        });
        let mut wrong = q.clone();
        let spec = wrong.catalog.as_mut().unwrap();
        let read = spec.read.as_mut().unwrap();
        let OutputOrigin::Computed { kind, .. } = &mut spec.outputs[0] else {
            panic!()
        };
        *kind = Kind::Decimal {
            precision: p - 1,
            scale: s,
        };
        read.nodes[read.outputs[0]].kind = *kind;
        wrong.columns[0].kind = *kind;
        assert!(!accepts(&CatalogSnapshot::parse(LAB9).unwrap(), &wrong));
    }
}

#[test]
fn scalar_join_order_requires_each_key_and_the_true_order_of_hidden_sources() {
    let many = scalar_plan(
        "SELECT o.Id,p.Id AS PaymentId,COALESCE(p.Amount,0.0) AS Net
        FROM dbo.Orders o LEFT JOIN dbo.Payments p ON p.OrderId=o.Id ORDER BY o.Id,p.Id",
        &[],
    );
    corrupt(&many, |s| {
        s.read.as_mut().unwrap().order.pop();
    });
    corrupt(&many, |s| {
        s.relation.as_mut().unwrap().joins[0].kind = JoinKind::Inner
    });
    let lines = scalar_plan(
        "SELECT l.OrderId,l.LineNo,CAST(l.Quantity AS decimal(12,2))*p.Price AS Total
        FROM dbo.OrderLines l JOIN dbo.Products p ON p.Id=l.ProductId
        WHERE p.Price+p.Price<=l.LineTotal ORDER BY l.OrderId,l.LineNo",
        &[],
    );
    corrupt(&lines, |s| {
        s.read.as_mut().unwrap().order.remove(1);
    });
    corrupt(&lines, |s| s.dependencies.reverse());
    corrupt(&lines, |s| {
        let last = s.dependencies.len() - 1;
        s.dependencies.swap(last - 1, last);
    });
    corrupt(&lines, |s| {
        s.dependencies.pop();
    });
}

#[test]
fn declared_dependencies_are_capped_before_any_io_then_checked_for_membership() {
    let mut plan = scalar_plan(
        "SELECT DATEPART(year,Published) AS Y FROM dbo.Products ORDER BY Id",
        &[],
    );
    let catalog = CatalogSnapshot::parse(LAB9).unwrap();
    // Artificial inputs isolate the structural budget. Even 256 claimed
    // dependencies must be rejected under locks if not present in the proof.
    plan.catalog.as_mut().unwrap().dependencies = (1..=256).map(|n| (0, n)).collect();
    assert!(valid_plan(Some(&catalog), &plan));
    assert!(!accepts(&catalog, &plan));
    plan.catalog.as_mut().unwrap().dependencies.push((0, 257));
    assert!(!valid_plan(Some(&catalog), &plan));
}

#[test]
fn where_only_expressions_and_their_route_marker_must_survive_together() {
    let catalog = CatalogSnapshot::parse(LAB9).unwrap();
    for predicate in ["DATEPART(year,Published) = 2024", "Price + Price > Price"] {
        let query = scalar_plan(
            &format!("SELECT Id FROM dbo.Products WHERE {predicate} ORDER BY Id"),
            &[],
        );
        let spec = query.catalog.as_ref().unwrap();
        assert!(matches!(
            spec.outputs.as_slice(),
            [OutputOrigin::Mapped { .. }]
        ));
        assert!(spec.relation.as_ref().unwrap().expression_read);
        let mut missing = query.clone();
        missing.catalog.as_mut().unwrap().read = None;
        assert!(!valid_plan(Some(&catalog), &missing));
        let mut wrong = query;
        wrong
            .catalog
            .as_mut()
            .unwrap()
            .relation
            .as_mut()
            .unwrap()
            .expression_read = false;
        assert!(!valid_plan(Some(&catalog), &wrong));
    }

    // Also reject a legacy expression forest marked as a new scalar read.
    let mut prior = posql_compiler::compile_catalog(
        &catalog,
        "SELECT Id FROM dbo.Products WHERE 0=1 ORDER BY Id",
        &[],
    )
    .unwrap();
    assert!(valid_plan(Some(&catalog), &prior));
    let spec = prior.catalog.as_mut().unwrap();
    assert!(spec.read.is_some());
    spec.relation.as_mut().unwrap().expression_read = true;
    assert!(!valid_plan(Some(&catalog), &prior));
}

mod collections;
