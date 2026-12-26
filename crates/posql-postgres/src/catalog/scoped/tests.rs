// Synthetic PG catalog observations keep the validation tests independent
// from the compiler. Real metadata and malformed plans are tested in pg95.py.
use super::*;
use crate::catalog::valid_plan;
use ScopeField::{Base, Cte};
use ScopeValue::{CountStar, Field, One, Scalar};
use posql_core::{CATALOG_MAPPING_VERSION, CatalogJoin, Column, ScopeEdge, ScopeOutput, Source};

fn output(name: &str, nullable: bool, value: ScopeValue) -> ScopeOutput {
    ScopeOutput {
        column: Column {
            name: name.into(),
            kind: Kind::Int,
            nullable,
        },
        value,
    }
}

fn plan(
    catalog: &CatalogSnapshot,
    graph: ScopedPlan,
    dependencies: Vec<(u8, u32)>,
    params: Vec<BindValue>,
) -> QueryPlan {
    let columns: Vec<_> = graph
        .root()
        .unwrap()
        .outputs
        .iter()
        .map(|o| o.column.clone())
        .collect();
    let outputs = (0..columns.len())
        .map(|n| OutputOrigin::Scoped { ordinal: n as u8 })
        .collect();
    QueryPlan {
        mapping_version: CATALOG_MAPPING_VERSION,
        sql: String::new(),
        source: Source::Catalog {
            table_id: graph.tables[0],
            digest: catalog.digest(),
        },
        catalog: Some(Box::new(CatalogPlan {
            scoped: Some(graph),
            relation: None,
            dependencies,
            epoch: catalog.epoch(),
            join: None,
            params,
            outputs,
        })),
        params: vec![],
        columns,
    }
}

fn check(catalog: &CatalogSnapshot, p: &QueryPlan) -> Result<Checked> {
    if !valid_plan(Some(catalog), p) {
        return Err(MISMATCH);
    }
    let graph = p
        .catalog
        .as_ref()
        .unwrap()
        .scoped
        .as_ref()
        .ok_or(MISMATCH)?;
    let rows = graph
        .tables
        .iter()
        .map(|&id| Verified {
            table: catalog.by_id(id).unwrap(),
            oid: id + 1000,
            attnums: vec![7, 8, 9],
        })
        .collect::<Vec<_>>();
    metadata(&rows.iter().collect::<Vec<_>>(), graph, p)
}

fn rejects(catalog: &CatalogSnapshot, p: &QueryPlan, mutate: fn(&mut ScopedPlan)) {
    let mut changed = p.clone();
    mutate(changed.catalog.as_mut().unwrap().scoped.as_mut().unwrap());
    assert!(check(catalog, &changed).is_err());
}

const LAB5: &str = include_str!("../../../../posql-catalog/src/lab-v5.toml");

#[test]
fn child_inputs_and_exists_constant_are_scope_local() {
    let catalog = CatalogSnapshot::parse(LAB5).unwrap();
    let root = SelectScope {
        usage: ScopeUse::Root,
        source: ScopeSource::Table(0),
        outputs: vec![output("Id", false, Field(Base(401)))],
        inputs: vec![Base(401)],
        slots: vec![1],
        group: None,
    };
    let child = SelectScope {
        usage: ScopeUse::Child {
            parent: 0,
            op: SubqueryOp::Exists,
            edge: ScopeEdge {
                from: (1, 702),
                to: (0, 401),
            },
        },
        source: ScopeSource::Table(1),
        outputs: vec![output("", false, One(2))],
        inputs: vec![Base(702), Base(703)],
        slots: vec![2, 1],
        group: None,
    };
    let mut p = plan(
        &catalog,
        ScopedPlan {
            tables: vec![40, 70],
            scopes: vec![root, child],
        },
        vec![(0, 401), (1, 702), (1, 703)],
        vec![BindValue::Int(None), BindValue::Int(Some(1))],
    );
    assert_eq!(
        check(&catalog, &p).unwrap().origins.unwrap(),
        [(Some(1040), Some(7))]
    );
    let reject = |f| rejects(&catalog, &p, f);
    reject(|g| {
        g.scopes[1].inputs.pop();
    });
    reject(|g| g.scopes[1].inputs.push(Base(702)));
    reject(|g| g.scopes[1].slots.push(0));
    reject(|g| g.scopes[0].slots.push(2));
    reject(|g| g.scopes[1].outputs[0].value = One(0));
    reject(|g| g.scopes[1].outputs[0].value = One(1));
    reject(|g| g.scopes[1].outputs[0].value = Field(Base(702)));
    reject(|g| g.scopes[1].source = ScopeSource::Table(0));
    reject(|g| {
        if let ScopeUse::Child { edge, .. } = &mut g.scopes[1].usage {
            edge.from.1 = 701
        }
    });
    let old = CatalogSnapshot::parse(&LAB5.replace("format = 5", "format = 4")).unwrap();
    assert!(!valid_plan(Some(&old), &p));
    let mut mixed = p.clone();
    mixed.catalog.as_mut().unwrap().join = Some(CatalogJoin {
        table_id: 70,
        from_column: 401,
        to_column: 702,
        left: false,
    });
    assert!(!valid_plan(Some(&catalog), &mixed));
    p.catalog.as_mut().unwrap().params[1] = BindValue::Int(Some(2));
    assert!(check(&catalog, &p).is_err());
}

#[test]
fn scalar_count_is_nullable_but_must_produce_nonnegative_rows() {
    let catalog = CatalogSnapshot::parse(LAB5).unwrap();
    let root = SelectScope {
        usage: ScopeUse::Root,
        source: ScopeSource::Table(0),
        outputs: vec![output("Count", true, Scalar(1))],
        inputs: vec![Base(401)],
        slots: vec![],
        group: None,
    };
    let child = SelectScope {
        usage: ScopeUse::Child {
            parent: 0,
            op: SubqueryOp::ScalarSelect,
            edge: ScopeEdge {
                from: (1, 702),
                to: (0, 401),
            },
        },
        source: ScopeSource::Table(1),
        outputs: vec![output("", true, CountStar)],
        inputs: vec![Base(702)],
        slots: vec![],
        group: None,
    };
    let mut p = plan(
        &catalog,
        ScopedPlan {
            tables: vec![40, 70],
            scopes: vec![root, child],
        },
        vec![(0, 401), (1, 702)],
        vec![],
    );
    let checked = check(&catalog, &p).unwrap();
    assert_eq!(checked.origins.unwrap(), [(None, None)]);
    assert_eq!(checked.scoped_counts, [0]);
    let reject = |f| rejects(&catalog, &p, f);
    reject(|g| g.scopes[0].outputs[0].value = Scalar(0));
    reject(|g| g.scopes[0].outputs[0].value = Scalar(255));
    reject(|g| g.scopes[1].outputs[0].column.nullable = false);
    reject(|g| {
        if let ScopeUse::Child { op, .. } = &mut g.scopes[1].usage {
            *op = SubqueryOp::ScalarWhere
        }
    });
    p.catalog.as_mut().unwrap().outputs[0] = OutputOrigin::CountStar;
    assert!(check(&catalog, &p).is_err());
}

#[test]
fn cte_lineage_preserves_attnum_and_rejects_bad_ordinals() {
    let catalog = CatalogSnapshot::parse(LAB5).unwrap();
    let cte = SelectScope {
        usage: ScopeUse::Cte,
        source: ScopeSource::Table(0),
        outputs: vec![
            output("Id", false, Field(Base(702))),
            output("N", true, CountStar),
        ],
        inputs: vec![Base(702)],
        slots: vec![],
        group: Some(Base(702)),
    };
    let root = SelectScope {
        usage: ScopeUse::Root,
        source: ScopeSource::Cte(0),
        outputs: vec![
            output("N", true, Field(Cte(1))),
            output("Id", false, Field(Cte(0))),
        ],
        inputs: vec![Cte(1), Cte(0)],
        slots: vec![],
        group: None,
    };
    let mut p = plan(
        &catalog,
        ScopedPlan {
            tables: vec![70],
            scopes: vec![cte, root],
        },
        vec![(0, 702)],
        vec![],
    );
    let checked = check(&catalog, &p).unwrap();
    assert_eq!(
        checked.origins.unwrap(),
        [(None, None), (Some(1070), Some(8))]
    );
    assert_eq!(checked.scoped_counts, [0]);
    let reject = |f| rejects(&catalog, &p, f);
    reject(|g| g.scopes[0].group = None);
    reject(|g| g.scopes[0].outputs[1].column.name = "id".into());
    reject(|g| g.scopes[1].source = ScopeSource::Cte(1));
    reject(|g| g.scopes[1].inputs.push(Cte(2)));
    reject(|g| g.scopes[1].outputs[0].value = Field(Cte(0)));
    reject(|g| g.scopes[1].outputs[0].value = Field(Base(702)));
    p.columns[0].nullable = false;
    assert!(check(&catalog, &p).is_err());
}
