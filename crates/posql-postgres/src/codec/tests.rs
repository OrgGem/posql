use super::*;

fn round_trip(kind: Kind, value: Value) -> BytesMut {
    let param = BindValue::new(kind, value.clone()).unwrap();
    let mut bytes = BytesMut::new();
    let null = Param(&param)
        .to_sql_checked(&bind_type(kind), &mut bytes)
        .unwrap();
    assert!(!matches!(null, IsNull::Yes));
    assert_eq!(decode(kind, &bytes), Some(value));
    bytes
}

#[test]
fn dates_use_pg_epoch_euclidean_division_and_reject_excess_ticks() {
    assert_eq!(round_trip(Kind::Date, Value::Date(730_119))[..], [0; 4]);
    for scale in 0..=6 {
        let kind = Kind::DateTime2(scale);
        let last_tick = 86_400 * 10u64.pow(scale.into()) - 1;
        for days in [0, 730_118, 730_119, 3_652_058] {
            for ticks in [0, 1, last_tick] {
                let bytes = round_trip(kind, Value::DateTime2 { days, ticks });
                if days == 730_118 && ticks == last_tick {
                    assert_eq!(&bytes[..], &(-micros_per_tick(scale)).to_be_bytes());
                }
            }
        }
        if scale < 6 {
            assert_eq!(decode(kind, &(-1i64).to_be_bytes()), None);
        }
        for n in [i64::MIN, i64::MAX] {
            assert_eq!(decode(kind, &n.to_be_bytes()), None);
        }
    }
    for n in [i32::MIN, -730_120, 3_652_059 - 730_119, i32::MAX] {
        assert_eq!(decode(Kind::Date, &n.to_be_bytes()), None);
    }
}

#[test]
fn valid_binary_domains_include_empty_and_typed_null() {
    for (kind, value) in [
        (Kind::TinyInt, Value::TinyInt(255)),
        (Kind::SmallInt, Value::SmallInt(-32768)),
        (Kind::Int, Value::Int(i32::MAX)),
        (Kind::BigInt, Value::BigInt(i64::MIN)),
        (Kind::Bit, Value::Bit(false)),
        (Kind::Guid, Value::Guid(std::array::from_fn(|i| i as u8))),
        (Kind::VarBinary(16), Value::Binary(vec![])),
        (Kind::VarBinary(8000), Value::Binary(vec![255; 8000])),
        (Kind::NVarCharN(80), Value::Text("😀".repeat(40))),
        (Kind::Real, Value::Real((-0.0f32).to_bits())),
        (Kind::Float, Value::Float(1)),
    ] {
        round_trip(kind, value);
        let param = BindValue::new(kind, Value::Null).unwrap();
        let mut out = BytesMut::new();
        assert!(matches!(
            Param(&param).to_sql_checked(&bind_type(kind), &mut out),
            Ok(IsNull::Yes)
        ));
        assert!(out.is_empty());
        assert!(Param(&param).to_sql_checked(&Type::JSON, &mut out).is_err());
    }
}

#[test]
fn reject_divergent_storage_and_nonfinite_float_values() {
    for n in [-1i16, 256] {
        assert!(decode(Kind::TinyInt, &n.to_be_bytes()).is_none());
    }
    assert!(decode(Kind::Bit, &[2]).is_none());
    assert!(decode(Kind::VarBinary(16), &[0; 17]).is_none());
    assert!(decode(Kind::Guid, &[0; 15]).is_none());
    assert!(decode(Kind::NVarCharN(80), "😀".repeat(41).as_bytes()).is_none());
    for n in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        assert!(decode(Kind::Real, &n.to_be_bytes()).is_none());
        assert!(decode(Kind::Float, &(n as f64).to_be_bytes()).is_none());
    }
}

#[test]
fn typed_row_costs_include_only_the_actual_wire_lengths() {
    for (kind, value, fixed, nullable) in [
        (Kind::Int, Value::Int(42), 4, 5),
        (Kind::Real, Value::Real(1), 4, 5),
        (Kind::BigInt, Value::BigInt(1), 8, 9),
        (Kind::Bit, Value::Bit(true), 1, 2),
        (
            Kind::Decimal {
                precision: 9,
                scale: 2,
            },
            Value::Decimal(1),
            6,
            6,
        ),
        (
            Kind::Decimal {
                precision: 12,
                scale: 2,
            },
            Value::Decimal(1),
            10,
            10,
        ),
        (
            Kind::Decimal {
                precision: 28,
                scale: 0,
            },
            Value::Decimal(1),
            14,
            14,
        ),
        (
            Kind::Decimal {
                precision: 38,
                scale: 1,
            },
            Value::Decimal(1),
            18,
            18,
        ),
        (
            Kind::DateTime2(3),
            Value::DateTime2 { days: 0, ticks: 0 },
            8,
            8,
        ),
        (Kind::Guid, Value::Guid([0; 16]), 17, 17),
        (Kind::VarBinary(16), Value::Binary(vec![1; 16]), 18, 18),
        (Kind::NVarCharN(80), Value::Text("😀".repeat(40)), 162, 162),
    ] {
        let mut column = Column {
            name: "n".to_owned(),
            kind,
            nullable: false,
        };
        assert_eq!(field_bytes(&column, &value), Ok(fixed));
        assert!(field_bytes(&column, &Value::Null).is_err());
        column.nullable = true;
        assert_eq!(field_bytes(&column, &value), Ok(nullable));
        let null = if matches!(kind, Kind::VarBinary(_) | Kind::NVarCharN(_)) {
            2
        } else {
            1
        };
        assert_eq!(field_bytes(&column, &Value::Null), Ok(null));
    }
}
