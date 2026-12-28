use super::*;
use crate::catalog::valid_plan;
use posql_catalog::CatalogSnapshot;
use posql_core::{PageOrder, QueryPlan};

// Exercise the adapter's proof on independently supplied page descriptors.
// The separate TLS lab sends the paged SQL produced by the compiler to PG.
fn sample(sql: &str, domain: PageDomain, fields: &[Field]) -> (CatalogSnapshot, QueryPlan) {
    let catalog =
        CatalogSnapshot::parse(include_str!("../../../../posql-catalog/src/lab-v6.toml")).unwrap();
    let mut p = posql_compiler::compile_catalog_typed(
        &catalog,
        sql,
        &[("@n".into(), BindValue::Int(Some(1)))],
    )
    .unwrap();
    p.catalog.as_mut().unwrap().page = Some(PageSpec {
        bounds: PageBounds::Top { take: 1 },
        order: fields
            .iter()
            .map(|&field| PageOrder {
                field,
                descending: false,
            })
            .collect(),
        domain,
    });
    assert!(valid_plan(Some(&catalog), &p));
    (catalog, p)
}

fn accepts(catalog: &CatalogSnapshot, p: &QueryPlan) -> bool {
    if !valid_plan(Some(catalog), p) {
        return false;
    }
    let spec = p.catalog.as_deref().unwrap();
    let ids = spec
        .relation
        .as_ref()
        .map(|r| &r.tables)
        .unwrap_or_else(|| &spec.scoped.as_ref().unwrap().tables);
    let tables: Vec<_> = ids
        .iter()
        .map(|id| {
            let table = catalog.by_id(*id).unwrap();
            Verified {
                table,
                oid: *id,
                attnums: (1..=table.columns.len() as i16).collect(),
            }
        })
        .collect();
    verify_keys(
        spec.page.as_ref().unwrap(),
        spec,
        &tables.iter().collect::<Vec<_>>(),
    )
    .is_ok()
}

#[test]
fn inner_key_can_substitute_for_one_component_but_left_cannot() {
    let (catalog, p) = sample(
        "SELECT o.Id FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId
         WHERE o.Id<=@n ORDER BY l.Quantity, o.Id, l.LineNo",
        PageDomain::Join,
        &[(1, 504), (0, 401), (1, 502)],
    );
    assert!(accepts(&catalog, &p));
    let other =
        CatalogSnapshot::parse(include_str!("../../../../posql-catalog/src/lab-v5.toml")).unwrap();
    assert!(!valid_plan(Some(&other), &p));
    let reject = |mutate: fn(&mut CatalogPlan)| {
        let mut changed = p.clone();
        mutate(changed.catalog.as_mut().unwrap());
        assert!(!accepts(&catalog, &changed));
    };
    reject(|s| s.relation.as_mut().unwrap().joins[0].kind = JoinKind::Left);
    reject(|s| s.relation.as_mut().unwrap().joins[0].kind = JoinKind::Right);
    reject(|s| s.relation.as_mut().unwrap().joins[0].kind = JoinKind::Full);
    reject(|s| s.page.as_mut().unwrap().order.truncate(2));
    reject(|s| s.page.as_mut().unwrap().order[1].field.0 = 1);
    reject(|s| s.dependencies.retain(|input| *input != (1, 504)));
    reject(|s| s.dependencies.push((1, 505)));
    reject(|s| s.outputs[0] = OutputOrigin::CountStar);
    reject(|s| s.page.as_mut().unwrap().bounds = PageBounds::Top { take: 0 });
    reject(|s| s.page.as_mut().unwrap().bounds = PageBounds::Top { take: 2 });
    reject(|s| {
        s.params.push(BindValue::Int(Some(105)));
        s.page.as_mut().unwrap().bounds = PageBounds::Top { take: 2 };
    });
    reject(|s| s.params[0] = BindValue::Int(None));
    reject(|s| s.params[0] = BindValue::Int(Some(1001)));
    let mut changed = p;
    let spec = changed.catalog.as_mut().unwrap();
    spec.params[0] = BindValue::Int(Some(0));
    assert!(accepts(&catalog, &changed));
    changed
        .catalog
        .as_mut()
        .unwrap()
        .page
        .as_mut()
        .unwrap()
        .bounds = PageBounds::OffsetFetch { skip: 1, take: 1 };
    assert!(!accepts(&catalog, &changed));
}

#[test]
fn repeated_table_needs_the_keys_of_both_occurrences() {
    let (catalog, mut p) = sample(
        "SELECT o.Id FROM dbo.Orders o LEFT JOIN dbo.Orders p ON p.Id=o.PreviousOrderId
         WHERE o.Id<=@n ORDER BY o.Id,p.Id",
        PageDomain::Join,
        &[(0, 401), (1, 401)],
    );
    assert!(accepts(&catalog, &p));
    p.catalog
        .as_mut()
        .unwrap()
        .page
        .as_mut()
        .unwrap()
        .order
        .remove(0);
    assert!(!accepts(&catalog, &p));
}

#[test]
fn group_and_distinct_must_cover_their_own_keys() {
    let tuple = [(0, 402), (0, 403)];
    let (catalog, mut group) = sample(
        "SELECT CustomerId, COUNT(*) AS N FROM dbo.Orders WHERE Id<=@n
         GROUP BY CustomerId,PreviousOrderId ORDER BY CustomerId,PreviousOrderId",
        PageDomain::Group {
            keys: tuple.to_vec(),
        },
        &tuple,
    );
    assert!(accepts(&catalog, &group));
    group
        .catalog
        .as_mut()
        .unwrap()
        .page
        .as_mut()
        .unwrap()
        .domain = PageDomain::Group {
        keys: vec![(0, 402), (0, 401)],
    };
    assert!(!accepts(&catalog, &group));
    let (catalog, mut distinct) = sample(
        "SELECT DISTINCT CustomerId,PreviousOrderId FROM dbo.Orders WHERE Id<=@n
         ORDER BY CustomerId,PreviousOrderId",
        PageDomain::Distinct { wrapper: false },
        &tuple,
    );
    assert!(accepts(&catalog, &distinct));
    distinct
        .catalog
        .as_mut()
        .unwrap()
        .page
        .as_mut()
        .unwrap()
        .order
        .truncate(1);
    assert!(!accepts(&catalog, &distinct));
}

#[test]
fn only_outer_slots_and_ordering_can_page_exists() {
    let (catalog, p) = sample(
        "SELECT o.Id FROM dbo.Orders o WHERE o.Id<=@n AND EXISTS (
         SELECT 1 FROM dbo.Shipments s WHERE s.OrderId=o.Id) ORDER BY o.Id",
        PageDomain::Exists,
        &[(0, 401)],
    );
    assert!(accepts(&catalog, &p));
    let mut changed = p.clone();
    changed
        .catalog
        .as_mut()
        .unwrap()
        .page
        .as_mut()
        .unwrap()
        .bounds = PageBounds::OffsetFetch { skip: 1, take: 2 };
    assert!(!accepts(&catalog, &changed));
    let mut changed = p;
    changed
        .catalog
        .as_mut()
        .unwrap()
        .page
        .as_mut()
        .unwrap()
        .order[0]
        .field = (1, 702);
    assert!(!accepts(&catalog, &changed));
}

#[test]
fn nested_exists_is_valid_unpaged_but_cannot_borrow_a_single_child_page() {
    let (catalog, direct) = sample(
        "SELECT c.Id FROM dbo.Customers c WHERE c.Id<=@n AND EXISTS (
         SELECT 1 FROM dbo.Orders o WHERE c.Id=o.CustomerId) ORDER BY c.Id",
        PageDomain::Exists,
        &[(0, 101)],
    );
    assert!(accepts(&catalog, &direct));
    let mut nested = posql_compiler::compile_catalog_typed(
        &catalog,
        "SELECT c.Id FROM dbo.Customers c WHERE c.Id<=@n AND EXISTS (
         SELECT 1 FROM dbo.Orders o WHERE c.Id=o.CustomerId AND EXISTS (
         SELECT 1 FROM dbo.OrderLines l WHERE l.OrderId=o.Id)) ORDER BY c.Id",
        &[("@n".into(), BindValue::Int(Some(1)))],
    )
    .unwrap();
    assert!(valid_plan(Some(&catalog), &nested));
    let spec = nested.catalog.as_mut().unwrap();
    assert!(spec.page.is_none());
    let graph = spec.scoped.as_ref().unwrap();
    assert_eq!(graph.scopes.len(), 3);
    assert!(matches!(
        graph.scopes[2].usage,
        ScopeUse::Child {
            parent: 1,
            op: SubqueryOp::Exists,
            ..
        }
    ));

    // The same root key and slot are valid. Only the deeper scope tree
    // prevents paging, even if a malformed compiler output requests it.
    let page = direct.catalog.unwrap().page.unwrap();
    assert!(page.valid_shape(&spec.params));
    assert!(graph.scopes[0].slots.contains(&1));
    assert!(spec.dependencies.contains(&page.order[0].field));
    spec.page = Some(page);
    assert!(!valid_plan(Some(&catalog), &nested));
}
