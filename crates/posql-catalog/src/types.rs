//! The mapping grammar is deliberately smaller than either SQL dialect.
//! Never retain a spelling from TOML as a SQL type name.
use super::{INVALID, Result};
use posql_core::Kind;

fn args<'a>(name: &str, input: &'a str) -> Result<&'a str> {
    input
        .strip_prefix(name)
        .and_then(|rest| rest.strip_prefix('('))
        .and_then(|rest| rest.strip_suffix(')'))
        .ok_or(INVALID)
}

fn number<T: std::str::FromStr>(s: &str) -> Result<T> {
    let s = s.trim();
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return Err(INVALID);
    }
    s.parse().map_err(|_| INVALID)
}

fn decimal(name: &str, ty: &str) -> Result<Kind> {
    let (precision, scale) = args(name, ty)?.split_once(',').ok_or(INVALID)?;
    Ok(Kind::Decimal {
        precision: number(precision)?,
        scale: number(scale)?,
    })
}

pub(super) fn parse(
    pg: &str,
    tds: &str,
    collation: Option<&str>,
    text_ops: Option<&str>,
) -> Result<Kind> {
    let kind = if collation.is_some() || text_ops.is_some() {
        let n: u16 = number(args("nvarchar", tds)?)?;
        if collation != Some("pg_catalog.default")
            || !matches!(text_ops, Some("project" | "eq_cs_as_space"))
            || n != number::<u16>(args("varchar", pg)?)?
        {
            return Err(INVALID);
        }
        if n == 50 {
            Kind::NVarChar
        } else {
            Kind::NVarCharN(n)
        }
    } else {
        match (pg, tds) {
            ("int2", "tinyint") => Kind::TinyInt,
            ("int2", "smallint") => Kind::SmallInt,
            ("int8", "bigint") => Kind::BigInt,
            ("date", "date") => Kind::Date,
            ("uuid", "uniqueidentifier") => Kind::Guid,
            ("bytea", tds) => Kind::VarBinary(number(args("varbinary", tds)?)?),
            ("float4", "real") => Kind::Real,
            ("float8", "float" | "float(53)") => Kind::Float,
            (pg, tds) if pg.starts_with("numeric(") => {
                let kind = decimal("numeric", pg)?;
                if kind != decimal("decimal", tds).or_else(|_| decimal("numeric", tds))? {
                    return Err(INVALID);
                }
                kind
            }
            (pg, tds) if pg.starts_with("timestamp(") => {
                let scale: u8 = number(args("timestamp", pg)?)?;
                if scale != number::<u8>(args("datetime2", tds)?)? {
                    return Err(INVALID);
                }
                Kind::DateTime2(scale)
            }
            _ => return Err(INVALID),
        }
    };
    kind.valid().then_some(kind).ok_or(INVALID)
}

// Fixed-width canonical tags. Widening length or changing precision, scale
// or signedness must not reuse the same catalog digest.
pub(super) fn tag(kind: Kind) -> [u8; 3] {
    match kind {
        Kind::Int => [1, 0, 0],
        Kind::Bit => [2, 0, 0],
        Kind::NVarChar => [3, 0, 50],
        Kind::TinyInt => [4, 0, 0],
        Kind::SmallInt => [5, 0, 0],
        Kind::BigInt => [6, 0, 0],
        Kind::Decimal { precision, scale } => [7, precision, scale],
        Kind::Date => [8, 0, 0],
        Kind::DateTime2(scale) => [9, 0, scale],
        Kind::Guid => [10, 0, 0],
        Kind::VarBinary(n) => [11, (n >> 8) as u8, n as u8],
        Kind::NVarCharN(n) => [3, (n >> 8) as u8, n as u8],
        Kind::Real => [12, 0, 0],
        Kind::Float => [13, 0, 0],
    }
}
