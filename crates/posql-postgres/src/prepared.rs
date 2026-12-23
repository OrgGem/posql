//! Exactly one catalog statement and at most one generated table SELECT per
//! PostgreSQL session. No bind values, rows or permission decisions are cached.
use posql_core::QueryPlan;
use tokio_postgres::{GenericClient, Statement, types::Type};

const MAX_SQL_BYTES: usize = 8 * 1024;

#[derive(Default)]
pub(super) struct Prepared {
    pub catalog: Option<Statement>,
    select: Option<(Key, Statement)>,
}

struct Key {
    oid: u32,
    mapping_version: &'static str,
    sql: Box<str>,
}

impl Key {
    fn new(oid: u32, plan: &QueryPlan) -> Option<Self> {
        (plan.sql.len() <= MAX_SQL_BYTES).then(|| Self {
            oid,
            mapping_version: plan.mapping_version,
            sql: plan.sql.as_str().into(),
        })
    }

    fn matches(&self, oid: u32, plan: &QueryPlan, bind_types: &[Type]) -> bool {
        self.oid == oid
            && self.mapping_version == plan.mapping_version
            && self.sql.as_ref() == plan.sql
            && bind_types.len() == plan.params.len()
            && bind_types.iter().all(|t| *t == Type::INT4)
    }
}

impl Prepared {
    pub async fn select(
        &mut self,
        client: &impl GenericClient,
        oid: Option<u32>,
        plan: &QueryPlan,
    ) -> Result<(Statement, bool), &'static str> {
        // Table-free SELECTs must not evict the previous mapped SELECT.
        if let (Some(oid), Some((key, statement))) = (oid, &self.select)
            && key.matches(oid, plan, statement.params())
        {
            return Ok((statement.clone(), true));
        }
        let statement = client
            .prepare_typed(&plan.sql, &vec![Type::INT4; plan.params.len()])
            .await
            .map_err(|_| "PostgreSQL prepare failed")?;
        if let Some(oid) = oid {
            self.select = Key::new(oid, plan).map(|key| (key, statement.clone()));
        }
        Ok((statement, false))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan() -> QueryPlan {
        QueryPlan {
            mapping_version: posql_core::MAPPING_VERSION,
            sql: "SELECT customer_id FROM ONLY public.customers WHERE customer_id = $1".into(),
            reads_customers: true,
            params: vec![Some(10)],
            columns: Vec::new(),
        }
    }

    #[test]
    fn key_checks_relation_mapping_sql_and_bind_types_but_never_values() {
        let mut plan = plan();
        let key = Key::new(42, &plan).unwrap();
        plan.params = vec![None];
        assert!(key.matches(42, &plan, &[Type::INT4]));
        plan.params = vec![Some(11)];
        assert!(key.matches(42, &plan, &[Type::INT4]));
        assert!(!key.matches(43, &plan, &[Type::INT4]));
        assert!(!key.matches(42, &plan, &[Type::INT8]));
        assert!(!key.matches(42, &plan, &[]));
        plan.mapping_version = "different";
        assert!(!key.matches(42, &plan, &[Type::INT4]));
        plan.mapping_version = posql_core::MAPPING_VERSION;
        plan.sql.push_str(" ORDER BY customer_id");
        assert!(!key.matches(42, &plan, &[Type::INT4]));
    }

    #[test]
    fn key_has_a_byte_limit_even_for_multibyte_sql() {
        let mut plan = plan();
        plan.sql = "🌏".repeat(MAX_SQL_BYTES / 4);
        assert!(Key::new(42, &plan).is_some());
        plan.sql.push(' ');
        assert!(Key::new(42, &plan).is_none());
    }
}
