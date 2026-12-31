//! Independent regression and adversarial cases for the format eight boundary.
use super::*;
use std::sync::LazyLock;

const V8: &str = include_str!("../../../posql-catalog/src/lab-v8.toml");
static LAB: LazyLock<CatalogSnapshot> = LazyLock::new(|| CatalogSnapshot::parse(V8).unwrap());
static OLD: LazyLock<CatalogSnapshot> = LazyLock::new(|| {
    CatalogSnapshot::parse(include_str!("../../../posql-catalog/src/lab-v7.toml")).unwrap()
});

#[test]
fn new_format_preserves_unrelated_planners_and_their_rejections() {
    for sql in [
        "SELECT o.Id AS OrderId, (SELECT COUNT(*) FROM dbo.OrderLines l WHERE l.OrderId=o.Id) AS LineCount FROM dbo.Orders o WHERE o.Id<=105 ORDER BY o.Id",
        "SELECT TOP 2 d.CustomerId FROM (SELECT DISTINCT q.CustomerId FROM dbo.Orders q) d ORDER BY d.CustomerId",
        "SELECT TOP 2 o.CustomerId FROM dbo.Orders o WHERE EXISTS (SELECT 1 FROM dbo.Shipments s WHERE o.Id=s.OrderId) ORDER BY o.Id",
        "SELECT CASE WHEN EXISTS (SELECT 1 FROM dbo.Orders o WHERE o.CustomerId=2) THEN CAST(1 AS bit) ELSE CAST(0 AS bit) END",
        "SELECT TOP(2) l.OrderId,l.LineNo FROM dbo.OrderLines l WHERE 2=l.LineNo AND (l.OrderId=101)",
        "SELECT TOP(3) o.Id AS OrderId,l.LineNo,l.Quantity FROM dbo.Orders o JOIN dbo.OrderLines l ON o.Id=l.OrderId WHERE o.Id<=105 ORDER BY l.Quantity DESC,o.Id,l.LineNo",
        "WITH W AS (SELECT Id FROM dbo.Orders o) SELECT Id FROM W t",
        "SELECT Id FROM dbo.Customers UNION ALL SELECT Id FROM dbo.Orders",
    ] {
        let old = compile_catalog(&OLD, sql, &[]).unwrap();
        let new = compile_catalog(&LAB, sql, &[]).unwrap();
        assert_eq!(old.sql, new.sql, "{sql}");
        assert_eq!(old.columns, new.columns);
        assert_eq!(old.catalog, new.catalog);
        assert!(new.catalog.as_ref().unwrap().blocks.is_none());
        assert_ne!(old.source, new.source);
    }
    for sql in [
        "SELECT TOP(2) Id FROM dbo.Orders WHERE CustomerId=1",
        "SELECT Id FROM dbo.Orders ORDER BY Id OFFSET 0 ROWS FETCH NEXT 1 ROW",
        "SELECT Id FROM dbo.Orders WHERE Id IN (SELECT Id FROM dbo.Products)",
        "SELECT Id AS K, CustomerId AS k FROM dbo.Orders",
    ] {
        let err = compile_catalog(&OLD, sql, &[]).unwrap_err();
        assert_eq!(compile_catalog(&LAB, sql, &[]).unwrap_err(), err);
    }
}

use posql_core::{BlockField, BlockPlan, BlockRole, BlockValue, JoinKind};

fn check(sql: &str, args: &[(&str, i32)], slots: &[i32]) -> QueryPlan {
    let inputs: Vec<_> = args
        .iter()
        .map(|&(name, v)| (name.to_owned(), Some(v)))
        .collect();
    assert!(compile_catalog(&OLD, sql, &inputs).is_err(), "{sql}");
    let plan = compile_catalog(&LAB, sql, &inputs).unwrap_or_else(|e| panic!("{e}: {sql}"));
    let cat = plan.catalog.as_deref().unwrap();
    assert!(
        cat.read.is_none()
            && cat.scoped.is_none()
            && cat.page.is_none()
            && cat.relation.is_none()
            && cat.join.is_none()
    );
    assert!(plan.params.is_empty());
    assert_eq!(
        cat.params,
        slots
            .iter()
            .map(|&n| BindValue::Int(Some(n)))
            .collect::<Vec<_>>()
    );
    let graph = blocks(&plan);
    assert_eq!(graph.blocks[0].role, BlockRole::Root);
    assert_eq!(graph.blocks[0].outputs.len(), plan.columns.len());
    assert_eq!(cat.outputs.len(), plan.columns.len());
    for (i, col) in plan.columns.iter().enumerate() {
        assert_eq!(col, &graph.blocks[0].outputs[i].column);
        assert_eq!(cat.outputs[i], OutputOrigin::Block { ordinal: i as u8 });
    }
    assert_eq!(graph.tables.len(), plan.sql.matches("ONLY ").count());
    assert!(plan.sql.ends_with(" LIMIT 1001"));
    assert!(!plan.sql.contains('@'));
    plan
}

fn blocks(plan: &QueryPlan) -> &BlockPlan {
    plan.catalog.as_deref().unwrap().blocks.as_ref().unwrap()
}

fn reject(sql: &str) {
    assert!(compile_catalog(&LAB, sql, &[]).is_err(), "{sql}");
}

const REFERENCE: &str = "SELECT o.Id,o.CustomerId,o.PreviousOrderId,c.Id,c.RegionId FROM dbo.Orders o INNER JOIN dbo.Customers c ON o.CustomerId=c.Id WHERE o.Id<=@n ORDER BY o.Id";
const COLLECTION: &str = "SELECT c.Id,c.RegionId,o.Id,o.CustomerId,o.PreviousOrderId FROM dbo.Customers c LEFT JOIN dbo.Orders o ON c.Id=o.CustomerId WHERE c.Id<=@n ORDER BY c.Id,o.Id DESC";
const CHAIN: &str = "SELECT o.Id,o.CustomerId,o.PreviousOrderId,c.Id,c.RegionId,r.Id,r.Active FROM dbo.Orders o INNER JOIN dbo.Customers c ON o.CustomerId=c.Id LEFT JOIN dbo.Regions r ON c.RegionId=r.Id WHERE o.Id<=@n ORDER BY o.Id";
const SELF_JOIN: &str = "SELECT cur.Id, prev.Id, prev.PreviousOrderId FROM dbo.Orders cur LEFT JOIN dbo.Orders prev ON prev.Id = cur.PreviousOrderId ORDER BY cur.Id";
const OPTIONAL: &str = "SELECT x.Id, x.Name, y.Id, y.Active FROM dbo.Customers x LEFT JOIN dbo.Regions y ON y.Id = x.RegionId WHERE x.Id <= 4 ORDER BY x.Id";

#[test]
fn directed_joins_preserve_repeated_labels_and_extend_only_the_right_side() {
    for (sql, nullable) in [
        (REFERENCE, &[false, false, true, false, true][..]),
        (COLLECTION, &[false, true, true, true, true]),
        (CHAIN, &[false, false, true, false, true, true, true]),
    ] {
        for n in [0, 1, 4, 106] {
            let plan = check(sql, &[("@n", n)], &[n]);
            assert_eq!(
                plan.columns.iter().map(|c| c.nullable).collect::<Vec<_>>(),
                nullable
            );
            assert_eq!(
                plan.columns.iter().filter(|c| c.name == "Id").count(),
                blocks(&plan).tables.len()
            );
        }
    }
    let plan = check(COLLECTION, &[("@n", 4)], &[4]);
    assert!(
        plan.sql.ends_with(
            r#"ORDER BY t0."customer_id" ASC, t1."order_id" DESC NULLS LAST LIMIT 1001"#
        )
    );
    let edge = blocks(&plan).blocks[0].joins[0];
    assert_eq!(edge.from, BlockField::Base(1, 402));
    assert_eq!(edge.to, BlockField::Base(0, 101));
    assert_eq!(edge.kind, JoinKind::Left);
    let plan = check(OPTIONAL, &[], &[4]);
    assert_eq!(plan.columns[1].kind, Kind::NVarChar);
    assert_eq!(plan.columns[3].kind, Kind::Bit);
    assert!(plan.columns[3].nullable);
    assert_eq!(
        plan.catalog.unwrap().dependencies,
        [(0, 101), (0, 102), (0, 103), (1, 201), (1, 203)]
    );
}

#[test]
fn self_join_occurrences_do_not_collapse_even_with_equal_column_ids() {
    let plan = check(SELF_JOIN, &[], &[]);
    let graph = blocks(&plan);
    assert_eq!(graph.tables, [40, 40]);
    for i in 0..2 {
        assert_eq!(
            graph.blocks[0].outputs[i].value,
            BlockValue::Field(BlockField::Base(i as u8, 401))
        );
        assert_eq!(plan.columns[i].nullable, i == 1);
    }
    assert_eq!(
        plan.catalog.unwrap().dependencies,
        [(0, 401), (0, 403), (1, 401), (1, 403)]
    );
    for sql in [
        SELF_JOIN.replace("cur.Id,", "Id,"),
        SELF_JOIN.replace("ORDER BY cur.Id", "ORDER BY Id"),
        SELF_JOIN.replace("prev.Id,", "cur.Id,"),
        SELF_JOIN.replace("prev.Id =", "prev.CustomerId ="),
        SELF_JOIN.replace("LEFT JOIN", "RIGHT JOIN"),
        SELF_JOIN.replace("LEFT JOIN", "FULL JOIN"),
        SELF_JOIN.replace("cur.Id,", "cur.Id AS Id,"),
        SELF_JOIN.replace("prev", "CUR"),
        OPTIONAL.replace("x.Id, x.Name, y.Id", "x.Id AS K, x.Name, y.Id AS k"),
        OPTIONAL.replace("x.Name", "*"),
        OPTIONAL.replace("x.Id <= 4", "x.Id <= 4 OR x.Name IS NULL"),
        OPTIONAL.replace("x.Id <= 4", "x.Name <= 4"),
        OPTIONAL.replace("x.Id <= 4", "y.Active = 1"),
        COLLECTION.replace("@n", "4").replace(",o.Id DESC", ""),
        COLLECTION
            .replace("@n", "4")
            .replace("c.Id,o.Id DESC", "o.Id,c.Id"),
        COLLECTION
            .replace("@n", "4")
            .replace("SELECT", "SELECT TOP 1"),
    ] {
        reject(&sql);
    }
}

use posql_core::{BlockSource, PageBounds};

const TOP: &str = "SELECT p.Id,p.RegionId,o.Id,o.CustomerId,o.PreviousOrderId FROM (SELECT TOP(@p) c.Id,c.RegionId FROM dbo.Customers c ORDER BY c.Id) p LEFT JOIN dbo.Orders o ON p.Id=o.CustomerId ORDER BY p.Id,o.Id DESC";
const FETCH: &str = "SELECT p.Id,p.RegionId,o.Id,o.CustomerId,o.PreviousOrderId FROM (SELECT c.Id,c.RegionId FROM dbo.Customers c ORDER BY c.Id OFFSET @p ROWS FETCH NEXT @p1 ROWS ONLY) p LEFT JOIN dbo.Orders o ON p.Id=o.CustomerId ORDER BY p.Id,o.Id DESC";
const LINES: &str = "SELECT p.K, d.LineNo, d.Quantity FROM (SELECT a.Id AS K FROM dbo.Orders a ORDER BY a.Id OFFSET 2 ROWS FETCH NEXT 2 ROWS ONLY) p LEFT JOIN dbo.OrderLines d ON d.OrderId = p.K ORDER BY p.K, d.LineNo";

#[test]
fn page_cuts_parent_before_expansion_and_keeps_ordered_exports() {
    for take in [0, 1, 2, 5, 12, 1000] {
        let top = check(TOP, &[("@p", take)], &[take]);
        assert!(
            top.sql
                .contains(r#"ORDER BY t0."customer_id" ASC LIMIT $1) AS d1 LEFT JOIN"#)
        );
        assert_eq!(
            blocks(&top).blocks[1].bounds,
            Some(PageBounds::Top { take: 1 })
        );
    }
    for (skip, take) in [(0, 1), (1, 2), (4, 3), (9, 2), (i32::MAX, 1000)] {
        let page = check(FETCH, &[("@p1", take), ("@P", skip)], &[skip, take]);
        assert!(page.sql.contains("LIMIT $2 OFFSET $1) AS d1 LEFT JOIN"));
        let graph = blocks(&page);
        assert_eq!(graph.blocks.len(), 2);
        assert_eq!(
            graph.blocks[0].sources,
            [BlockSource::Derived(1), BlockSource::Base(1)]
        );
        assert_eq!(graph.blocks[1].role, BlockRole::Parent);
        assert_eq!(
            graph.blocks[1].bounds,
            Some(PageBounds::OffsetFetch { skip: 1, take: 2 })
        );
        assert_eq!(
            graph.blocks[0].outputs[1].value,
            BlockValue::Field(BlockField::Derived(1, 1))
        );
        assert_eq!(
            graph.blocks[1].outputs[1].value,
            BlockValue::Field(BlockField::Base(0, 103))
        );
    }
    let shared = FETCH.replace("@p1", "@p");
    let page = check(&shared, &[("@p", 2)], &[2]);
    assert!(page.sql.contains("LIMIT $1 OFFSET $1)"));
    for bad in [None, Some(-1), Some(0), Some(1001)] {
        assert!(compile_catalog(&LAB, &shared, &[("@p".into(), bad)]).is_err());
    }
    let page = check(LINES, &[], &[2, 2]);
    assert_eq!(blocks(&page).tables, [40, 50]);
    assert_eq!(page.columns[0].name, "K");
    assert!(page.sql.contains(r#"ON t1."order_id" = d1."v0""#));
    assert!(
        page.sql
            .ends_with(r#"ORDER BY d1."v0" ASC, t1."line_no" ASC NULLS FIRST LIMIT 1001"#)
    );
    check(
        &LINES.replace("NEXT 2 ROWS ONLY", "FIRST 2 ROW ONLY /* end */"),
        &[],
        &[2, 2],
    );
}

#[test]
fn fetch_requires_a_complete_clause_in_the_parent_and_a_total_outer_order() {
    for sql in [
        LINES.replace("NEXT ",""),
        LINES.replace("2 ROWS ONLY","2 ONLY"),
        LINES.replace(" ONLY",""),
        LINES.replace(" ONLY"," ONLY;"),
        LINES.replace(" ONLY"," ONLY extra"),
        LINES.replace(" ONLY"," ONLY FETCH NEXT 1 ROW ONLY"),
        LINES.replace(" ONLY)"," ONLY))"),
        LINES.replace(" ONLY)"," ONLY"),
        LINES.replace("NEXT 2","NEXT 0"),
        LINES.replace("OFFSET 2","OFFSET -1"),
        LINES.replace("SELECT a.Id","SELECT TOP(1) a.Id"),
        LINES.replace("SELECT a.Id","SELECT DISTINCT a.Id"),
        LINES.replace("a.Id AS K","a.Id AS K,a.CustomerId AS k"),
        LINES.replace("a.Id AS K","a.CustomerId AS K"),
        LINES.replace("BY a.Id","BY a.CustomerId"),
        LINES.replace("BY a.Id","BY a.Id DESC"),
        LINES.replace("BY p.K","BY p.K DESC"),
        LINES.replace(", d.LineNo",""),
        LINES.replace("p.K, d.LineNo","p.K, d.OrderId"),
        LINES.replace("d.Quantity","a.Id"),
        LINES.replace("d.Quantity","p.CustomerId"),
        format!("{LINES}; SELECT 1"),
        format!("{LINES} OFFSET 1 ROW FETCH FIRST 1 ROW ONLY"),
        "SELECT o.Id, (SELECT l.Quantity FROM dbo.OrderLines l WHERE o.Id=l.OrderId ORDER BY l.LineNo OFFSET 0 ROWS FETCH NEXT 1 ROW ONLY) AS Q FROM dbo.Orders o ORDER BY o.Id".into(),
    ] {
        reject(&sql);
    }
}

const FILTERED: &str = "SELECT c.Id,c.RegionId,d.Id,d.CustomerId,d.PreviousOrderId FROM dbo.Customers c LEFT JOIN (SELECT o.Id,o.CustomerId,o.PreviousOrderId FROM dbo.Orders o WHERE o.Id>=@floor) d ON c.Id=d.CustomerId WHERE c.Id<=@n ORDER BY c.Id,d.Id DESC";
const SIBLINGS: &str = "SELECT p.K, s.Parcel, s.DayValue FROM (SELECT x.Id AS K FROM dbo.Orders x ORDER BY x.Id OFFSET 1 ROWS FETCH NEXT 3 ROWS ONLY) p LEFT JOIN (SELECT x.OrderId AS OwnerId, x.Id AS Parcel, x.DeliveredDay AS DayValue FROM dbo.Shipments x WHERE x.DeliveredDay >= 9) s ON p.K = s.OwnerId ORDER BY p.K, s.Parcel DESC";

#[test]
fn filter_stays_below_left_join_and_slots_follow_sql_not_rpc_order() {
    let mut prior = None;
    for (n, floor) in [(0, 101), (2, 102), (5, 105), (6, 107)] {
        let plan = check(FILTERED, &[("@n", n), ("@floor", floor)], &[floor, n]);
        let same = check(FILTERED, &[("@floor", floor), ("@n", n)], &[floor, n]);
        assert_eq!(same, plan);
        let graph = blocks(&plan);
        assert_eq!(graph.blocks[1].role, BlockRole::Filtered);
        assert!(!graph.blocks[1].outputs[0].column.nullable);
        assert!(graph.blocks[0].outputs[2].column.nullable);
        assert!(plan.sql.contains(r#"WHERE t1."order_id" >= $1::integer) AS d1 ON d1."v1" = t0."customer_id" WHERE t0."customer_id" <= $2::integer"#));
        if let Some(old) = prior.replace(plan.sql) {
            assert_eq!(old, same.sql);
        }
    }
    check(&FILTERED.replace("@floor", "@N"), &[("@n", 4)], &[4]);
}

#[test]
fn derived_siblings_may_reuse_names_but_export_only_their_own_columns() {
    let plan = check(SIBLINGS, &[], &[1, 3, 9]);
    assert_eq!(
        blocks(&plan).blocks[0].sources,
        [BlockSource::Derived(1), BlockSource::Derived(2)]
    );
    assert!(plan.sql.contains(r#"ON d2."v0" = d1."v0""#));
    assert!(
        plan.sql
            .ends_with(r#"ORDER BY d1."v0" ASC, d2."v1" DESC NULLS LAST LIMIT 1001"#)
    );
    assert_eq!(
        plan.catalog.unwrap().dependencies,
        [(0, 401), (1, 701), (1, 702), (1, 703)]
    );
    let rpc = SIBLINGS
        .replace("OFFSET 1", "OFFSET @skip")
        .replace("NEXT 3", "NEXT @take")
        .replace(">= 9", ">= @day");
    let plan = check(&rpc, &[("@day", 9), ("@take", 3), ("@skip", 1)], &[1, 3, 9]);
    assert!(
        plan.sql
            .contains(r#"WHERE t1."delivered_day" >= $3::integer"#)
    );
    for sql in [
        SIBLINGS.replace("s.DayValue", "x.DeliveredDay"),
        SIBLINGS.replace("s.DayValue", "s.DeliveredDay"),
        SIBLINGS.replace("s.DayValue", "p.OwnerId"),
        SIBLINGS.replace("x.DeliveredDay >=", "p.K >="),
        SIBLINGS.replace("x.DeliveredDay >=", "s.DayValue >="),
        SIBLINGS.replace("x.OrderId AS OwnerId, ", ""),
        SIBLINGS.replace("x.Id AS Parcel, ", ""),
        SIBLINGS.replace("AS DayValue", "AS parcel"),
        SIBLINGS.replace("WHERE x.DeliveredDay >= 9", ""),
        SIBLINGS.replace("SELECT x.OrderId", "SELECT TOP(1) x.OrderId"),
        SIBLINGS.replace(">= 9)", ">= 9 ORDER BY x.Id)"),
        SIBLINGS.replace("LEFT JOIN", "CROSS APPLY"),
        SIBLINGS.replace("LEFT JOIN", "INNER JOIN"),
    ] {
        reject(&sql);
    }
}

const FIRST: &str = "SELECT c.Id,(SELECT TOP(1) o.Id FROM dbo.Orders o WHERE c.Id=o.CustomerId ORDER BY o.Id) AS FirstOrderId FROM dbo.Customers c WHERE c.Id<=@n ORDER BY c.Id";
const SCALARS: &str = "SELECT a.Id, (SELECT COUNT(*) FROM dbo.Shipments b WHERE b.OrderId = a.Id) AS N, (SELECT TOP(1) b.DeliveredDay FROM dbo.Shipments b WHERE a.Id = b.OrderId ORDER BY b.Id DESC) AS LatestDay FROM dbo.Orders a ORDER BY a.Id";
const LINE_QTY: &str = "SELECT a.Id, (SELECT TOP(1) d.Quantity FROM dbo.OrderLines d WHERE d.OrderId = a.Id ORDER BY d.LineNo) AS FirstQty FROM dbo.Orders a ORDER BY a.Id";

#[test]
fn scalar_first_always_nullable_and_integer_one_bound_in_projection_order() {
    for n in [0, 1, 4, 6] {
        let plan = check(FIRST, &[("@n", n)], &[1, n]);
        assert!(plan.columns[1].nullable);
        assert_eq!(plan.columns[1].name, "FirstOrderId");
        assert!(!blocks(&plan).blocks[1].outputs[0].column.nullable);
        assert_eq!(
            blocks(&plan).blocks[1].bounds,
            Some(PageBounds::Top { take: 1 })
        );
        assert!(
            plan.sql
                .contains(r#"ORDER BY t1."order_id" ASC LIMIT $1) AS "v1""#)
        );
    }
    let plan = check(LINE_QTY, &[], &[1]);
    assert_eq!(
        plan.catalog.unwrap().dependencies,
        [(0, 401), (1, 501), (1, 502), (1, 504)]
    );
    for bad in [
        LINE_QTY.replace("TOP(1)", "TOP(2)"),
        LINE_QTY.replace("TOP(1)", "TOP(1) WITH TIES"),
        LINE_QTY.replace("TOP(1)", "TOP(1) PERCENT"),
        LINE_QTY.replace("d.LineNo", "d.Quantity"),
        LINE_QTY.replace("d.LineNo", "d.OrderId"),
        LINE_QTY.replace(" ORDER BY d.LineNo", ""),
        LINE_QTY.replace("d.OrderId = a.Id", "d.ProductId = a.Id"),
        LINE_QTY.replace("d.OrderId = a.Id", "d.OrderId = a.Id OR d.Quantity>1"),
        LINE_QTY.replace("d.OrderId = a.Id", "d.OrderId = a.Id AND a.Id=d.OrderId"),
        LINE_QTY.replace("d.OrderId = a.Id", "d.OrderId = a.Id AND a.Id>0"),
        LINE_QTY.replace("d.OrderId = a.Id", "d.OrderId = 101"),
        LINE_QTY.replace("a.Id ORDER BY d.LineNo", "d.LineNo ORDER BY d.LineNo"),
        SCALARS.replace("COUNT(*)", "MAX(b.Id)"),
        SCALARS.replace("COUNT(*)", "COUNT(b.Id)"),
        SCALARS.replace("a.Id) AS N", "a.Id ORDER BY b.Id) AS N"),
    ] {
        reject(&bad);
    }
    assert!(
        compile_catalog(
            &LAB,
            &FIRST.replace("TOP(1)", "TOP(@n)"),
            &[("@n".into(), Some(1))]
        )
        .is_err()
    );
}

#[test]
fn count_and_first_are_independent_and_nullable_sort_keys_use_tsql_ordering() {
    let plan = check(SCALARS, &[], &[1]);
    let graph = blocks(&plan);
    assert_eq!(graph.tables, [40, 70, 70]);
    assert_eq!(graph.blocks[1].bounds, None);
    assert!(matches!(graph.blocks[1].role, BlockRole::Count(_)));
    assert!(matches!(graph.blocks[2].role, BlockRole::First(_)));
    assert!(plan.columns[1].nullable && plan.columns[2].nullable);
    assert!(plan.sql.contains("count(*)::integer"));
    assert_eq!(plan.sql.matches(" LIMIT ").count(), 2);
    assert_eq!(
        plan.catalog.unwrap().dependencies,
        [(0, 401), (1, 702), (2, 701), (2, 702), (2, 703)]
    );
    for (direction, expected) in [("ASC", "ASC NULLS FIRST"), ("DESC", "DESC NULLS LAST")] {
        let sql = SCALARS.replace("b.Id DESC", &format!("b.DeliveredDay {direction}, b.Id"));
        let plan = check(&sql, &[], &[1]);
        assert!(plan.sql.contains(&format!(
            r#"ORDER BY t2."delivered_day" {expected}, t2."shipment_id" ASC LIMIT $1"#
        )));
    }
    let filters = SCALARS
        .replace(
            "b.OrderId = a.Id",
            "(b.DeliveredDay>=@threshold AND b.OrderId=a.Id)",
        )
        .replace(
            "a.Id = b.OrderId",
            "a.Id=b.OrderId AND b.DeliveredDay>=@THRESHOLD AND b.Id>100",
        );
    let plan = check(&filters, &[("@threshold", 2)], &[2, 1, 100]);
    assert!(plan.sql.contains(" LIMIT $2)"));
    assert_eq!(plan.sql.matches("$1::integer").count(), 2);
}
