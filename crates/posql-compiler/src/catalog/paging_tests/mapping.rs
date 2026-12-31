use super::*;

fn renumber(mut text: String) -> CatalogSnapshot {
    // Keep logical names, but move every relation and column. A hidden
    // dependency on fixture IDs must not survive this second mapping.
    for table in LAB.tables() {
        let id = table.id;
        text = text.replace(&format!("id = {id}\n"), &format!("id = {}\n", id + 1000));
        for column in &table.columns {
            let id = column.id;
            text = text.replace(&format!("id = {id},"), &format!("id = {},", id + 1000));
        }
        let pk = table
            .primary_key
            .iter()
            .map(|id| id + 1000)
            .collect::<Vec<_>>();
        text = text.replace(&format!("{:?}", table.primary_key), &format!("{pk:?}"));
    }
    for (from, to) in LAB.joins() {
        for endpoint in [from, to] {
            let moved = endpoint.map(|id| id + 1000);
            text = text.replace(&format!("{endpoint:?}"), &format!("{moved:?}"));
        }
    }
    CatalogSnapshot::parse(&text).unwrap()
}

#[test]
fn all_ef_domains_follow_quoted_physical_names_and_alternate_ids() {
    let mapped = V6
        .replace(
            r#"physical = ["public", ""#,
            r#"physical = ["My\"shop", "Lab."#,
        )
        .replace(r#"column = ""#, r#"column = "PG \""#);
    let physical = CatalogSnapshot::parse(&mapped).unwrap();
    let alternate = renumber(mapped);
    for sql in [R35, R36, R37, R38, R39, R40, R41, R42] {
        let sql = sql
            .replace("[o0]", "[ChildAlias]")
            .replace("[o]", "[ParentAlias]");
        let args: Vec<_> = ["@p1", "@p2", "@afterLine", "@afterId", "@n", "@p"]
            .iter()
            .filter(|&&name| sql.contains(name))
            .map(|&name| (name.to_string(), Some(2)))
            .collect();
        let original = compile_catalog(&LAB, &sql, &args).unwrap();
        let moved = compile_catalog(&physical, &sql, &args).unwrap();
        let changed = compile_catalog(&alternate, &sql, &args).unwrap();
        assert_ne!(original.sql, moved.sql);
        assert_eq!(original.catalog, moved.catalog);
        assert_ne!(original.source, moved.source);
        assert_ne!(moved.source, changed.source);
        assert_eq!(original.columns, changed.columns);
        assert_eq!(moved.sql, changed.sql);
        assert!(moved.sql.contains(r#""My""shop"."Lab."#));
        assert!(moved.sql.contains(r#"."PG """#));
        assert!(!changed.sql.contains("Alias"));
        let mut spec = page(&original).clone();
        for key in &mut spec.order {
            key.field.1 += 1000;
        }
        if let PageDomain::Group { keys } = &mut spec.domain {
            for key in keys {
                key.1 += 1000;
            }
        }
        assert_eq!(*page(&changed), spec);
        let dependencies: Vec<_> = original
            .catalog
            .unwrap()
            .dependencies
            .iter()
            .map(|(o, c)| (*o, c + 1000))
            .collect();
        assert_eq!(changed.catalog.unwrap().dependencies, dependencies);
    }
}

fn nine_key_catalog() -> CatalogSnapshot {
    let mut extra = String::new();
    for i in 0..9 {
        write!(extra,r#"{{ id = 90{i}, name = "key{i}", column = "k{i}", pg = "int4", tds = "int", nullable = true }},"#).unwrap();
    }
    let text = V6.replacen("columns = [", &format!("columns = [{extra}"), 1);
    CatalogSnapshot::parse(&text).unwrap()
}

// Test the order ceiling independently of the GROUP BY and projection limits.
// The ninth key exists in this catalog and does not duplicate an earlier key.
fn check_order_ceiling(plan: &QueryPlan) {
    let mut spec = page(plan).clone();
    let params = &plan.catalog.as_ref().unwrap().params;
    assert_eq!(spec.order.len(), 8);
    assert!(spec.valid_shape(params));
    spec.order.push(PageOrder {
        field: (0, 908),
        descending: false,
    });
    assert!(!spec.valid_shape(params));
}

#[test]
fn eight_group_keys_are_legal_even_when_all_are_hidden() {
    let catalog = nine_key_catalog();
    for n in [8, 9] {
        let keys = (0..n)
            .map(|i| format!("key{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let sql = format!(
            "SELECT TOP 0 COUNT(*) AS n FROM dbo.Customers GROUP BY {keys} ORDER BY {keys}"
        );
        let plan = compile_catalog(&catalog, &sql, &[]);
        assert_eq!(plan.is_ok(), n == 8);
        if let Ok(plan) = plan {
            check_order_ceiling(&plan);
            let cat = plan.catalog.unwrap();
            assert_eq!(cat.dependencies.len(), 8);
            assert_eq!(cat.outputs, [OutputOrigin::CountStar]);
        }
    }
}

#[test]
fn distinct_order_ceiling_is_the_same_before_and_after_wrapper_lowering() {
    let catalog = nine_key_catalog();
    for n in [8, 9] {
        let keys = (0..n)
            .map(|i| format!("key{i}"))
            .collect::<Vec<_>>()
            .join(",");
        let direct = format!("SELECT DISTINCT TOP 1 {keys} FROM dbo.Customers c ORDER BY {keys}");
        let wrapped = format!(
            "SELECT TOP 1 {keys} FROM (SELECT DISTINCT {keys} FROM dbo.Customers c) d ORDER BY {keys}"
        );
        for (sql, wrapper) in [(direct, false), (wrapped, true)] {
            let result = compile_catalog(&catalog, &sql, &[]);
            if n == 8 {
                let plan = result.unwrap();
                assert_eq!(page(&plan).domain, PageDomain::Distinct { wrapper });
                check_order_ceiling(&plan);
            } else {
                assert_eq!(result.unwrap_err(), UNSUPPORTED);
            }
        }
    }
}

#[test]
fn invalid_graph_edits_never_produce_an_approved_paged_statement() {
    for broken in [
        V6.replace("id = 401,", "id = 101,"),
        V6.replace("primary_key = [401]", "primary_key = []"),
        V6.replace("from = [50, 501]", "from = [50, 401]"),
        V6.replace("format = 6", "format = 9"),
        V6.replace("posql_reader", ""),
    ] {
        assert!(CatalogSnapshot::parse(&broken).is_err());
    }
    let partial = CatalogSnapshot::parse(V6.rsplit_once("[[joins]]").unwrap().0).unwrap();
    assert!(compile_catalog(&partial, &format!("SELECT TOP 0 {EXISTS}"), &[]).is_err());
}
