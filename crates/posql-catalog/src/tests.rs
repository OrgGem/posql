use super::*;

const SAMPLE: &str = include_str!("lab.toml");

#[test]
fn catalog_normalizes_logical_names_only_and_quotes_physical_components() {
    let input = SAMPLE
        .replace("public", "Tenant.A")
        .replace("customer_id", "Field\\\"One");
    let catalog = CatalogSnapshot::parse(&input).unwrap();
    let t = catalog.table("DBO", "customers").unwrap();
    assert_eq!(t.quoted(), "\"Tenant.A\".\"customers\"");
    assert_eq!(t.column("ID").unwrap().quoted(), "\"Field\"\"One\"");
    assert!(t.column("sort_key").is_none());
    assert!(catalog.table("public", "Customers").is_none());
    assert_eq!(
        catalog.by_id(20).unwrap().column("Active").unwrap().kind,
        Kind::Bit
    );
}

#[test]
fn digest_identifies_the_policy_and_ignores_declaration_order() {
    let digest = |s: &str| CatalogSnapshot::parse(s).unwrap().digest();
    let mut parts = SAMPLE.split("[[tables]]");
    let header = parts.next().unwrap();
    let one = parts.next().unwrap();
    let two = parts.next().unwrap();
    assert_eq!(
        digest(SAMPLE),
        digest(&format!("{header}[[tables]]{two}\n[[tables]]{one}"))
    );
    for (old, new) in [
        ("posql_reader", "role_b"),
        ("customer_name", "NewName"),
        ("id = 102", "id = 110"),
        ("nullable = true", "nullable = false"),
        ("\"Customers\"", "\"Parties\""),
    ] {
        assert_ne!(digest(SAMPLE), digest(&SAMPLE.replace(old, new)));
    }
}

#[test]
fn rejects_unknown_policy_collisions_invalid_keys_and_type_mismatches() {
    for (old, new) in [
        ("format = 1", "format = 11"),
        ("catalog-v1", "sales-v2"),
        ("Sales", "Other"),
        ("select", "insert"),
        ("Regions", "CUSTOMERS"),
        ("\"regions\"", "\"customers\""),
        ("\"Name\"", "\"ID\""),
        ("customer_name", "customer_id"),
        ("id = 20\n", "id = 10\n"),
        ("id = 202", "id = 102"),
        ("[101]", "[101,101]"),
        ("[101]", "[102]"),
        ("[101]", "[201]"),
        ("varchar(50)", "varchar(80)"),
        ("pg_catalog.default", "arbitrary"),
        ("project", "compare"),
        ("bool", "int4"),
        ("customer_id", &"a".repeat(64)),
        ("public", "pg_catalog"),
        ("format = 1", "format = 1\nsql = 'unused'"),
    ] {
        let bad = SAMPLE.replace(old, new);
        assert_ne!(bad, SAMPLE);
        assert!(CatalogSnapshot::parse(&bad).is_err(), "{old} -> {new}");
    }
    assert!(CatalogSnapshot::parse(&" ".repeat(MAX_BYTES + 1)).is_err());
}

const V2: &str = include_str!("lab-v2.toml");

#[test]
fn format_two_validates_declared_relationships_and_text_policy() {
    let parse = CatalogSnapshot::parse;
    let lab = parse(V2).unwrap();
    assert_eq!(lab.format(), 2);
    assert_eq!(lab.joins(), &[([10, 103], [20, 201])]);
    assert!(lab.by_id(10).unwrap().column("Name").unwrap().text_equality);
    assert!(!lab.by_id(20).unwrap().column("Code").unwrap().text_equality);
    for (old, new) in [
        ("format = 2", "format = 1"),
        ("eq_cs_as_space", "case_insensitive"),
        ("[10, 103]", "[10, 102]"),
        ("[10, 103]", "[10, 201]"),
        ("[20, 201]", "[20, 202]"),
        ("[20, 201]", "[10, 101]"),
        ("[20, 201]", "[30, 201]"),
    ] {
        let bad = V2.replace(old, new);
        assert_ne!(bad, V2);
        assert!(parse(&bad).is_err(), "{old} -> {new}");
    }
    assert!(parse(&format!("{V2}\n[[joins]]\nfrom=[10,103]\nto=[20,201]")).is_err());
    let no_join = SAMPLE.replace("format = 1", "format = 2");
    let projected = V2.replace("eq_cs_as_space", "project");
    assert_ne!(lab.digest(), parse(&projected).unwrap().digest());
    assert_ne!(
        parse(&projected).unwrap().digest(),
        parse(&no_join).unwrap().digest()
    );
    assert_ne!(
        parse(&no_join).unwrap().digest(),
        parse(SAMPLE).unwrap().digest()
    );
    assert!(parse(&SAMPLE.replace("project", "eq_cs_as_space")).is_err());
}

fn rename_column(src: &str, old: &str, new: &str) -> String {
    src.replace(
        &format!("name = \"{old}\""),
        &format!("name = \"{new}\", rename_from = \"{old}\""),
    )
}

#[test]
fn reload_stages_changes_without_mutating_live_history() {
    let first = CatalogSnapshot::parse(V2).unwrap();
    let renamed = rename_column(V2, "Name", "DisplayName");
    let second = first.reload(&renamed).unwrap();
    assert_eq!(first.epoch(), 1);
    assert_eq!(second.epoch(), 2);
    assert!(first.by_id(10).unwrap().column("Name").is_some());
    assert!(second.by_id(10).unwrap().column("Name").is_none());
    assert_eq!(
        second.by_id(10).unwrap().column("DisplayName").unwrap().id,
        102
    );
    assert_eq!(second.reload(&renamed).unwrap().epoch(), 2);
    let clean = V2.replace("\"Name\"", "\"DisplayName\"");
    assert_eq!(second.reload(&clean).unwrap().digest(), second.digest());
    let third = second
        .reload(&rename_column(&clean, "DisplayName", "FullName"))
        .unwrap();
    assert_eq!(third.epoch(), 3);
    let clean = V2.replace("\"Name\"", "\"FullName\"");
    assert!(
        third
            .reload(&rename_column(&clean, "FullName", "nAmE"))
            .is_err()
    );
    let additional=clean.replace("id = 103,", "id = 104, name = \"SortKey\", column = \"sort_key\", pg = \"int4\", tds = \"int\", nullable = true },\n { id = 103,");
    assert_eq!(third.reload(&additional).unwrap().epoch(), 4);
    assert!(
        third
            .reload(&additional.replace("SortKey", "NAME"))
            .is_err()
    );
    let moved = V2.replace(
        "logical = [\"dbo\", \"Regions\"]",
        "logical = [\"dbo\", \"Areas\"]\nrename_from = [\"dbo\", \"Regions\"]",
    );
    let areas = first.reload(&moved).unwrap();
    assert_eq!(areas.table("dbo", "Areas").unwrap().id, 20);
    assert_eq!(areas.reload(&moved).unwrap().epoch(), areas.epoch());
    assert!(areas.reload(V2).is_err());
}

#[test]
fn reload_refuses_incompatible_changes_or_invalid_renames() {
    let first = CatalogSnapshot::parse(V2).unwrap();
    assert!(CatalogSnapshot::parse(SAMPLE).unwrap().reload(V2).is_err());
    assert!(first.reload(SAMPLE).is_err());
    for (old, new) in [
        ("posql_reader", "another"),
        ("id = 1,", "id = 3,"),
        ("id = 2,", "id = 4,"),
        ("id = 102", "id = 999"),
        ("eq_cs_as_space", "project"),
        ("customer_name", "other"),
        ("nullable = true", "nullable = false"),
        ("Regions", "Zones"),
        (
            "name = \"Name\"",
            "name = \"Title\", rename_from = \"Wrong\"",
        ),
        ("[10, 103]", "[10, 101]"),
    ] {
        let candidate = V2.replace(old, new);
        assert_ne!(candidate, V2);
        assert!(first.reload(&candidate).is_err(), "{old} -> {new}");
    }
}

#[test]
fn reordered_join_and_table_declarations_keep_the_canonical_digest_and_epoch() {
    let (tables, first_join) = V2.split_once("[[joins]]").unwrap();
    let second_join = "\nfrom=[10,101]\nto=[20,201]\n";
    let source = format!("{V2}\n[[joins]]{second_join}");
    let [header, customers, regions]: [&str; 3] = tables
        .split("[[tables]]")
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    let reordered = format!(
        "{header}[[tables]]{regions}\n[[tables]]{customers}\n[[joins]]{second_join}[[joins]]{first_join}"
    );
    let current = CatalogSnapshot::parse(&source).unwrap();
    let next = current.reload(&reordered).unwrap();
    assert_eq!(current.digest(), next.digest());
    assert_eq!(current.epoch(), next.epoch());
    assert!(current.reload(V2).is_err());
    assert_ne!(
        current.digest(),
        CatalogSnapshot::parse(V2).unwrap().digest()
    );
}

#[test]
fn reload_adds_tables_but_never_removes_or_reassigns_a_retired_name() {
    const TABLE: &str = r#"
[[tables]]
id=30
logical=["dbo","Cities"]
physical=["public","cities"]
primary_key=[301]
permissions=["select"]
columns=[{id=301,name="Id",column="city_id",pg="int4",tds="int",nullable=false}]
"#;
    let current = CatalogSnapshot::parse(V2).unwrap();
    let added = current.reload(&format!("{V2}{TABLE}")).unwrap();
    assert_eq!(added.table("dbo", "Cities").unwrap().id, 30);
    assert!(added.reload(V2).is_err());
    let renamed = V2.replace(
        "logical = [\"dbo\", \"Regions\"]",
        "logical=[\"dbo\",\"Areas\"]\nrename_from=[\"dbo\",\"Regions\"]",
    );
    let areas = current.reload(&renamed).unwrap();
    let clean = V2.replace("Regions", "Areas");
    for bad in [
        TABLE.replace("Cities", "rEgIoNs"),
        TABLE.replace("301", "201"),
        TABLE.replace("id=30\n", "id=20\n"),
        TABLE.replace("id=30\n", "id=30\nrename_from=[\"dbo\",\"Other\"]\n"),
        TABLE.replace("name=\"Id\"", "name=\"Id\",rename_from=\"CityId\""),
    ] {
        assert!(areas.reload(&format!("{clean}{bad}")).is_err(), "{bad}");
    }
}

const V3: &str = include_str!("lab-v3.toml");

#[test]
fn typed_mappings_are_opt_in_and_reject_lossy_or_unbounded_pairs() {
    let lab = CatalogSnapshot::parse(V3).unwrap();
    assert_eq!(lab.format(), 3);
    assert_eq!(lab.joins(), &[([10, 103], [20, 201])]);
    let products = lab.by_id(30).unwrap();
    assert_eq!(products.columns.len(), 13);
    assert_eq!(products.column("label").unwrap().kind, Kind::NVarCharN(80));
    assert_eq!(products.column("tag").unwrap().kind, Kind::VarBinary(16));
    assert_eq!(products.column("tier").unwrap().kind, Kind::TinyInt);
    assert_eq!(products.column("stock").unwrap().kind, Kind::SmallInt);
    for (old, new) in [
        ("format = 3", "format = 2"),
        ("decimal(12,2)", "decimal(12,3)"),
        ("(12,2)", "(39,2)"),
        ("(12,2)", "(0,0)"),
        ("(12,2)", "(1,2)"),
        ("(12,2)", "(12,-1)"),
        ("datetime2(3)", "datetime2(6)"),
        ("(3)", "(7)"),
        ("varchar(80)", "varchar(4001)"),
        ("nvarchar(80)", "nvarchar(79)"),
        ("varbinary(16)", "varbinary(8001)"),
        ("varbinary(16)", "varbinary(0)"),
        ("float(53)", "float(52)"),
        ("int8", "int4"),
        ("uuid", "bytea"),
        ("float4", "float8"),
    ] {
        let bad = V3.replace(old, new);
        assert_ne!(bad, V3);
        assert!(CatalogSnapshot::parse(&bad).is_err(), "{old} -> {new}");
    }
}

#[test]
fn typed_digests_and_reload_track_every_type_argument_and_policy() {
    let first = CatalogSnapshot::parse(V3).unwrap();
    let aliases = V3
        .replace("decimal(12,2)", "numeric(12, 2)")
        .replace("float(53)", "float");
    assert_eq!(first.reload(&aliases).unwrap().epoch(), 1);
    let renamed = rename_column(V3, "Label", "Caption");
    assert_eq!(first.reload(&renamed).unwrap().epoch(), 2);
    for (old, new) in [
        ("(12,2)", "(13,2)"),
        ("(12,2)", "(12,3)"),
        ("(3)", "(6)"),
        ("tinyint", "smallint"),
        ("varchar(80)", "varchar(336)"),
        ("varbinary(16)", "varbinary(272)"),
        ("eq_cs_as_space", "project"),
    ] {
        let changed = V3.replace(old, new);
        assert_ne!(
            first.digest(),
            CatalogSnapshot::parse(&changed).unwrap().digest()
        );
        assert!(first.reload(&changed).is_err());
    }
    let prior = CatalogSnapshot::parse(V2).unwrap();
    let upgraded = V2.replace("format = 2", "format = 3");
    let new = CatalogSnapshot::parse(&upgraded).unwrap();
    assert_ne!(prior.digest(), new.digest());
    assert!(prior.reload(&upgraded).is_err());
    assert!(new.reload(V2).is_err());
}

#[test]
fn format_three_requires_an_explicit_legacy_text_exception() {
    let current = CatalogSnapshot::parse(V3).unwrap();
    let updated = V3.replace("legacy_nvarchar = true, ", "");
    let strict = CatalogSnapshot::parse(&updated).unwrap();
    let name = |s: &CatalogSnapshot| s.by_id(10).unwrap().column("Name").unwrap().kind;
    assert_eq!(name(&current), Kind::NVarChar);
    assert_eq!(name(&strict), Kind::NVarCharN(50));
    assert_ne!(current.digest(), strict.digest());
    assert!(current.reload(&updated).is_err());
    for src in [SAMPLE, V2, V3] {
        let bad = src.replace(
            "column = \"customer_id\"",
            "column = \"customer_id\", legacy_nvarchar = true",
        );
        assert!(CatalogSnapshot::parse(&bad).is_err());
    }
    assert!(CatalogSnapshot::parse(&V3.replace("varchar(50)", "varchar(80)")).is_err());
}

#[test]
fn stable_mapping_identities() {
    use std::fmt::Write;
    for (src, expected) in [
        (
            SAMPLE,
            "b2f280ee3c5fa9cde77a7c335af009621f15b273ce1105b4ea3ccb3d38267b5a",
        ),
        (
            V2,
            "ffa9e000efb0a58b1ee9099fcda1bfb3ab424b20184f8564590b5117fb400eb4",
        ),
        (
            V3,
            "deae048b22ac61e25db87b5405949862d4c6c1f40ef24ba55316758b344632bb",
        ),
        (
            V4,
            "5b6ee2f2c9e3ba17523392021add7420b7bef11e8c9f1d91843dd4c983ca4fe4",
        ),
        (
            V5,
            "771ec7e6aed3c6c7034fd2df89c2977db7d305a100487155fd0f914f71af0184",
        ),
    ] {
        let mut digest = String::new();
        for byte in CatalogSnapshot::parse(src).unwrap().digest() {
            write!(digest, "{byte:02x}").unwrap();
        }
        assert_eq!(digest, expected);
    }
}

const V4: &str = include_str!("lab-v4.toml");

#[test]
fn directed_relationships_are_versioned_and_order_independent() {
    let lab = CatalogSnapshot::parse(V4).unwrap();
    assert_eq!(lab.format(), 4);
    assert_eq!(lab.tables().len(), 6);
    assert_eq!(lab.joins().len(), 6);
    assert!(lab.joins().contains(&([40, 403], [40, 401])));
    assert_eq!(lab.by_id(50).unwrap().primary_key, [501, 502]);
    let (head, edges) = V4.split_once("[[joins]]\nfrom = [40, 402]").unwrap();
    let mut reversed = format!("\nfrom = [40, 402]{edges}")
        .rsplit("[[joins]]")
        .map(str::to_string)
        .collect::<Vec<_>>();
    reversed.insert(0, head.into());
    assert_eq!(
        lab.reload(&reversed.join("[[joins]]")).unwrap().digest(),
        lab.digest()
    );
    for (a, b) in [
        ("[40, 403]", "[40, 401]"),
        ("[40, 403]", "[60, 603]"),
        ("[40, 403]", "[60, 602]"),
        ("[10, 101]", "[50, 501]"),
        ("[40, 403]", "[40, 602]"),
        ("id = 603", "id = 60"),
        ("id = 603", "id = 1"),
        ("format = 4", "format = 3"),
    ] {
        assert!(
            CatalogSnapshot::parse(&V4.replace(a, b)).is_err(),
            "{a} -> {b}"
        );
    }
    for (a, b) in [
        ("[501, 502]", "[502, 501]"),
        ("[40, 403]", "[40, 402]"),
        ("order_lines", "Odd.Schema Name"),
    ] {
        let changed = V4.replace(a, b);
        assert_ne!(
            CatalogSnapshot::parse(&changed).unwrap().digest(),
            lab.digest()
        );
        assert!(lab.reload(&changed).is_err());
    }
    let v3 = CatalogSnapshot::parse(V3).unwrap();
    let v4 = V3.replace("format = 3", "format = 4");
    assert_ne!(v3.digest(), CatalogSnapshot::parse(&v4).unwrap().digest());
    assert!(v3.reload(&v4).is_err());
}

const V5: &str = include_str!("lab-v5.toml");

#[test]
fn scoped_catalog_keeps_graph_constraints_and_separates_versions() {
    let v4 = CatalogSnapshot::parse(V4).unwrap();
    let six = V4.replace("format = 4", "format = 5");
    let six_tables = CatalogSnapshot::parse(&six).unwrap();
    let lab = CatalogSnapshot::parse(V5).unwrap();
    assert_eq!(lab.format(), 5);
    assert_eq!(lab.tables().len(), 7);
    assert_eq!(lab.joins().len(), 7);
    assert!(lab.joins().contains(&([70, 702], [40, 401])));
    assert!(lab.joins().contains(&([40, 403], [40, 401])));
    assert_ne!(six_tables.digest(), v4.digest());
    assert_ne!(six_tables.digest(), lab.digest());
    assert!(six_tables.reload(V5).is_err());
    assert!(v4.reload(&six).is_err());
    assert_eq!(lab.reload(V5).unwrap().epoch(), 1);
    for (old, new) in [
        ("format = 5", "format = 11"),
        ("id = 703", "id = 70"),
        ("id = 703", "id = 2"),
        ("id = 70\n", "id = 603\n"),
        ("[70, 702]", "[70, 602]"),
        ("[40, 403]", "[40, 401]"),
        ("[40, 401]", "[40, 402]"),
        ("[70, 702]", "[30, 302]"),
    ] {
        assert!(
            CatalogSnapshot::parse(&V5.replace(old, new)).is_err(),
            "{old} -> {new}"
        );
    }
}

#[test]
fn paging_is_opt_in_and_preserves_the_verified_schema() {
    let v6 = include_str!("lab-v6.toml");
    assert_eq!(V5.replace("format = 5", "format = 6"), v6);
    let old = CatalogSnapshot::parse(V5).unwrap();
    let lab = CatalogSnapshot::parse(v6).unwrap();
    assert_eq!(lab.format(), 6);
    assert_eq!(lab.joins(), old.joins());
    for table in old.tables() {
        let same = lab.by_id(table.id).unwrap();
        assert_eq!(same.primary_key, table.primary_key);
        for column in &table.columns {
            assert_eq!(same.column(&column.name).unwrap().id, column.id);
        }
    }
    assert_ne!(lab.digest(), old.digest());
    assert!(old.reload(v6).is_err());
    assert!(lab.reload(V5).is_err());
    assert_eq!(lab.reload(v6).unwrap().epoch(), 1);
    for changed in [
        v6.replace("posql_reader", "other_reader"),
        v6.replace("[501, 502]", "[502, 501]"),
        v6.rsplit_once("[[joins]]").unwrap().0.to_string(),
    ] {
        assert_ne!(
            CatalogSnapshot::parse(&changed).unwrap().digest(),
            lab.digest()
        );
        assert!(lab.reload(&changed).is_err());
    }
    for (from, to) in [
        ("format = 6", "format = 11"),
        ("id = 703", "id = 2"),
        ("[40, 403]", "[40, 401]"),
        (r#"["select"]"#, r#"["update"]"#),
    ] {
        assert!(CatalogSnapshot::parse(&v6.replace(from, to)).is_err());
    }
}

#[test]
fn ordinal_prefix_is_opt_in_and_changes_the_format_seven_digest() {
    let v6 = include_str!("lab-v6.toml");
    let v7 = include_str!("lab-v7.toml");
    let plain = v6.replace("format = 6", "format = 7");
    let property = r#", prefix = "ordinal""#;
    assert_eq!(v7.replace(property, ""), plain);
    let old = CatalogSnapshot::parse(v6).unwrap();
    let disabled = CatalogSnapshot::parse(&plain).unwrap();
    let enabled = CatalogSnapshot::parse(v7).unwrap();
    assert_ne!(old.digest(), disabled.digest());
    assert_ne!(disabled.digest(), enabled.digest());
    assert!(old.reload(&plain).is_err());
    assert!(disabled.reload(v7).is_err());
    assert!(enabled.reload(&plain).is_err());
    assert_eq!(enabled.reload(v7).unwrap().epoch(), 1);
    for table in enabled.tables() {
        for col in &table.columns {
            assert_eq!(col.ordinal_prefix, col.id == 102);
        }
    }
    for change in [
        v7.replace("format = 7", "format = 6"),
        v7.replace("ordinal", "lowercase"),
        v7.replace("eq_cs_as_space", "project"),
        v7.replace(property, &property.repeat(2)),
        v7.replace("id = 101,", r#"id = 101, prefix = "ordinal","#),
        v7.replace("id = 703", "id = 2"),
        v7.replace("[40, 403]", "[40, 401]"),
    ] {
        assert!(CatalogSnapshot::parse(&change).is_err());
    }
}

#[test]
fn blocks_require_a_new_digest_and_a_restart_but_keep_the_same_mapping() {
    let v7 = include_str!("lab-v7.toml");
    let v8 = include_str!("lab-v8.toml");
    assert_eq!(v7.replace("format = 7", "format = 8"), v8);
    let old = CatalogSnapshot::parse(v7).unwrap();
    let lab = CatalogSnapshot::parse(v8).unwrap();
    assert_eq!(lab.format(), 8);
    assert_eq!(lab.joins(), old.joins());
    assert_ne!(old.digest(), lab.digest());
    assert!(old.reload(v8).is_err());
    assert!(lab.reload(v7).is_err());
    assert_eq!(lab.reload(v8).unwrap().epoch(), 1);
    for change in [
        v8.replace(r#", prefix = "ordinal""#, ""),
        v8.replace("shipment_id", "shipment_number"),
        v8.replace("[501, 502]", "[502, 501]"),
        v8.rsplit_once("[[joins]]").unwrap().0.to_owned(),
    ] {
        assert_ne!(
            lab.digest(),
            CatalogSnapshot::parse(&change).unwrap().digest()
        );
        assert!(lab.reload(&change).is_err());
    }
    for invalid in [
        v8.replace("format = 8", "format = 11"),
        v8.replace("ordinal", "other"),
        v8.replace("eq_cs_as_space", "project"),
        v8.replace("id = 703", "id = 2"),
        v8.replace("[40, 403]", "[40, 401]"),
    ] {
        assert!(CatalogSnapshot::parse(&invalid).is_err());
    }
}

#[test]
fn date_decimal_expressions_require_a_new_snapshot() {
    let old = include_str!("lab-v8.toml");
    let source = include_str!("lab-v9.toml");
    assert_eq!(old.replace("format = 8", "format = 9"), source);
    let v8 = CatalogSnapshot::parse(old).unwrap();
    let v9 = CatalogSnapshot::parse(source).unwrap();
    assert_eq!(v9.format(), 9);
    assert_eq!(v9.joins(), v8.joins());
    assert_eq!(v9.tables().len(), 7);
    assert_ne!(v8.digest(), v9.digest());
    assert!(v8.reload(source).is_err());
    assert!(v9.reload(old).is_err());
    assert_eq!(v9.reload(source).unwrap().epoch(), 1);
    for change in [
        source.replace(r#", prefix = "ordinal""#, ""),
        source.replace("product_id", "product_key"),
        source.replace("[501, 502]", "[502, 501]"),
        source.rsplit_once("[[joins]]").unwrap().0.to_owned(),
    ] {
        assert_ne!(
            v9.digest(),
            CatalogSnapshot::parse(&change).unwrap().digest()
        );
        assert!(v9.reload(&change).is_err());
    }
    assert!(CatalogSnapshot::parse(&source.replace("format = 9", "format = 11")).is_err());
}

#[test]
fn collection_filters_require_a_new_snapshot() {
    let old = include_str!("lab-v9.toml");
    let source = include_str!("lab-v10.toml");
    assert_eq!(old.replace("format = 9", "format = 10"), source);
    let v9 = CatalogSnapshot::parse(old).unwrap();
    let v10 = CatalogSnapshot::parse(source).unwrap();
    assert_eq!(v10.format(), 10);
    assert_eq!(v10.joins(), v9.joins());
    assert_eq!(v10.tables().len(), 7);
    assert_ne!(v9.digest(), v10.digest());
    assert!(v9.reload(source).is_err());
    assert!(v10.reload(old).is_err());
    assert_eq!(v10.reload(source).unwrap().epoch(), 1);
    let changed = source.replace("customer_id", "client_id");
    assert_ne!(
        v10.digest(),
        CatalogSnapshot::parse(&changed).unwrap().digest()
    );
    assert!(v10.reload(&changed).is_err());
    assert!(CatalogSnapshot::parse(&source.replace("format = 10", "format = 11")).is_err());
}
