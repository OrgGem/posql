//! Parse the actual provider commands and independent T-SQL fixtures as
//! inputs. The compiler test must not need a running server or a .NET SDK.
use posql_catalog::CatalogSnapshot;
use posql_compiler::compile_catalog_typed;
use posql_core::BindValue;
use std::sync::LazyLock;
static LAB: LazyLock<CatalogSnapshot> = LazyLock::new(|| {
    CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v10.toml")).unwrap()
});
static OLD: LazyLock<CatalogSnapshot> = LazyLock::new(|| {
    CatalogSnapshot::parse(include_str!("../../posql-catalog/src/lab-v9.toml")).unwrap()
});

fn bag(name: &str, data: &str) -> (String, BindValue) {
    (
        name.to_owned(),
        BindValue::NVarChar {
            units: 4000,
            value: Some(data.to_owned()),
        },
    )
}

use serde_json::Value;

fn ef_params(cmd: &Value) -> Vec<(String, BindValue)> {
    cmd["binds"]
        .as_array()
        .unwrap()
        .iter()
        .map(|bind| {
            let name = bind["name"].as_str().unwrap();
            match bind["type"].as_str().unwrap() {
                "Int" => (
                    name.to_owned(),
                    BindValue::Int(Some(bind["value"].as_i64().unwrap().try_into().unwrap())),
                ),
                "NVarChar" => {
                    assert_eq!(bind["size"], 4000);
                    bag(name, bind["value"].as_str().unwrap())
                }
                other => panic!("unexpected type {other}"),
            }
        })
        .collect()
}

fn check(
    cmd: &Value,
    args: &[(String, BindValue)],
    old_success: bool,
    width: usize,
    expected: &[BindValue],
) {
    let sql = cmd["sql"].as_str().unwrap();
    let id = cmd["id"].as_str().unwrap();
    let old = compile_catalog_typed(&OLD, sql, args);
    assert_eq!(old.is_ok(), old_success, "{id}");
    let new = compile_catalog_typed(&LAB, sql, args).unwrap_or_else(|e| panic!("{id}: {e}"));
    assert_eq!(new.columns.len(), width, "{id}");
    assert!(
        new.columns
            .iter()
            .all(|col| col.kind == posql_core::Kind::Int),
        "{id}"
    );
    let spec = new.catalog.as_ref().unwrap();
    assert_eq!(spec.params, expected, "{id}");
    if let Ok(before) = old {
        assert_eq!(before.sql, new.sql, "{id}");
        assert_eq!(before.columns, new.columns, "{id}");
        assert_eq!(before.catalog, new.catalog, "{id}");
    } else {
        assert!(spec.relation.as_ref().unwrap().collection_read, "{id}");
        assert!(spec.read.is_some(), "{id}");
        assert!(
            !new.sql.contains("OPENJSON") && !new.sql.contains('@'),
            "{id}"
        );
    }
}

#[test]
fn ef_commands_have_stable_metadata_and_rebind_each_input() {
    let commands = include_str!("../../../docs/g9.10/commands.jsonl");
    assert_eq!(commands.lines().count(), 32);
    for (i, line) in commands.lines().enumerate() {
        let cmd: Value = serde_json::from_str(line).unwrap();
        let id = format!("R{}.{:02}", 73 + i / 4, 1 + i % 4);
        assert_eq!(cmd["id"], id);
        let mut params = ef_params(&cmd);
        // R73.01 uses an explicit false predicate WHERE 0 = 1.
        let values = if i == 0 {
            vec![BindValue::Int(Some(0)), BindValue::Int(Some(1))]
        } else {
            params.iter().map(|(_, v)| v.clone()).collect()
        };
        params.reverse();
        check(
            &cmd,
            &params,
            i < 12 && i != 10,
            if i >= 28 { 3 } else { 2 },
            &values,
        );
    }
}

#[test]
fn tsql_fixture_keeps_slot_roles_and_order_including_exists_one() {
    let commands: Vec<Value> =
        serde_json::from_str(include_str!("../../../docs/g9.10/tsql.json")).unwrap();
    assert_eq!(commands.len(), 10);
    for (i, cmd) in commands.iter().enumerate() {
        let n = i + 1;
        assert_eq!(cmd["id"], format!("T910.{n:02}"));
        let param = |name: &str| bag(&format!("@{name}"), &cmd["binds"][name].to_string());
        let mut args = vec![];
        let int = |v| BindValue::Int(Some(v));
        let values = match n {
            1 => (1..=32).map(int).collect(),
            2 => (4..=20).map(int).collect(),
            3 => vec![int(10), BindValue::Int(None)],
            4 => vec![int(20), BindValue::Int(None)],
            5..=10 => {
                let mut values = vec![];
                if matches!(n, 7 | 8) {
                    values.push(int(1));
                }
                args.push(param("bag"));
                if n == 10 {
                    args.push(param("skip"));
                }
                values.extend(args.iter().map(|(_, v)| v.clone()));
                args.reverse();
                values
            }
            _ => unreachable!(),
        };
        check(
            cmd,
            &args,
            matches!(n, 3 | 4),
            if n == 9 { 2 } else { 1 },
            &values,
        );
    }
}
