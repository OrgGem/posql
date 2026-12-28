use super::*;
use crate::catalog::valid_plan;
use posql_catalog::CatalogSnapshot;
use posql_core::QueryPlan;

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
        s.read.as_mut().unwrap().nodes[1].op = Op::Slot(usize::MAX)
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
