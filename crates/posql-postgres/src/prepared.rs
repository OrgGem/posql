//! Exactly one catalog statement and at most one generated table SELECT per
//! PostgreSQL session. No bind values, rows or permission decisions are cached.
use posql_core::{BindValue, CatalogJoin, CatalogPlan, QueryPlan, Source};
use tokio_postgres::{GenericClient, Statement, types::Type};

const MAX_SQL_BYTES: usize = 8 * 1024;

#[derive(Default)]
pub(super) struct Prepared {
    pub catalog: Option<(Source, Statement)>,
    select: Option<(Key, Statement)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Relations {
    pub first: u32,
    pub joined: Option<u32>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BindKind {
    Int,
    NVarChar(u16),
}

impl BindKind {
    fn of(value: &BindValue) -> Self {
        match value {
            BindValue::Int(_) => Self::Int,
            BindValue::Typed(_) => unreachable!("not allowed on legacy profiles"),
            BindValue::NVarChar { units, .. } => Self::NVarChar(*units),
        }
    }

    fn pg_type(self) -> Type {
        match self {
            Self::Int => Type::INT4,
            Self::NVarChar(_) => Type::TEXT,
        }
    }
}

struct TypedKey {
    epoch: u64,
    join: Option<CatalogJoin>,
    binds: Box<[BindKind]>,
}

impl TypedKey {
    fn new(spec: &CatalogPlan) -> Self {
        Self {
            epoch: spec.epoch,
            join: spec.join,
            binds: spec.params.iter().map(BindKind::of).collect(),
        }
    }

    fn matches(&self, spec: &CatalogPlan, bind_types: &[Type]) -> bool {
        self.epoch == spec.epoch
            && self.join == spec.join
            && self
                .binds
                .iter()
                .copied()
                .eq(spec.params.iter().map(BindKind::of))
            && self
                .binds
                .iter()
                .copied()
                .map(BindKind::pg_type)
                .eq(bind_types.iter().cloned())
    }
}

struct Key {
    source: Source,
    relations: Relations,
    mapping_version: &'static str,
    sql: Box<str>,
    typed: Option<TypedKey>,
}

impl Key {
    fn new(relations: Relations, plan: &QueryPlan) -> Option<Self> {
        (plan.sql.len() <= MAX_SQL_BYTES).then(|| Self {
            source: plan.source,
            relations,
            mapping_version: plan.mapping_version,
            sql: plan.sql.as_str().into(),
            typed: plan.catalog.as_deref().map(TypedKey::new),
        })
    }

    fn matches(&self, relations: Relations, plan: &QueryPlan, bind_types: &[Type]) -> bool {
        self.source == plan.source
            && self.relations == relations
            && self.mapping_version == plan.mapping_version
            && self.sql.as_ref() == plan.sql
            && match (&self.typed, plan.catalog.as_deref()) {
                (Some(key), Some(spec)) => key.matches(spec, bind_types),
                (None, None) => {
                    bind_types.len() == plan.params.len()
                        && bind_types.iter().all(|t| *t == Type::INT4)
                }
                _ => false,
            }
    }
}

impl Prepared {
    pub async fn select(
        &mut self,
        client: &impl GenericClient,
        relations: Option<Relations>,
        plan: &QueryPlan,
    ) -> Result<(Statement, bool), &'static str> {
        // Table-free SELECTs must not evict the previous mapped SELECT.
        if let (Some(ids), Some((key, statement))) = (relations, &self.select)
            && key.matches(ids, plan, statement.params())
        {
            return Ok((statement.clone(), true));
        }
        let bind_types = match plan.catalog.as_deref() {
            Some(spec) => spec
                .params
                .iter()
                .map(BindKind::of)
                .map(BindKind::pg_type)
                .collect(),
            None => vec![Type::INT4; plan.params.len()],
        };
        let statement = client
            .prepare_typed(&plan.sql, &bind_types)
            .await
            .map_err(|_| "PostgreSQL prepare failed")?;
        if let Some(ids) = relations {
            self.select = Key::new(ids, plan).map(|key| (key, statement.clone()));
        }
        Ok((statement, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> QueryPlan {
        QueryPlan {
            catalog: None,
            mapping_version: posql_core::MAPPING_VERSION,
            sql: "SELECT customer_id FROM ONLY public.customers WHERE customer_id = $1".into(),
            source: Source::Customers,
            params: vec![Some(10)],
            columns: Vec::new(),
        }
    }

    const IDS: Relations = Relations {
        first: 42,
        joined: None,
    };

    #[test]
    fn key_checks_both_oids_in_order_and_source() {
        let mut plan = plan();
        plan.source = Source::CustomersOrders;
        plan.mapping_version = posql_core::SALES_MAPPING_VERSION;
        let pair = Relations {
            first: 42,
            joined: Some(43),
        };
        let key = Key::new(pair, &plan).unwrap();
        assert!(key.matches(pair, &plan, &[Type::INT4]));
        for other in [
            IDS,
            Relations {
                first: 43,
                joined: Some(42),
            },
            Relations { first: 41, ..pair },
            Relations {
                joined: Some(44),
                ..pair
            },
        ] {
            assert!(!key.matches(other, &plan, &[Type::INT4]));
        }
        plan.source = Source::Customers;
        assert!(!key.matches(pair, &plan, &[Type::INT4]));
    }

    #[test]
    fn key_checks_relation_mapping_sql_and_bind_types_but_never_values() {
        let mut plan = plan();
        let key = Key::new(IDS, &plan).unwrap();
        plan.params = vec![None];
        assert!(key.matches(IDS, &plan, &[Type::INT4]));
        plan.params = vec![Some(11)];
        assert!(key.matches(IDS, &plan, &[Type::INT4]));
        assert!(!key.matches(Relations { first: 43, ..IDS }, &plan, &[Type::INT4]));
        assert!(!key.matches(IDS, &plan, &[Type::INT8]));
        assert!(!key.matches(IDS, &plan, &[]));
        plan.mapping_version = "different";
        assert!(!key.matches(IDS, &plan, &[Type::INT4]));
        plan.mapping_version = posql_core::MAPPING_VERSION;
        plan.sql.push_str(" ORDER BY customer_id");
        assert!(!key.matches(IDS, &plan, &[Type::INT4]));
    }

    #[test]
    fn catalog_select_reuse_requires_same_snapshot_table_and_oid() {
        let mut plan = plan();
        plan.mapping_version = posql_core::CATALOG_MAPPING_VERSION;
        let source = |id, byte| Source::Catalog {
            table_id: id,
            digest: [byte; 32],
        };
        plan.source = source(10, 1);
        let key = Key::new(IDS, &plan).unwrap();
        plan.params[0] = Some(42);
        assert!(key.matches(IDS, &plan, &[Type::INT4]));
        assert!(!key.matches(Relations { first: 99, ..IDS }, &plan, &[Type::INT4]));
        for changed in [source(10, 2), source(20, 1)] {
            plan.source = changed;
            assert!(!key.matches(IDS, &plan, &[Type::INT4]));
        }
    }

    #[test]
    fn typed_cache_tracks_epoch_join_and_declarations_not_values() {
        let mut plan = plan();
        plan.source = Source::Catalog {
            table_id: 10,
            digest: [1; 32],
        };
        plan.mapping_version = posql_core::CATALOG_MAPPING_VERSION;
        plan.params.clear();
        let join = CatalogJoin {
            table_id: 20,
            from_column: 103,
            to_column: 201,
            left: true,
        };
        let text = |units| BindValue::NVarChar { units, value: None };
        plan.catalog = Some(Box::new(CatalogPlan {
            dependencies: Vec::new(),
            epoch: 1,
            join: Some(join),
            params: vec![BindValue::Int(None), text(50)],
            outputs: Vec::new(),
        }));
        let ids = Relations {
            first: 11,
            joined: Some(42),
        };
        let key = Key::new(ids, &plan).unwrap();
        let types = [Type::INT4, Type::TEXT];
        let hit = |p: &QueryPlan| key.matches(ids, p, &types);
        assert!(hit(&plan));
        assert!(!key.matches(ids, &plan, &[Type::TEXT, Type::INT4]));
        let mut changed = plan.clone();
        changed.catalog.as_mut().unwrap().params = vec![
            BindValue::Int(Some(3)),
            BindValue::NVarChar {
                units: 50,
                value: Some("X".into()),
            },
        ];
        assert!(hit(&changed));
        for other in [text(51), BindValue::Int(None)] {
            changed.catalog.as_mut().unwrap().params[1] = other;
            assert!(!hit(&changed));
        }
        for other in [
            None,
            Some(CatalogJoin {
                left: false,
                ..join
            }),
            Some(CatalogJoin {
                table_id: 30,
                ..join
            }),
        ] {
            let mut changed = plan.clone();
            changed.catalog.as_mut().unwrap().join = other;
            assert!(!hit(&changed));
        }
        plan.catalog.as_mut().unwrap().epoch += 1;
        assert!(!hit(&plan));
    }

    #[test]
    fn key_has_a_byte_limit_even_for_multibyte_sql() {
        let mut plan = plan();
        plan.sql = "🌏".repeat(MAX_SQL_BYTES / 4);
        assert!(Key::new(IDS, &plan).is_some());
        plan.sql.push(' ');
        assert!(Key::new(IDS, &plan).is_none());
    }
}
