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

#[test]
fn fixed_and_nullable_integer_and_float_tokens_keep_width_and_sign() {
    // First byte after TYPE_INFO is the value length only on nullable types.
    macro_rules! vectors {
        ($ty:literal, $kind:ident, $token:literal, $ntoken:literal, $values:expr) => {
            for n in $values {
                let data = n.to_le_bytes();
                let width = data.len() as u8;
                expect($ty, Kind::$kind, Value::$kind(n), &[$token], &data);
                let mut body = vec![width];
                body.extend(data);
                expect($ty, Kind::$kind, Value::$kind(n), &[$ntoken, width], &body);
            }
        };
    }
    vectors!("tinyint", TinyInt, 0x30, 0x26, [0u8, 255]);
    vectors!("smallint", SmallInt, 0x34, 0x26, [i16::MIN, i16::MAX]);
    vectors!("int", Int, 0x38, 0x26, [i32::MIN, i32::MAX]);
    vectors!(
        "bigint",
        BigInt,
        0x7f,
        0x26,
        [i64::MIN, i64::MAX, 9_007_199_254_740_993]
    );
    vectors!(
        "real",
        Real,
        0x3b,
        0x6d,
        [
            0u32,
            1,
            (-0.0f32).to_bits(),
            f32::MIN.to_bits(),
            f32::MAX.to_bits()
        ]
    );
    vectors!(
        "float(53)",
        Float,
        0x3e,
        0x6d,
        [
            0u64,
            1,
            (-0.0f64).to_bits(),
            f64::MIN.to_bits(),
            f64::MAX.to_bits()
        ]
    );
    expect(
        "float",
        Kind::Float,
        Value::Float(1),
        &[0x3e],
        &1u64.to_le_bytes(),
    );
    for bit in [false, true] {
        expect("bit", Kind::Bit, Value::Bit(bit), &[0x32], &[u8::from(bit)]);
        expect(
            "bit",
            Kind::Bit,
            Value::Bit(bit),
            &[0x68, 1],
            &[1, u8::from(bit)],
        );
    }
}

#[test]
fn decimal_thresholds_validate_precision_after_reading_every_magnitude_byte() {
    for (precision, width) in [
        (1, 5),
        (9, 5),
        (10, 9),
        (19, 9),
        (20, 13),
        (28, 13),
        (29, 17),
        (38, 17),
    ] {
        for scale in [0, precision] {
            let kind = Kind::Decimal { precision, scale };
            let name = format!("numeric({precision},{scale})");
            let limit = 10u128.pow(u32::from(precision));
            for sign in [0, 1] {
                let coefficient = (limit - 1) as i128;
                let value = Value::Decimal(if sign == 0 { -coefficient } else { coefficient });
                let mut data = vec![width, sign];
                data.extend_from_slice(&(limit - 1).to_le_bytes()[..usize::from(width - 1)]);
                expect(
                    &name,
                    kind,
                    value.clone(),
                    &[0x6a, width, precision, scale],
                    &data,
                );
                // SqlClient 6.1.8 uses 17 bytes even for decimal(12,2).
                let mut wide = vec![0x6c, 17, precision, scale, 17, sign];
                wide.extend((limit - 1).to_le_bytes());
                let (_, args) = decode_catalog_v3(&rpc(&name, &wide)).unwrap();
                assert_eq!(args[0].1, BindValue::new(kind, value).unwrap());
                for bad in [limit, u128::MAX] {
                    wide[6..].copy_from_slice(&bad.to_le_bytes());
                    assert!(decode_catalog_v3(&rpc(&name, &wide)).is_err());
                }
            }
        }
    }
}

#[test]
fn datetime2_days_and_last_tick_are_checked_for_every_supported_scale() {
    for (scale, width) in [(0, 3), (1, 3), (2, 3), (3, 4), (4, 4), (5, 5), (6, 5)] {
        let ty = format!("datetime2({scale})");
        let limit = 86_400u64 * 10u64.pow(u32::from(scale));
        for days in [0u32, 730_119, 3_652_058] {
            for ticks in [0, limit - 1] {
                let mut data = vec![width + 3];
                data.extend_from_slice(&ticks.to_le_bytes()[..usize::from(width)]);
                data.extend_from_slice(&days.to_le_bytes()[..3]);
                expect(
                    &ty,
                    Kind::DateTime2(scale),
                    Value::DateTime2 { days, ticks },
                    &[0x2a, scale],
                    &data,
                );
            }
        }
        let mut invalid = vec![0x2a, scale, width + 3];
        invalid.extend_from_slice(&limit.to_le_bytes()[..usize::from(width)]);
        invalid.extend([0; 3]);
        assert!(decode_catalog_v3(&rpc(&ty, &invalid)).is_err());
    }
    expect(
        "date",
        Kind::Date,
        Value::Date(3_652_058),
        &[0x28],
        &[3, 0xda, 0xb9, 0x37],
    );
}

#[test]
fn binary_and_text_distinguish_empty_null_and_maximum_values() {
    for n in [0, 1, 15, 16, 8000] {
        let value = (0..n).map(|i| i as u8).collect::<Vec<_>>();
        let limit = if n <= 16 { 16u16 } else { 8000 };
        let mut wire = (n as u16).to_le_bytes().to_vec();
        wire.extend_from_slice(&value);
        let [lo, hi] = limit.to_le_bytes();
        expect(
            &format!("varbinary({limit})"),
            Kind::VarBinary(limit),
            Value::Binary(value),
            &[0xa5, lo, hi],
            &wire,
        );
    }
    for units in [50u16, 80, 4000] {
        let text = "😀".repeat(usize::from(units / 2));
        let [lo, hi] = (units * 2).to_le_bytes();
        let mut wire = vec![lo, hi];
        wire.extend(unicode(&text));
        expect(
            &format!("nvarchar({units})"),
            Kind::NVarCharN(units),
            Value::Text(text),
            &[0xe7, lo, hi, 9, 4, 0xd0, 0, 0x34],
            &wire,
        );
    }
    for bad in [&[0, 0][..], &[0, 0xd8], &[0, 0xdc], &[0]] {
        let mut request = header("@id nvarchar(80)");
        nvarchar(&mut request, 160, Some(bad));
        assert!(decode_catalog_v3(&request).is_err());
    }
}

#[test]
fn format_three_strictly_limits_parameters_and_consumes_the_last_argument() {
    for count in [32, 33] {
        let declaration = (0..count)
            .map(|i| format!("@p{i} decimal(38, 0)"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut input = header(&declaration);
        for i in (0..count).rev() {
            argument(&mut input, &format!("@p{i}"), &[0x6a, 17, 38, 0, 0]);
        }
        assert_eq!(decode_catalog_v3(&input).is_ok(), count == 32);
        if count == 32 {
            for n in 0..input.len() {
                assert!(decode_catalog_v3(&input[..n]).is_err());
            }
        }
        argument(&mut input, "@p0", &[0x6a, 17, 38, 0, 0]);
        assert!(decode_catalog_v3(&input).is_err());
    }
    assert!(decode_catalog_v3(&vec![0; MAX_BODY + 1]).is_err());
}

#[test]
fn typed_rpc_body_limit_is_inclusive_across_all_arguments() {
    // Exercise the decoder directly. The transport also counts ALL_HEADERS.
    let declaration = (0..17)
        .map(|i| format!("@p{i} varbinary(8000)"))
        .collect::<Vec<_>>()
        .join(", ");
    for bytes in [MAX_BODY, MAX_BODY + 1] {
        let mut body = header(&declaration);
        for i in 0..17 {
            argument(&mut body, &format!("@p{i}"), &[0xa5, 0x40, 0x1f]);
            let size = (bytes - body.len() - 2).min(8000);
            body.extend((size as u16).to_le_bytes());
            body.resize(body.len() + size, 0x17);
        }
        assert_eq!(body.len(), bytes);
        let decoded = decode_catalog_v3(&body);
        if bytes == MAX_BODY {
            assert_eq!(decoded.unwrap().1.len(), 17);
        } else {
            assert_eq!(decoded.unwrap_err(), "RPC exceeds size limit");
        }
    }
}

#[test]
fn paging_intn_preserves_wire_order_names_and_little_endian_extremes() {
    // The TDS layer does not merge separate parameters with equal values, nor
    // does it decide whether a given value is legal as TOP, OFFSET, or FETCH.
    let sql = "SELECT o.Id FROM dbo.Orders o WHERE o.Id <= @n ORDER BY o.Id \
               OFFSET @skip ROWS FETCH NEXT @take ROWS ONLY";
    for (stmt, params, flag) in [("", "", 2), ("@statement", "@params", 0)] {
        let mut request = PROC.to_vec();
        request[4] = flag;
        named_text(&mut request, stmt, sql, None);
        let after_sql = request.len();
        named_text(&mut request, params, "@n int, @skip int, @take int", None);
        argument(&mut request, "@TAKE", &[0x26, 4, 4, 0xe8, 3, 0, 0]);
        argument(&mut request, "@skip", &[0x26, 4, 4, 0xff, 0xff, 0xff, 0x7f]);
        argument(&mut request, "@n", &[0x26, 4, 4, 0xe8, 3, 0, 0]);
        let (statement, values) = decode_catalog_v3(&request).unwrap();
        assert_eq!(statement, sql);
        assert_eq!(
            values,
            [
                ("@TAKE".into(), BindValue::Int(Some(1000))),
                ("@skip".into(), BindValue::Int(Some(i32::MAX))),
                ("@n".into(), BindValue::Int(Some(1000))),
            ]
        );
        for end in 0..request.len() {
            // Tedious may omit @params. Its statement-only frame is valid TDS,
            // although the compiler will reject unbound names in this SQL.
            if !stmt.is_empty() && end == after_sql {
                assert_eq!(decode_catalog_v3(&request[..end]).unwrap().1, []);
                continue;
            }
            assert!(decode_catalog_v3(&request[..end]).is_err());
        }
    }
}

#[test]
fn invoice_metadata_and_exact_decimal_coefficients_cross_the_js_integer_limit() {
    // Independent little-endian vectors for R67, T99.04 and the product 5
    // boundary that is deliberately outside the Tedious business matrix.
    for (precision, scale, coefficient, payload) in [
        (
            13,
            2,
            1_999_999_999_998_i128,
            &[9, 1, 0xfe, 0x1f, 0x4a, 0xa9, 0xd1, 1, 0, 0][..],
        ),
        (
            23,
            2,
            -1_050,
            &[13, 0, 0x1a, 4, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        ),
        (
            25,
            4,
            999_999_999_998_000_000_000_001,
            &[
                13, 1, 1, 0xe0, 0xb5, 0xf7, 0x1b, 0xcb, 0xce, 0x1b, 0xc2, 0xd3, 0, 0,
            ],
        ),
    ] {
        expect(
            &format!("decimal({precision},{scale})"),
            Kind::Decimal { precision, scale },
            Value::Decimal(coefficient),
            &[0x6a, payload[0], precision, scale],
            payload,
        );
    }
}

#[test]
fn calendar_wire_preserves_adjacent_milliseconds_without_client_timezone_conversion() {
    for ms in [122, 123] {
        // 2024-02-29, counted from 0001-01-01.
        expect(
            "datetime2(3)",
            Kind::DateTime2(3),
            Value::DateTime2 {
                days: 738_944,
                ticks: u64::from(ms),
            },
            &[0x2a, 3],
            &[7, ms, 0, 0, 0, 0x80, 0x46, 0x0b],
        );
    }
}

#[test]
fn int_collection_envelope_keeps_declaration_and_wire_limits_independent() {
    let mut body = PROC.to_vec();
    text(&mut body, SQL, None);
    let decl = format!("{:<8192}", "@id nvarchar(4000)");
    for bytes in [8192, 8193] {
        let mut request = body.clone();
        let input = format!("{decl:<bytes$}");
        text(&mut request, &input, Some((2 * bytes) as u64));
        nvarchar(&mut request, 4, Some(&unicode("[]")));
        assert_eq!(decode_catalog_v3(&request).is_ok(), bytes == 8192);
    }
    // SQL NULL, JSON null, empty text, empty array and over-budget arrays
    // are distinct valid wire values. Their grammar belongs to the compiler.
    let mut forms = vec![
        None,
        Some(String::new()),
        Some(format!("[{}0]", "0,".repeat(256))),
    ];
    forms.extend(["[]", "[null]", "[0]"].map(|s| Some(s.to_owned())));
    for value in forms {
        let mut request = header("@id nvarchar(4000)");
        nvarchar(&mut request, 8000, value.as_deref().map(unicode).as_deref());
        let (_, args) = decode_catalog_v3(&request).unwrap();
        assert_eq!(
            args,
            [("@ID".into(), BindValue::NVarChar { units: 4000, value })]
        );
    }
    for (decl, max) in [
        ("@id nvarchar(4000)", 4), // too few wire bytes for [0]
        ("@id nvarchar(2)", 8000), // declared width too small
        ("@id nvarchar(4000)", u16::MAX),
        ("@id nvarchar(max)", 8000),
        ("@id nvarchar(4000)", 7999),
    ] {
        let mut request = header(decl);
        nvarchar(&mut request, max, Some(&unicode("[0]")));
        assert!(decode_catalog_v3(&request).is_err());
    }
}
