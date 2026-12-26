//! Bounded declaration grammar. The only internal comma is between
//! decimal precision and scale. Type spelling never reaches SQL generation.
use super::{MAX_PARAMETERS, Result};
use posql_core::Kind;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Profile {
    Legacy,
    Catalog1,
    Catalog2,
    Catalog3,
}

impl Profile {
    fn typed(self) -> bool {
        matches!(self, Self::Catalog2 | Self::Catalog3)
    }
}

const INVALID: &str = "Invalid RPC declaration";

fn number<T: std::str::FromStr>(s: &str) -> Result<T> {
    let digits = s.trim_ascii();
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(INVALID);
    }
    digits.parse().map_err(|_| INVALID)
}

fn parse_type(token: &str, profile: Profile) -> Result<Kind> {
    if token.eq_ignore_ascii_case("int") {
        return Ok(Kind::Int);
    }
    // Preserve the legacy rule that nvarchar(n) is a single token.
    if !profile.typed()
        || (profile == Profile::Catalog2 && token.bytes().any(|b| b.is_ascii_whitespace()))
    {
        return Err(INVALID);
    }
    let ty = token.to_ascii_lowercase();
    let (base, args) = match ty.split_once('(') {
        Some((base, args)) => (
            base.trim_ascii_end(),
            Some(args.strip_suffix(')').ok_or(INVALID)?),
        ),
        None => (ty.as_str(), None),
    };
    let kind = match (base, args) {
        ("nvarchar", Some(n)) => Kind::NVarCharN(number(n)?),
        _ if profile != Profile::Catalog3 => return Err(INVALID),
        ("bit", None) => Kind::Bit,
        ("tinyint", None) => Kind::TinyInt,
        ("smallint", None) => Kind::SmallInt,
        ("bigint", None) => Kind::BigInt,
        ("decimal" | "numeric", Some(args)) => {
            let (p, s) = args.split_once(',').ok_or(INVALID)?;
            Kind::Decimal {
                precision: number(p)?,
                scale: number(s)?,
            }
        }
        ("date", None) => Kind::Date,
        ("datetime2", Some(n)) => Kind::DateTime2(number(n)?),
        ("uniqueidentifier", None) => Kind::Guid,
        ("varbinary", Some(n)) => Kind::VarBinary(number(n)?),
        ("real", None) => Kind::Real,
        ("float", None) => Kind::Float,
        ("float", Some(n)) if number::<u8>(n)? == 53 => Kind::Float,
        _ => return Err(INVALID),
    };
    kind.valid().then_some(kind).ok_or(INVALID)
}

pub(super) fn declarations(mut text: &str, profile: Profile) -> Result<Vec<(&str, Kind)>> {
    let mut names: Vec<(&str, Kind)> = Vec::new();
    let limit = if profile.typed() { 32 } else { MAX_PARAMETERS };
    if profile == Profile::Catalog3 && text.len() > 8192 {
        return Err(INVALID);
    }
    loop {
        if names.len() == limit {
            return Err("Too many RPC parameters");
        }
        let mut in_args = false;
        let mut end = text.len();
        for (i, byte) in text.bytes().enumerate() {
            match byte {
                b'(' if !in_args => in_args = true,
                b')' if in_args => in_args = false,
                b'(' | b')' => return Err(INVALID),
                b',' if !in_args => {
                    end = i;
                    break;
                }
                _ => (),
            }
        }
        let decl = text[..end].trim_ascii();
        let (name, ty) = decl
            .split_once(|c: char| c.is_ascii_whitespace())
            .ok_or(INVALID)?;
        let ident = name.strip_prefix('@').ok_or("Expected @parameter")?;
        if in_args
            || ident.is_empty()
            || name.len() > 128
            || ident.as_bytes()[0].is_ascii_digit()
            || !ident
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            || names.iter().any(|(n, _)| n.eq_ignore_ascii_case(name))
        {
            return Err("Invalid or duplicate RPC parameter name");
        }
        names.push((name, parse_type(ty.trim_ascii_start(), profile)?));
        if end == text.len() {
            return Ok(names);
        }
        text = &text[end + 1..];
    }
}
