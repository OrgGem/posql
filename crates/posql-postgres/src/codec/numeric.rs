//! PostgreSQL binary NUMERIC: count, weight, sign, display scale and
//! base-10,000 digits. We only accept the finite, exact decimal(p,s) subset.
//! Work from the least significant group to avoid scaling a 38-digit
//! coefficient by up to 1000 just to append group padding.
use bytes::{BufMut, BytesMut};

const NEG: u16 = 0x4000;
const MAX_GROUPS: usize = 11; // ceil((p-s)/4) + ceil(s/4), p <= 38

/// Caller has validated coefficient and scale against the declared Kind.
pub(super) fn encode(out: &mut BytesMut, coefficient: i128, scale: u8) {
    let mut groups = [0u16; MAX_GROUPS];
    let mut value = coefficient.unsigned_abs();
    let mut start = MAX_GROUPS;
    let mut width = if scale.is_multiple_of(4) {
        4
    } else {
        scale % 4
    };
    while value != 0 {
        let divisor = 10u128.pow(width.into());
        start -= 1;
        groups[start] = ((value % divisor) * (10_000 / divisor)) as u16;
        value /= divisor;
        width = 4;
    }
    let end = groups
        .iter()
        .rposition(|&d| d != 0)
        .map_or(start, |i| i + 1);
    let weight = if start == end {
        0
    } else {
        (MAX_GROUPS - start) as i16 - i16::from(scale.div_ceil(4)) - 1
    };
    out.put_u16((end - start) as u16);
    out.put_i16(weight);
    out.put_u16(if coefficient < 0 { NEG } else { 0 });
    out.put_u16(scale.into());
    for digit in &groups[start..end] {
        out.put_u16(*digit);
    }
}

pub(super) fn decode(raw: &[u8], precision: u8, scale: u8) -> Option<i128> {
    if raw.len() < 8 {
        return None;
    }
    let count = usize::from(u16::from_be_bytes([raw[0], raw[1]]));
    let weight = i16::from_be_bytes([raw[2], raw[3]]);
    let sign = u16::from_be_bytes([raw[4], raw[5]]);
    let dscale = u16::from_be_bytes([raw[6], raw[7]]);
    if raw.len() != 8 + count * 2 || dscale != u16::from(scale) || !matches!(sign, 0 | NEG) {
        return None;
    }
    if count == 0 {
        return (sign == 0 && weight == 0).then_some(0);
    }
    let fractional = i16::from(scale.div_ceil(4));
    let integer = i16::from((precision - scale).div_ceil(4));
    if weight < -fractional || weight >= integer {
        return None;
    }
    let total = (weight + 1 + fractional) as usize;
    if count > total {
        return None;
    }
    let mut magnitude = 0i128;
    for pos in 0..total {
        let mut digit = 0i128;
        if pos < count {
            let i = 8 + pos * 2;
            digit = i128::from(u16::from_be_bytes([raw[i], raw[i + 1]]));
            if digit >= 10_000 || (digit == 0 && (pos == 0 || pos + 1 == count)) {
                return None;
            }
        }
        let padding = if pos + 1 == total {
            10i128.pow(u32::from((4 - scale % 4) % 4))
        } else {
            1
        };
        if digit % padding != 0 {
            return None;
        }
        magnitude = magnitude
            .checked_mul(10_000 / padding)?
            .checked_add(digit / padding)?;
    }
    if magnitude >= 10i128.pow(precision.into()) {
        return None;
    }
    Some(if sign == NEG { -magnitude } else { magnitude })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finite_wire_values_cover_all_decimal_scales_and_group_boundaries() {
        for p in 1..=38u8 {
            for s in 0..=p {
                let limit = 10i128.pow(p.into()) - 1;
                let scale_factor = 10i128.pow(s.into());
                for coefficient in [
                    0,
                    1,
                    -1,
                    limit,
                    -limit,
                    (limit / scale_factor) * scale_factor,
                    limit / 3,
                ] {
                    let mut buffer = BytesMut::new();
                    encode(&mut buffer, coefficient, s);
                    assert_eq!(
                        decode(&buffer, p, s),
                        Some(coefficient),
                        "{coefficient} at ({p},{s})"
                    );
                }
            }
        }
    }

    #[test]
    fn reject_special_wrong_scale_length_digits_and_nonzero_padding() {
        let price = [0, 2, 0, 0, 0, 0, 0, 2, 0, 9, 0x26, 0xac]; // 9.99
        assert_eq!(decode(&price, 12, 2), Some(999));
        assert_eq!(decode(&price, 2, 2), None);
        assert_eq!(decode(&price, 12, 3), None);
        for i in 0..price.len() {
            assert_eq!(decode(&price[..i], 12, 2), None);
        }
        for (i, v) in [
            (4, 0xc0),
            (4, 0xd0),
            (4, 0xf0),
            (3, 10),
            (3, 254),
            (8, 0xff),
            (11, 0xad),
        ] {
            let mut bad = price;
            bad[i] = v;
            assert_eq!(decode(&bad, 12, 2), None);
        }
    }
}
