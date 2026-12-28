//! Opt-in sequential oracle for the synthetic RPC-96 lab only. Compare the
//! decoder's arguments and the compiler's PG slots without logging either.
use posql_core::{BindValue, PageBounds, QueryPlan, emit_event};
use std::sync::{
    LazyLock,
    atomic::{AtomicUsize, Ordering},
};

pub fn observe(
    id: u64,
    request: u64,
    nocount: bool,
    args: &[(String, BindValue)],
    plan: &QueryPlan,
) {
    static EXPECTED: LazyLock<Option<String>> =
        LazyLock::new(|| std::env::var("POSQL_LAB_PAGING").ok());
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let (Some(expected), Some(spec)) = (EXPECTED.as_ref(), &plan.catalog) else {
        return;
    };
    let Some(page) = &spec.page else {
        return;
    };
    let index = NEXT.fetch_add(1, Ordering::Relaxed);
    let matched = expected
        .lines()
        .nth(index)
        .is_some_and(|line| matches_line(line, args, &spec.params));
    let (skip, take) = match page.bounds {
        PageBounds::Top { take } => (0, take),
        PageBounds::OffsetFetch { skip, take } => (skip, take),
    };
    emit_event(format_args!(
        "session={id} request={request} profile=paging index={index} matched={matched} nocount={nocount} slots={} skip={skip} take={take}",
        spec.params.len()
    ));
}

// One exact line per RPC. Neither side is sorted, deduplicated or inferred
// from values. The expected order of PG slots can differ from wire order.
fn matches_line(line: &str, args: &[(String, BindValue)], slots: &[BindValue]) -> bool {
    let Some((rpc, pg)) = line.split_once('|') else {
        return false;
    };
    let mut names = rpc.split_ascii_whitespace();
    let mut values = pg.split_ascii_whitespace();
    args.iter().all(|(name, value)| {
        names
            .next()
            .and_then(|s| s.split_once('='))
            .is_some_and(|(n, v)| n == name && same(value, Some(v)))
    }) && names.next().is_none()
        && slots.iter().all(|v| same(v, values.next()))
        && values.next().is_none()
}

fn same(value: &BindValue, expected: Option<&str>) -> bool {
    matches!(value, BindValue::Int(Some(i)) if Some(*i) == expected.and_then(|s| s.parse().ok()))
}

#[test]
fn compare_each_wire_name_and_slot_even_when_values_match() {
    let int = |n| BindValue::Int(Some(n));
    let args = [
        ("@n".into(), int(3)),
        ("@skip".into(), int(3)),
        ("@take".into(), int(1)),
    ];
    let pg = [int(1), int(3), int(3), int(1)];
    assert!(matches_line("@n=3 @skip=3 @take=1|1 3 3 1", &args, &pg));
    for bad in [
        "@skip=3 @n=3 @take=1|1 3 3 1",
        "@n=3 @skip=4 @take=1|1 3 3 1",
        "@n=3 @skip=3 @take=1|1 3 1",
        "@n=3 @skip=3 @take=1|1 1 3 3",
        "@n=3 @skip=3 @take=1 @x=0|1 3 3 1",
    ] {
        assert!(!matches_line(bad, &args, &pg));
    }
}
