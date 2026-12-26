//! Proofs for physical columns whose PostgreSQL type admits values outside
//! the declared TDS domain. A predicate or COUNT may observe an invalid
//! value even if that column is never sent to the client.
//!
//! These templates are the full pg_get_expr output on PostgreSQL 17.12
//! with search_path=pg_catalog and DateStyle=ISO,YMD. Compare them as
//! data, never SQL. Substitution uses PostgreSQL's identifier quoting for
//! precisely the attnum in conkey. Equivalent but unfamiliar CHECKs fail
//! closed. The fixture owner installs them outside the gateway.

use posql_core::Kind;

pub(super) fn required(kind: Kind) -> Option<String> {
    let finite = |ty| format!("((@col > '-Infinity'::{ty}) AND (@col < 'Infinity'::{ty}))");
    Some(match kind {
        Kind::TinyInt => "((@col >= 0) AND (@col <= 255))".to_owned(),
        Kind::Decimal { .. } => finite("numeric"),
        Kind::Real => finite("real"),
        Kind::Float => finite("double precision"),
        Kind::Date => "((@col >= '0001-01-01'::date) AND (@col < '10000-01-01'::date))".to_owned(),
        Kind::DateTime2(_) => concat!(
            "((@col >= '0001-01-01 00:00:00'::timestamp without time zone)",
            " AND (@col < '10000-01-01 00:00:00'::timestamp without time zone))",
        )
        .to_owned(),
        Kind::VarBinary(n) => format!("(octet_length(@col) <= {n})"),
        Kind::NVarCharN(n) => format!(
            "((char_length((@col)::text) + regexp_count(((@col)::text COLLATE \"C\"), '[\u{10000}-\u{10ffff}]'::text)) <= {n})"
        ),
        Kind::Int | Kind::BigInt | Kind::Bit | Kind::SmallInt | Kind::Guid | Kind::NVarChar => {
            return None;
        }
    })
}
