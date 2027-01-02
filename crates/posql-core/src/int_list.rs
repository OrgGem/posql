//! Format 10 admits only a flat JSON array of int32 values and nulls.
//! Both the compiler and the PG adapter check the original RPC value.
use crate::BindValue;

pub const MAX_INT_LIST: usize = 256;

/// Does not build an unbounded JSON tree or round through a floating type.
pub fn int_list(bind: &BindValue) -> Option<Vec<Option<i32>>> {
    let BindValue::NVarChar {
        units: 1..=4000,
        value: Some(text),
    } = bind
    else {
        return None;
    };
    // Valid inputs are ASCII, so UTF-16 units and string bytes coincide.
    if !text.is_ascii() || text.len() > usize::from(bind.kind().units()?) {
        return None;
    }
    fn trim(value: &str) -> &str {
        value.trim_matches([' ', '\t', '\r', '\n'])
    }
    let items = trim(text).strip_prefix('[')?.strip_suffix(']')?;
    let mut values = Vec::new();
    if trim(items).is_empty() {
        return Some(values);
    }
    for raw in items.split(',') {
        if values.len() == MAX_INT_LIST {
            return None;
        }
        let token = trim(raw);
        let item = if token == "null" {
            None
        } else {
            let digits = token.strip_prefix('-').unwrap_or(token);
            if (digits.starts_with('0') && digits.len() > 1)
                || !digits.as_bytes().iter().all(u8::is_ascii_digit)
            {
                return None;
            }
            Some(token.parse::<i32>().ok()?)
        };
        values.push(item);
    }
    Some(values)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(s: &str) -> BindValue {
        BindValue::NVarChar {
            units: 4000,
            value: Some(s.into()),
        }
    }

    #[test]
    fn list_shape_range_and_nulls() {
        assert_eq!(int_list(&input("  [ \t ]\r\n")), Some(vec![]));
        assert_eq!(
            int_list(&input("[null, -2147483648, 2147483647, -0,0,0,null]")),
            Some(vec![
                None,
                Some(i32::MIN),
                Some(i32::MAX),
                Some(0),
                Some(0),
                Some(0),
                None
            ])
        );
        for invalid in [
            "",
            "null",
            "1",
            "[0]x",
            "[,]",
            "[] []",
            "[null,]",
            "[+1]",
            "[1e2]",
            "[1.1]",
            "[00]",
            "[-01]",
            "[2147483648]",
            "[-2147483649]",
            "[true]",
            "[\"2\"]",
            "[[]]",
            "[{}]",
            "[\u{b}1]",
            "[1,,2]",
            "[１]",
        ] {
            assert!(int_list(&input(invalid)).is_none(), "{invalid:?}");
        }
        for bind in [
            BindValue::Int(None),
            BindValue::NVarChar {
                units: 10,
                value: None,
            },
            BindValue::NVarChar {
                units: 2,
                value: Some("[0]".into()),
            },
            BindValue::NVarChar {
                units: 4001,
                value: Some("[]".into()),
            },
        ] {
            assert!(int_list(&bind).is_none());
        }
    }

    #[test]
    fn limit_counts_duplicates_and_nulls() {
        for n in [255, 256, 257] {
            let text = format!("[{}null]", "0,".repeat(n - 1));
            assert_eq!(
                int_list(&input(&text)).map(|v| v.len()),
                (n <= 256).then_some(n)
            );
        }
    }
}
