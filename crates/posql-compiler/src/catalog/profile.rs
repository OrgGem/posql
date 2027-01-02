//! BENCH diagnostic runs use one connection, with one request in flight.
//! Never read a clock on the normal execution path. Count normalized expression
//! nodes from the second (emission) pass, including implicit casts.
use super::{Budget, QueryPlan, Result};
use std::{fmt, sync::LazyLock, time::Instant};

/// Append only version-five scoped statistics. Existing flat diagnostics
/// are consumed by older lab scripts and keep their original field list.
struct ScopeStats<'a>(&'a posql_core::CatalogPlan);

impl fmt::Display for ScopeStats<'_> {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Some(graph) = &self.0.scoped else {
            return Ok(());
        };
        write!(out, " scopes={} slot_types=", graph.scopes.len())?;
        if self.0.params.is_empty() {
            return out.write_str("-");
        }
        // No client names, values, or NULL flags enter the diagnostic.
        for (i, param) in self.0.params.iter().enumerate() {
            debug_assert_eq!(param.kind(), posql_core::Kind::Int);
            out.write_str(if i == 0 { "int4" } else { ",int4" })?;
        }
        Ok(())
    }
}

static ENABLED: LazyLock<bool> =
    LazyLock::new(|| std::env::var("POSQL_PROFILE").as_deref() == Ok("1"));

pub(super) fn start(format: u32) -> Option<Instant> {
    (matches!(format, 3..=10) && *ENABLED).then(Instant::now)
}

pub(super) struct Profile(Option<(Instant, Instant)>);
impl Profile {
    pub fn parsed(start: Option<Instant>) -> Self {
        Self(start.map(|start| (start, Instant::now())))
    }

    pub fn emit(self, generate: impl FnOnce() -> Result<(QueryPlan, Budget)>) -> Result<QueryPlan> {
        let times = self
            .0
            .map(|(start, parsed)| (start, parsed, Instant::now()));
        let (plan, budget) = generate()?;
        if let Some((start, parsed, resolved)) = times
            && let Some(spec) = &plan.catalog
        {
            let end = Instant::now();
            let sources = if let Some(plan) = &spec.blocks {
                plan.tables.len()
            } else if let Some(plan) = &spec.scoped {
                plan.tables.len()
            } else if let Some(relation) = &spec.relation {
                relation.tables.len()
            } else {
                1 + usize::from(spec.join.is_some())
            };
            posql_core::emit_event(format_args!(
                "profile=compiler parse_us={} resolve_us={} emit_us={} nodes={} sources={} slots={}{}",
                parsed.duration_since(start).as_micros(),
                resolved.duration_since(parsed).as_micros(),
                end.duration_since(resolved).as_micros(),
                budget.nodes(),
                sources,
                spec.params.len(),
                ScopeStats(spec),
            ));
        }
        Ok(plan)
    }
}

#[cfg(test)]
mod tests {
    use super::super::{CatalogSnapshot, compile, request_tokens};
    use posql_core::BindValue;
    use std::{cell::RefCell, time::Instant};

    #[test]
    fn one_anonymous_split_per_successful_diagnostic_query_only() {
        thread_local! {static EVENTS:RefCell<Vec<String>>=const{RefCell::new(Vec::new())};}
        posql_core::install_event_sink(|args| EVENTS.with_borrow_mut(|v| v.push(args.to_string())))
            .unwrap();
        let catalog =
            CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v4.toml")).unwrap();
        let sql = "SELECT Id AS PrivateLabel FROM dbo.Orders WHERE Id > @n UNION ALL SELECT Id FROM dbo.Payments WHERE Id <= @n";
        let params = [("@n".to_owned(), BindValue::Int(Some(17320508)))];
        let tokens = request_tokens(sql, &params).unwrap();
        let normal = compile(&catalog, tokens.clone(), &params, None).unwrap();
        let measured = compile(&catalog, tokens.clone(), &params, Some(Instant::now())).unwrap();
        assert_eq!(normal.sql, measured.sql);
        assert!(compile(&catalog, tokens, &[], Some(Instant::now())).is_err());
        EVENTS.with_borrow(|v| {
            assert_eq!(v.len(), 1);
            let fields: Vec<_> = v[0].split_ascii_whitespace().collect();
            assert_eq!(fields.len(), 7);
            assert_eq!(fields[0], "profile=compiler");
            for (field, key) in fields[1..4]
                .iter()
                .zip(["parse_us=", "resolve_us=", "emit_us="])
            {
                assert!(field.strip_prefix(key).unwrap().parse::<u128>().is_ok());
            }
            assert_eq!(fields[4..], ["nodes=8", "sources=2", "slots=1"]);
        });

        use super::super::scoped_tests::{R30, T1};
        let v5 =
            CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v5.toml")).unwrap();
        // Legacy flat shape on v5, two nested edges, CTE, bind-free CTE.
        for (sql, values) in [
            (sql, &params[..]),
            (R30, &params),
            (T1, &params),
            (
                "WITH W AS (SELECT Id FROM dbo.Orders o) SELECT Id FROM W t",
                &[],
            ),
        ] {
            let tokens = request_tokens(sql, values).unwrap();
            compile(&v5, tokens, values, Some(Instant::now())).unwrap();
        }
        EVENTS.with_borrow(|v| {
            assert_eq!(v.len(), 5);
            assert!(v[1].ends_with("nodes=8 sources=2 slots=1"));
            assert!(v[2].ends_with("sources=3 slots=3 scopes=3 slot_types=int4,int4,int4"));
            assert!(v[3].ends_with("sources=1 slots=1 scopes=2 slot_types=int4"));
            assert!(v[4].ends_with("sources=1 slots=0 scopes=2 slot_types=-"));
            for event in v {
                assert!(!event.contains("17320508"));
                assert!(!event.contains("PrivateLabel"));
                assert!(!event.contains("SELECT"));
                assert!(!event.contains("@n"));
            }
        });
    }
}
