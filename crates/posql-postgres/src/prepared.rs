//! Per connection: one catalog check, one mapped SELECT and, for static
//! profiles only, one table-free SELECT. No binds, rows or permission decisions.
use super::{catalog::Checked, codec::bind_type};
use posql_core::{
    BindValue, BlockPlan, CatalogJoin, CatalogPlan, Column, Kind, OutputOrigin, PageSpec,
    QueryPlan, ReadProof, RelationPlan, ScopedPlan, Source,
};
use tokio_postgres::{GenericClient, Statement, types::Type};

const MAX_SQL_BYTES: usize = 8 * 1024;

#[derive(Default)]
pub(super) struct Prepared {
    pub catalog: Option<(Source, Statement)>,
    select: Option<Cached>,
    table_free: Option<(TableFreeKey, Statement)>,
}

struct Cached {
    key: Key,
    physical: Box<[(u32, i16)]>,
    statement: Statement,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Relations([u32; RelationPlan::MAX_SOURCES]);

impl Relations {
    // PostgreSQL reserves OID zero. Include every logical occurrence in order
    // (even repeated OIDs) without a heap allocation for the hot cache lookup.
    pub const fn legacy(first: u32, joined: Option<u32>) -> Self {
        let mut ids = [0; RelationPlan::MAX_SOURCES];
        ids[0] = first;
        if let Some(joined) = joined {
            ids[1] = joined;
        }
        Self(ids)
    }

    pub fn ordered(oids: impl ExactSizeIterator<Item = u32>) -> Option<Self> {
        if !(1..=RelationPlan::MAX_SOURCES).contains(&oids.len()) {
            return None;
        }
        let mut ids = [0; RelationPlan::MAX_SOURCES];
        for (slot, oid) in ids.iter_mut().zip(oids) {
            if oid == 0 {
                return None;
            }
            *slot = oid;
        }
        Some(Self(ids))
    }

    pub fn first(self) -> u32 {
        self.0[0]
    }
}

/// An RPC nvarchar remains text unless the validated proof binds that
/// particular slot as an integer list. The TDS declaration stays in TypedKey.
pub(super) fn catalog_types(spec: &CatalogPlan) -> impl Iterator<Item = Type> {
    let list = spec.relation.as_ref().is_some_and(|r| r.collection_read);
    spec.params.iter().enumerate().map(move |(i, param)| {
        if list
            && spec.read.as_ref().is_some_and(|proof| {
                proof.nodes.iter().any(
                |node| matches!(node.op, posql_core::ReadOp::IntList { slot, .. } if slot == i+1),
            )
            })
        {
            Type::INT4_ARRAY
        } else {
            bind_type(param.kind())
        }
    })
}

struct TypedKey {
    epoch: u64,
    join: Option<CatalogJoin>,
    relation: Option<RelationPlan>,
    scoped: Option<ScopedPlan>,
    page: Option<PageSpec>,
    read: Option<ReadProof>,
    blocks: Option<BlockPlan>,
    columns: Box<[Column]>,
    binds: Box<[Kind]>,
    outputs: Box<[OutputOrigin]>,
    dependencies: Box<[(u8, u32)]>,
}

impl TypedKey {
    fn new(spec: &CatalogPlan, columns: &[Column]) -> Self {
        Self {
            epoch: spec.epoch,
            join: spec.join,
            relation: spec.relation.clone(),
            scoped: spec.scoped.clone(),
            page: spec.page.clone(),
            read: spec.read.clone(),
            blocks: spec.blocks.clone(),
            columns: columns.into(),
            binds: spec.params.iter().map(BindValue::kind).collect(),
            outputs: spec.outputs.clone().into(),
            dependencies: spec.dependencies.clone().into(),
        }
    }

    fn matches(&self, spec: &CatalogPlan, bind_types: &[Type]) -> bool {
        self.epoch == spec.epoch
            && self.join == spec.join
            && self.relation == spec.relation
            && self.scoped == spec.scoped
            && self.page == spec.page
            && self.read == spec.read
            && self.blocks == spec.blocks
            && self.outputs.as_ref() == spec.outputs
            && self.dependencies.as_ref() == spec.dependencies
            && self
                .binds
                .iter()
                .copied()
                .eq(spec.params.iter().map(BindValue::kind))
            && catalog_types(spec).eq(bind_types.iter().cloned())
    }
}

fn static_binds_match(plan: &QueryPlan, bind_types: &[Type]) -> bool {
    bind_types.len() == plan.params.len() && bind_types.iter().all(|t| *t == Type::INT4)
}

// ADR 0017. The source and mapping are fixed for this slot. Never allocate
// a typed catalog key, or retain the current request's bind values.
struct TableFreeKey(Box<str>);

impl TableFreeKey {
    fn eligible(plan: &QueryPlan) -> bool {
        plan.source == Source::NoTable
            && plan.mapping_version == posql_core::MAPPING_VERSION
            && plan.catalog.is_none()
            && plan.sql.len() <= MAX_SQL_BYTES
    }

    fn new(plan: &QueryPlan) -> Option<Self> {
        Self::eligible(plan).then(|| Self(plan.sql.as_str().into()))
    }

    fn matches(&self, plan: &QueryPlan, bind_types: &[Type]) -> bool {
        Self::eligible(plan) && self.0.as_ref() == plan.sql && static_binds_match(plan, bind_types)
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
            typed: plan
                .catalog
                .as_deref()
                .map(|spec| TypedKey::new(spec, &plan.columns)),
        })
    }

    fn matches(&self, relations: Relations, plan: &QueryPlan, bind_types: &[Type]) -> bool {
        self.source == plan.source
            && self.relations == relations
            && self.mapping_version == plan.mapping_version
            && self.sql.as_ref() == plan.sql
            && match (&self.typed, plan.catalog.as_deref()) {
                (Some(key), Some(spec)) => {
                    key.columns.as_ref() == plan.columns && key.matches(spec, bind_types)
                }
                (None, None) => static_binds_match(plan, bind_types),
                _ => false,
            }
    }
}

impl Prepared {
    pub async fn select(
        &mut self,
        client: &impl GenericClient,
        relations: Option<&Checked>,
        plan: &QueryPlan,
    ) -> Result<(Statement, bool), &'static str> {
        // A lookup never consults the other slot, even on a miss.
        if let (None, Some((key, statement))) = (relations, &self.table_free)
            && key.matches(plan, statement.params())
        {
            return Ok((statement.clone(), true));
        }
        if let (Some(verified), Some(cached)) = (relations, &self.select)
            && cached.physical.as_ref() == verified.physical
            && cached
                .key
                .matches(verified.ids, plan, cached.statement.params())
        {
            return Ok((cached.statement.clone(), true));
        }
        let bind_types = match plan.catalog.as_deref() {
            Some(spec) => catalog_types(spec).collect(),
            None => vec![Type::INT4; plan.params.len()],
        };
        let statement = client
            .prepare_typed(&plan.sql, &bind_types)
            .await
            .map_err(|_| "PostgreSQL prepare failed")?;
        if statement.params() != bind_types {
            return Err(super::MISMATCH);
        }
        if let Some(verified) = relations {
            self.select = Key::new(verified.ids, plan).map(|key| Cached {
                key,
                physical: verified.physical.as_slice().into(),
                statement: statement.clone(),
            });
        } else {
            self.table_free = TableFreeKey::new(plan).map(|key| (key, statement.clone()));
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

    const IDS: Relations = Relations::legacy(42, None);

    #[test]
    fn table_free_key_checks_static_source_mapping_sql_and_int4_slots() {
        let compile = |sql| posql_compiler::compile(sql, &[("@n".into(), Some(1))]).unwrap();
        let mut p = compile("SELECT @n AS [Number]");
        let key = TableFreeKey::new(&p).unwrap();
        let hit = |p: &QueryPlan| key.matches(p, &[Type::INT4]);
        assert!(hit(&p));
        p.params[0] = None;
        assert!(hit(&p));
        assert!(!hit(&compile("SELECT @n AS [Alias]")));
        assert!(!key.matches(&p, &[Type::INT8]));
        assert!(!key.matches(&p, &[]));
        assert!(!key.matches(&p, &[Type::INT4, Type::INT4]));
        let ineligible = |mutate: fn(&mut QueryPlan)| {
            let mut changed = p.clone();
            mutate(&mut changed);
            assert!(!hit(&changed));
            assert!(TableFreeKey::new(&changed).is_none());
        };
        ineligible(|p| p.source = Source::Customers);
        ineligible(|p| p.mapping_version = posql_core::SALES_MAPPING_VERSION);
        ineligible(|p| {
            p.catalog = Some(Box::new(CatalogPlan {
                blocks: None,
                read: None,
                page: None,
                scoped: None,
                relation: None,
                dependencies: vec![],
                epoch: 1,
                join: None,
                params: vec![],
                outputs: vec![],
            }));
        });
    }

    #[test]
    fn table_free_key_limits_bytes_without_truncation() {
        let mut p = posql_compiler::compile("SELECT 1", &[]).unwrap();
        p.sql = "Đ".repeat(MAX_SQL_BYTES / 2);
        let key = TableFreeKey::new(&p).unwrap();
        assert!(key.matches(&p, &[]));
        p.sql.push(' ');
        assert!(TableFreeKey::new(&p).is_none());
        assert!(!key.matches(&p, &[]));
    }

    #[test]
    fn collection_cache_separates_array_roles_from_text_and_ignores_payloads() {
        let snapshot = posql_catalog::CatalogSnapshot::parse(include_str!(
            "../../posql-catalog/src/lab-v10.toml"
        ))
        .unwrap();
        let sql = "SELECT o.Id FROM dbo.Orders o WHERE o.Id IN
            (SELECT j.v FROM OPENJSON(@bag) WITH (v int '$') j) ORDER BY o.Id";
        let bind = |units, text: &str| {
            let param = BindValue::NVarChar {
                units,
                value: Some(text.into()),
            };
            posql_compiler::compile_catalog_typed(&snapshot, sql, &[("@bag".into(), param)])
                .unwrap()
        };
        let first = bind(4000, "[]");
        let key = Key::new(IDS, &first).unwrap();
        let hit = |p: &QueryPlan| key.matches(IDS, p, &[Type::INT4_ARRAY]);
        assert!(hit(&bind(4000, "[null,-1,1,1]")));
        assert!(!hit(&bind(50, "[]")));
        assert!(!key.matches(IDS, &first, &[Type::TEXT]));
        assert!(!key.matches(IDS, &first, &[Type::INT4]));
        let miss = |mutate: fn(&mut CatalogPlan)| {
            let mut changed = first.clone();
            mutate(changed.catalog.as_mut().unwrap());
            assert!(!hit(&changed));
        };
        miss(|s| s.epoch += 1);
        miss(|s| s.relation.as_mut().unwrap().collection_read = false);
        miss(|s| s.read = None);
        miss(|s| {
            let proof = s.read.as_mut().unwrap();
            let id = proof.filter.unwrap();
            proof.nodes[id].op = posql_core::ReadOp::IsNotNull(0);
        });
    }

    #[test]
    fn key_checks_both_oids_in_order_and_source() {
        let mut plan = plan();
        plan.source = Source::CustomersOrders;
        plan.mapping_version = posql_core::SALES_MAPPING_VERSION;
        let pair = Relations::legacy(42, Some(43));
        let key = Key::new(pair, &plan).unwrap();
        assert!(key.matches(pair, &plan, &[Type::INT4]));
        for other in [
            IDS,
            Relations::legacy(43, Some(42)),
            Relations::legacy(41, Some(43)),
            Relations::legacy(42, Some(44)),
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
        assert!(!key.matches(Relations::legacy(43, None), &plan, &[Type::INT4]));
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
        assert!(!key.matches(Relations::legacy(99, None), &plan, &[Type::INT4]));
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
            blocks: None,
            read: None,
            page: None,
            scoped: None,
            relation: None,
            dependencies: Vec::new(),
            epoch: 1,
            join: Some(join),
            params: vec![BindValue::Int(None), text(50)],
            outputs: Vec::new(),
        }));
        let ids = Relations::legacy(11, Some(42));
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

    // Hold SQL constant and change one dimension at a time. Most of these
    // changes would also affect emitted SQL in a real compiler. Testing the
    // key directly prevents that difference from masking a missed field.
    #[test]
    fn format_four_cache_checks_every_dimension_except_values() {
        use posql_core::{JoinKind, SetOp};
        let catalog = posql_catalog::CatalogSnapshot::parse(include_str!(
            "../../posql-catalog/src/lab-v4.toml"
        ))
        .unwrap();
        let original = posql_compiler::compile_catalog_typed(
            &catalog,
            "SELECT o.Id, p.Id AS Prior FROM dbo.Orders o
             LEFT JOIN dbo.Orders p ON o.PreviousOrderId=p.Id
             WHERE o.Id <= @n ORDER BY o.Id",
            &[("@n".into(), BindValue::Int(Some(1)))],
        )
        .unwrap();
        let ids = Relations::ordered([41, 41].into_iter()).unwrap();
        let key = Key::new(ids, &original).unwrap();
        let hit = |p: &QueryPlan| key.matches(ids, p, &[Type::INT4]);
        assert!(hit(&original));
        let mut new_value = original.clone();
        for value in [Some(3), None] {
            new_value.catalog.as_mut().unwrap().params[0] = BindValue::Int(value);
            assert!(hit(&new_value));
        }
        for other in [[41, 42], [42, 41]] {
            let changed = Relations::ordered(other.into_iter()).unwrap();
            assert!(!key.matches(changed, &original, &[Type::INT4]));
        }
        assert!(!key.matches(Relations::legacy(41, None), &original, &[Type::INT4]));
        assert!(!key.matches(ids, &original, &[Type::INT8]));
        let miss = |mutate: fn(&mut QueryPlan)| {
            let mut changed = original.clone();
            mutate(&mut changed);
            assert!(!hit(&changed), "cache reused after metadata mutation");
        };
        miss(|p| {
            if let Source::Catalog { digest, .. } = &mut p.source {
                digest[0] ^= 1;
            }
        });
        miss(|p| p.sql.push(' '));
        miss(|p| p.columns[1].nullable = false);
        miss(|p| p.columns[1].name.push('X'));
        miss(|p| p.columns[1].kind = Kind::BigInt);
        miss(|p| p.catalog.as_mut().unwrap().epoch += 1);
        miss(|p| {
            p.catalog.as_mut().unwrap().params[0] =
                BindValue::new(Kind::SmallInt, posql_core::Value::SmallInt(1)).unwrap()
        });
        miss(|p| p.catalog.as_mut().unwrap().outputs.swap(0, 1));
        miss(|p| p.catalog.as_mut().unwrap().dependencies.clear());
        miss(|p| p.catalog.as_mut().unwrap().relation = None);
        let miss_shape = |mutate: fn(&mut RelationPlan)| {
            let mut changed = original.clone();
            mutate(changed.catalog.as_mut().unwrap().relation.as_mut().unwrap());
            assert!(!hit(&changed), "cache reused after shape mutation");
        };
        miss_shape(|r| r.tables[1] = 60);
        miss_shape(|r| r.joins[0].from.0 = 1);
        miss_shape(|r| r.joins[0].from.1 = 402);
        miss_shape(|r| r.joins[0].to.1 = 403);
        miss_shape(|r| r.joins[0].kind = JoinKind::Right);
        miss_shape(|r| r.grouped = true);
        miss_shape(|r| r.distinct = true);
        miss_shape(|r| r.set = Some(SetOp::Except));
        let mut set = original.clone();
        let rel = set.catalog.as_mut().unwrap().relation.as_mut().unwrap();
        rel.joins.clear();
        rel.set = Some(SetOp::Union);
        let key = Key::new(ids, &set).unwrap();
        assert!(key.matches(ids, &set, &[Type::INT4]));
        for op in [SetOp::UnionAll, SetOp::Intersect, SetOp::Except] {
            set.catalog.as_mut().unwrap().relation.as_mut().unwrap().set = Some(op);
            assert!(!key.matches(ids, &set, &[Type::INT4]));
        }
    }

    #[test]
    fn page_key_separates_structural_variants_even_when_sql_is_identical() {
        use posql_core::{PageBounds, PageDomain, PageOrder};
        let catalog = posql_catalog::CatalogSnapshot::parse(include_str!(
            "../../posql-catalog/src/lab-v6.toml"
        ))
        .unwrap();
        let mut plan = posql_compiler::compile_catalog_typed(
            &catalog,
            "SELECT DISTINCT PreviousOrderId FROM dbo.Orders ORDER BY PreviousOrderId",
            &[],
        )
        .unwrap();
        let spec = plan.catalog.as_mut().unwrap();
        spec.params = vec![BindValue::Int(Some(1)), BindValue::Int(Some(2))];
        spec.page = Some(PageSpec {
            domain: PageDomain::Distinct { wrapper: false },
            order: vec![PageOrder {
                field: (0, 403),
                descending: false,
            }],
            bounds: PageBounds::OffsetFetch { skip: 1, take: 2 },
        });
        let key = Key::new(IDS, &plan).unwrap();
        let hit = |p: &QueryPlan| key.matches(IDS, p, &[Type::INT4, Type::INT4]);
        plan.catalog.as_mut().unwrap().params.reverse();
        assert!(hit(&plan));
        let miss = |mutate: fn(&mut PageSpec)| {
            let mut changed = plan.clone();
            mutate(changed.catalog.as_mut().unwrap().page.as_mut().unwrap());
            assert!(!hit(&changed));
        };
        miss(|p| p.domain = PageDomain::Distinct { wrapper: true });
        miss(|p| p.bounds = PageBounds::Top { take: 2 });
        miss(|p| p.bounds = PageBounds::OffsetFetch { skip: 2, take: 2 });
        miss(|p| p.order[0].descending = true);
        miss(|p| p.order[0].field.0 = 1);
        miss(|p| p.order[0].field.1 = 402);
        plan.catalog.as_mut().unwrap().page = None;
        assert!(!hit(&plan));
    }

    #[test]
    fn computed_key_includes_inputs_slots_and_result_shape() {
        let catalog = posql_catalog::CatalogSnapshot::parse(include_str!(
            "../../posql-catalog/src/lab-v4.toml"
        ))
        .unwrap();
        let plan = posql_compiler::compile_catalog_typed(
            &catalog,
            "SELECT COALESCE(SUM(Quantity),0) AS Total FROM dbo.OrderLines",
            &[],
        )
        .unwrap();
        let key = Key::new(IDS, &plan).unwrap();
        let hit = |p: &QueryPlan| key.matches(IDS, p, &[Type::INT4]);
        assert!(hit(&plan));
        for field in 0..5 {
            let mut changed = plan.clone();
            let OutputOrigin::Computed {
                op,
                kind,
                nullable,
                columns,
                slots,
            } = &mut changed.catalog.as_mut().unwrap().outputs[0]
            else {
                unreachable!()
            };
            match field {
                0 => *op = posql_core::ComputeOp::Sum,
                1 => *kind = Kind::BigInt,
                2 => *nullable = true,
                3 => columns[0].1 += 1,
                _ => slots.clear(),
            }
            assert!(!hit(&changed));
        }
    }

    #[test]
    fn six_oids_preserve_order_and_multiplicity() {
        let plan = plan();
        let oids = [10, 20, 30, 40, 10, 50];
        let key = Key::new(Relations::ordered(oids.into_iter()).unwrap(), &plan).unwrap();
        for i in 0..oids.len() {
            let mut changed = oids;
            changed[i] += 1;
            let ids = Relations::ordered(changed.into_iter()).unwrap();
            assert!(!key.matches(ids, &plan, &[Type::INT4]));
        }
        assert!(Relations::ordered([0].into_iter()).is_none());
        assert!(Relations::ordered([42; 7].into_iter()).is_none());
        assert!(Relations::ordered([].into_iter()).is_none());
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

#[cfg(test)]
mod scoped_tests;

#[cfg(test)]
mod read_cache_tests {
    use super::*;
    use posql_core::{ReadCmp, ReadOp};

    #[test]
    fn case_cache_hit_survives_null_rebind_but_not_a_literal_for_a_named_slot() {
        let catalog = posql_catalog::CatalogSnapshot::parse(include_str!(
            "../../posql-catalog/src/lab-v7.toml"
        ))
        .unwrap();
        let sql =
            "SELECT CASE WHEN Id=1 THEN @v WHEN Id=2 THEN 2 ELSE 0 END AS Band FROM dbo.Orders";
        let bind = |value| {
            posql_compiler::compile_catalog(&catalog, sql, &[("@v".into(), value)]).unwrap()
        };
        let ids = Relations::legacy(42, None);
        let first = bind(Some(7));
        let key = Key::new(ids, &first).unwrap();
        let types = vec![Type::INT4; 5];
        assert!(key.matches(ids, &bind(None), &types));
        assert!(key.matches(ids, &bind(Some(0)), &types));
        let literal =
            posql_compiler::compile_catalog(&catalog, &sql.replace("@v", "7"), &[]).unwrap();
        assert_eq!(first.sql, literal.sql);
        assert!(!key.matches(ids, &literal, &types));
    }

    #[test]
    fn proof_including_hidden_roles_is_part_of_the_key_but_data_is_not() {
        let catalog = posql_catalog::CatalogSnapshot::parse(include_str!(
            "../../posql-catalog/src/lab-v7.toml"
        ))
        .unwrap();
        let plan = posql_compiler::compile_catalog_typed(
            &catalog,
            "SELECT Id FROM dbo.Customers WHERE 0=1 ORDER BY RegionId",
            &[],
        )
        .unwrap();
        let ids = Relations::legacy(42, None);
        let key = Key::new(ids, &plan).unwrap();
        let hit = |plan: &QueryPlan| key.matches(ids, plan, &[Type::INT4, Type::INT4]);
        assert!(hit(&plan));
        let mut changed = plan.clone();
        changed.catalog.as_mut().unwrap().params.swap(0, 1);
        assert!(hit(&changed));
        let miss = |mutate: fn(&mut ReadProof)| {
            let mut changed = plan.clone();
            mutate(changed.catalog.as_mut().unwrap().read.as_mut().unwrap());
            assert!(!hit(&changed));
        };
        miss(|proof| proof.order[0].descending = true);
        miss(|proof| proof.nodes[1].op = ReadOp::Slot(2));
        miss(|proof| proof.nodes[3].op = ReadOp::Compare(ReadCmp::Ne, 1, 2));
        miss(|proof| proof.nodes[2].nullable = true);
        miss(|proof| proof.filter = None);
        miss(|proof| proof.groups.push((0, 103)));
        changed.catalog.as_mut().unwrap().read = None;
        assert!(!hit(&changed));
    }
}

#[cfg(test)]
mod block_tests {
    use super::*;
    use posql_catalog::CatalogSnapshot;
    use posql_core::BlockValue;

    #[test]
    fn cache_includes_hidden_block_order_and_export_but_no_values() {
        let snapshot =
            CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v8.toml")).unwrap();
        let sql = "SELECT p.Id,o.Id FROM
            (SELECT TOP(@n) Id,RegionId FROM dbo.Customers ORDER BY Id) p
            LEFT JOIN dbo.Orders o ON p.Id=o.CustomerId ORDER BY p.Id,o.Id";
        let plan =
            posql_compiler::compile_catalog(&snapshot, sql, &[("@n".into(), Some(1))]).unwrap();
        let ids = Relations::ordered([100, 200].into_iter()).unwrap();
        let key = Key::new(ids, &plan).unwrap();
        let hit = |p: &QueryPlan| key.matches(ids, p, &[Type::INT4]);
        let mut changed = plan.clone();
        changed.catalog.as_mut().unwrap().params[0] = BindValue::Int(Some(0));
        assert!(hit(&changed));
        let miss = |mutate: fn(&mut BlockPlan)| {
            let mut changed = plan.clone();
            mutate(changed.catalog.as_mut().unwrap().blocks.as_mut().unwrap());
            assert!(!hit(&changed));
        };
        miss(|g| g.blocks[1].order[0].descending = true);
        miss(|g| g.blocks[1].outputs[1].value = BlockValue::CountStar);
        miss(|g| g.blocks[0].outputs.swap(0, 1));
        miss(|g| g.blocks[1].bounds = None);
        miss(|g| g.tables.swap(0, 1));
    }
}
