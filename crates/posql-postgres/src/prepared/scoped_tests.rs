//! Hold emitted SQL and all other dimensions fixed while mutating a single
//! cache key component. Some mutations would normally change the SQL too.

use super::*;
use posql_core::{ScopeField, ScopeSource, ScopeUse, ScopeValue, SubqueryOp, Value};

fn compile(sql: &str) -> QueryPlan {
    let catalog = posql_catalog::CatalogSnapshot::parse(include_str!(
        "../../../posql-catalog/src/lab-v5.toml"
    ))
    .unwrap();
    posql_compiler::compile_catalog_typed(&catalog, sql, &[("@n".into(), BindValue::Int(Some(3)))])
        .unwrap()
}

fn graph(query: &mut QueryPlan) -> &mut ScopedPlan {
    query.catalog.as_mut().unwrap().scoped.as_mut().unwrap()
}

#[test]
fn nested_scope_cache_tracks_edges_occurrences_declarations_and_epoch() {
    let query = compile(
        "SELECT c.Id FROM dbo.Customers c WHERE EXISTS (
        SELECT 1 FROM dbo.Orders o WHERE c.Id=o.CustomerId AND EXISTS (
          SELECT 1 FROM dbo.OrderLines l WHERE l.OrderId=o.Id AND l.Quantity>=@n
        )) ORDER BY c.Id",
    );
    let ids = Relations::ordered([101, 102, 103].into_iter()).unwrap();
    let key = Key::new(ids, &query).unwrap();
    let types = [Type::INT4, Type::INT4, Type::INT4];
    let hit = |p: &QueryPlan| key.matches(ids, p, &types);
    assert!(hit(&query));
    for n in [Some(4), None] {
        let mut changed = query.clone();
        changed.catalog.as_mut().unwrap().params[2] = BindValue::Int(n);
        assert!(hit(&changed));
    }
    for changed in [
        [111, 102, 103],
        [101, 111, 103],
        [101, 102, 111],
        [103, 102, 101],
    ] {
        let oids = Relations::ordered(changed.into_iter()).unwrap();
        assert!(!key.matches(oids, &query, &types));
    }
    assert!(!key.matches(ids, &query, &[Type::INT4, Type::INT4, Type::INT8]));
    let miss = |mutate: fn(&mut QueryPlan)| {
        let mut changed = query.clone();
        mutate(&mut changed);
        assert!(!hit(&changed));
    };
    miss(|p| {
        if let Source::Catalog { digest, .. } = &mut p.source {
            digest[0] ^= 1
        }
    });
    miss(|p| {
        if let Source::Catalog { table_id, .. } = &mut p.source {
            *table_id += 1
        }
    });
    miss(|p| p.mapping_version = "other");
    miss(|p| p.sql.push(' '));
    miss(|p| p.columns[0].nullable = true);
    miss(|p| p.catalog.as_mut().unwrap().epoch += 1);
    miss(|p| {
        p.catalog.as_mut().unwrap().params[2] =
            BindValue::new(Kind::SmallInt, Value::SmallInt(3)).unwrap()
    });
    miss(|p| {
        p.catalog.as_mut().unwrap().dependencies.pop();
    });
    miss(|p| p.catalog.as_mut().unwrap().outputs[0] = OutputOrigin::Scoped { ordinal: 1 });
    miss(|p| p.catalog.as_mut().unwrap().scoped = None);
    miss(|p| graph(p).tables.swap(1, 2));
    miss(|p| graph(p).scopes[2].source = ScopeSource::Table(1));
    miss(|p| graph(p).scopes[2].inputs.reverse());
    miss(|p| graph(p).scopes[2].slots[1] = 1);
    miss(|p| graph(p).scopes[2].outputs[0].column.name.push('x'));
    miss(|p| graph(p).scopes[2].outputs[0].value = ScopeValue::One(1));
    miss(|p| {
        if let ScopeUse::Child { parent, .. } = &mut graph(p).scopes[2].usage {
            *parent = 0
        }
    });
    miss(|p| {
        if let ScopeUse::Child { op, .. } = &mut graph(p).scopes[2].usage {
            *op = SubqueryOp::NotExists
        }
    });
    miss(|p| {
        if let ScopeUse::Child { edge, .. } = &mut graph(p).scopes[2].usage {
            edge.from.0 = 1
        }
    });
    miss(|p| {
        if let ScopeUse::Child { edge, .. } = &mut graph(p).scopes[2].usage {
            edge.to.1 += 1
        }
    });
}

#[test]
fn cte_cache_tracks_reference_output_ordinal_and_group_key() {
    let query = compile(
        "WITH days AS (SELECT s.OrderId,MAX(s.DeliveredDay) AS D
         FROM dbo.Shipments s GROUP BY s.OrderId)
         SELECT d.OrderId,d.D FROM days d WHERE d.OrderId<=@n",
    );
    let ids = Relations::legacy(71, None);
    let key = Key::new(ids, &query).unwrap();
    assert!(key.matches(ids, &query, &[Type::INT4]));
    let miss = |mutate: fn(&mut ScopedPlan)| {
        let mut changed = query.clone();
        mutate(graph(&mut changed));
        assert!(!key.matches(ids, &changed, &[Type::INT4]));
    };
    miss(|g| g.scopes[1].source = ScopeSource::Cte(1));
    miss(|g| g.scopes[1].outputs[0].value = ScopeValue::Field(ScopeField::Cte(1)));
    miss(|g| g.scopes[0].group = Some(ScopeField::Base(703)));
    miss(|g| g.scopes[0].outputs[1].value = ScopeValue::CountStar);
}
