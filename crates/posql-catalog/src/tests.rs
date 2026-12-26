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
        ("format = 1", "format = 2"),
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
