//! Independent, byte-level RPC and ROW expectations, including the Tedious
//! parameter vectors recorded in docs/g9.3/acceptance.md.
use super::*;
use posql_core::{Column, Value};

fn rpc(ty: &str, wire: &[u8]) -> Vec<u8> {
    let mut request = header(&format!("@p {ty}"));
    argument(&mut request, "@p", wire);
    request
}

fn expect(ty: &str, kind: Kind, value: Value, info: &[u8], data: &[u8]) {
    let input = rpc(ty, &[info, data].concat());
    let bind = BindValue::new(kind, value.clone()).unwrap();
    let (_, params) = decode_catalog_v3(&input).unwrap();
    assert_eq!(params, [("@p".into(), bind)], "{ty}");
    if !matches!(kind, Kind::Int | Kind::NVarCharN(_)) {
        assert!(decode_catalog_typed(&input).is_err(), "v2 accepted {ty}");
    }
    for cut in [1, data.len(), data.len() + 1] {
        assert!(decode_catalog_v3(&input[..input.len() - cut]).is_err());
    }
    let mut result = vec![];
    let nullable = !matches!(info[0], 0x30 | 0x34 | 0x38 | 0x7f | 0x32 | 0x3b | 0x3e);
    let col = Column {
        name: "c".into(),
        kind,
        nullable,
    };
    crate::scalar::type_info(&mut result, &col, &[9, 4, 0xd0, 0, 0x34]);
    assert_eq!(result, info, "{ty}");
    result.clear();
    crate::scalar::encode(&mut result, &col, &value).unwrap();
    assert_eq!(result, data, "{ty}");
    if nullable {
        let null: &[u8] = if matches!(kind, Kind::NVarCharN(_) | Kind::VarBinary(_)) {
            &[255, 255]
        } else {
            &[0]
        };
        let (_, params) = decode_catalog_v3(&rpc(ty, &[info, null].concat())).unwrap();
        assert_eq!(
            params,
            [("@p".into(), BindValue::new(kind, Value::Null).unwrap())]
        );
        result.clear();
        crate::scalar::encode(&mut result, &col, &Value::Null).unwrap();
        assert_eq!(result, null);
    } else {
        assert!(crate::scalar::encode(&mut result, &col, &Value::Null).is_err());
    }
}

#[test]
fn six_tedious_vectors_have_exact_payloads_in_both_directions() {
    expect(
        "bigint",
        Kind::BigInt,
        Value::BigInt(i64::MIN),
        &[0x26, 8],
        &[8, 0, 0, 0, 0, 0, 0, 0, 0x80],
    );
    expect(
        "decimal(12, 2)",
        Kind::Decimal {
            precision: 12,
            scale: 2,
        },
        Value::Decimal(999_999_999_999),
        &[0x6a, 9, 12, 2],
        &[9, 1, 255, 15, 165, 212, 232, 0, 0, 0],
    );
    expect("date", Kind::Date, Value::Date(0), &[0x28], &[3, 0, 0, 0]);
    expect(
        "datetime2(3)",
        Kind::DateTime2(3),
        Value::DateTime2 {
            days: 3_652_058,
            ticks: 86_399_999,
        },
        &[0x2a, 3],
        &[7, 0xff, 0x5b, 0x26, 0x05, 0xda, 0xb9, 0x37],
    );
    expect(
        "uniqueidentifier",
        Kind::Guid,
        Value::Guid(0x00112233445566778899aabbccddeeff_u128.to_be_bytes()),
        &[0x24, 16],
        &[
            16, 0x33, 0x22, 0x11, 0, 0x55, 0x44, 0x77, 0x66, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd,
            0xee, 0xff,
        ],
    );
    expect(
        "varbinary(16)",
        Kind::VarBinary(16),
        Value::Binary(vec![0xde, 0xad]),
        &[0xa5, 16, 0],
        &[2, 0, 0xde, 0xad],
    );
}

#[test]
fn typed_numbers_and_dates_require_exact_type_and_length_even_when_null() {
    for (ty, wire) in [
        ("bigint", &[0x26, 4, 0][..]),
        ("tinyint", &[0x26, 1, 2, 0, 1]),
        ("smallint", &[0x26, 2, 1, 0]),
        ("real", &[0x6d, 8, 0]),
        ("float", &[0x6d, 4, 0]),
        ("float", &[0x6d, 8, 8, 0, 0, 0, 0, 0, 0, 0xf0, 0x7f]),
        ("real", &[0x3b, 0, 0, 0xc0, 0x7f]),
        ("bit", &[0x32, 2]),
        ("bit", &[0x68, 1, 1, 2]),
        ("decimal(9,2)", &[0x6a, 5, 9, 2, 5, 2, 0, 0, 0, 0]),
        ("decimal(1,0)", &[0x6a, 5, 1, 0, 5, 1, 10, 0, 0, 0]),
        ("decimal(12,2)", &[0x6a, 9, 12, 3, 0]),
        ("decimal(12,2)", &[0x6a, 9, 13, 2, 0]),
        ("decimal(12,2)", &[0x6a, 5, 12, 2, 0]),
        ("decimal(12,2)", &[0x6a, 9, 12, 2, 5, 1, 0, 0, 0, 0]),
        ("date", &[0x28, 3, 0xdb, 0xb9, 0x37]),
        ("datetime2(3)", &[0x2a, 2, 0]),
        ("datetime2(3)", &[0x2a, 3, 7, 0, 0x5c, 0x26, 5, 0, 0, 0]),
        ("uniqueidentifier", &[0x24, 15, 0]),
        ("varbinary(16)", &[0xa5, 0xff, 0xff, 0xff, 0xff]),
        ("varbinary(16)", &[0xa5, 1, 0, 2, 0, 1, 2]),
        ("varbinary(1)", &[0xa5, 2, 0, 2, 0, 1, 2]),
    ] {
        assert!(decode_catalog_v3(&rpc(ty, wire)).is_err(), "{ty}");
    }
}

#[test]
fn declaration_grammar_distinguishes_scale_from_arguments_and_rejects_ambiguous_types() {
    let mut mixed = header("@a smallint, @p DeCiMal ( 12, 2 ), @z bit");
    argument(&mut mixed, "@P", &[0x6a, 9, 12, 2, 0]);
    argument(&mut mixed, "@z", &[0x68, 1, 1, 1]);
    argument(&mut mixed, "@a", &[0x34, 255, 255]);
    let (_, args) = decode_catalog_v3(&mixed).unwrap();
    assert_eq!(
        args,
        [
            (
                "@P".into(),
                BindValue::new(
                    Kind::Decimal {
                        precision: 12,
                        scale: 2
                    },
                    Value::Null
                )
                .unwrap()
            ),
            (
                "@z".into(),
                BindValue::new(Kind::Bit, Value::Bit(true)).unwrap()
            ),
            (
                "@a".into(),
                BindValue::new(Kind::SmallInt, Value::SmallInt(-1)).unwrap()
            ),
        ]
    );
    assert!(decode_catalog_typed(&mixed).is_err());
    for invalid in [
        "int OUTPUT",
        "nvarchar(+2)",
        "datetime2(7)",
        "datetime2",
        "varbinary(max)",
        "nvarchar(4001)",
        "varbinary(8001)",
        "numeric(12)",
        "numeric(38,39)",
        "decimal(0,0)",
        "decimal(39,2)",
        "decimal(12,2,2)",
        "decimal((12),2)",
        "decimal(12,2",
        "decimal(12,2) OUTPUT",
        "tinyint,",
        "float(24)",
        "datetimeoffset(3)",
        "bit,@P int",
        "varchar(10)",
    ] {
        assert!(
            declarations(&format!("@p {invalid}"), Profile::Catalog3).is_err(),
            "{invalid}"
        );
    }
}
