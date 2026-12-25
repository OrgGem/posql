//! Synthetic inputs from Load.cs, Pages.cs and Sales.cs. Compiled only by
//! tests and the offline compiler_sql example, never by the gateway.
use posql_core::SqlProfile::{self, CustomersV1, SalesV2};

pub(crate) const SMALL: &str = "SELECT 1 AS [Value]";
pub(crate) const CUSTOMERS: &str = "SELECT [Id], [Name] FROM dbo.Customers ORDER BY [Id]";
pub(crate) const FIRST: &str = "SELECT TOP (@take) Id, Name FROM dbo.Customers ORDER BY Id ASC";
pub(crate) const NEXT: &str =
    "SELECT TOP (@take) Id, Name FROM dbo.Customers WHERE Id > @last ORDER BY Id ASC";
pub(crate) const J1: &str = "SELECT TOP (@take) o.Id AS OrderId, c.Id AS CustomerId, c.Name AS Name, \
    ISNULL(c.SortKey, 0) AS RankKey, o.Paid AS Paid \
    FROM dbo.Customers AS c INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId ORDER BY o.Id ASC";
pub(crate) const K1: &str = "SELECT COUNT(*) AS Total FROM dbo.Customers AS c \
    INNER JOIN dbo.Orders AS o ON c.Id = o.CustomerId";

pub(crate) fn j2() -> String {
    J1.replace("ORDER BY", "WHERE o.Id > @after ORDER BY")
}

pub(crate) fn for_each_sample(
    mut emit: impl FnMut(&str, SqlProfile, &str, &[(String, Option<i32>)]),
) {
    // Distinct values identify the input bound to each PostgreSQL position.
    // As in the client, later pages declare the cursor before the page size.
    let take = ("@take".into(), Some(1000));
    let first = std::slice::from_ref(&take);
    let next = [("@last".into(), Some(2000)), take.clone()];
    emit("small", CustomersV1, SMALL, &[]);
    emit("large", CustomersV1, CUSTOMERS, &[]);
    emit("first", CustomersV1, FIRST, first);
    emit("next", CustomersV1, NEXT, &next);
    let take = ("@take".into(), Some(256));
    let first = std::slice::from_ref(&take);
    let next = [("@last".into(), Some(512)), take.clone()];
    let after = ("@after".into(), Some(512));
    emit("compat_first", SalesV2, FIRST, first);
    emit("compat_next", SalesV2, NEXT, &next);
    emit("K1", SalesV2, K1, &[]);
    emit(
        "K2",
        SalesV2,
        &format!("{K1} WHERE o.Id > @after"),
        std::slice::from_ref(&after),
    );
    emit("J1", SalesV2, J1, first);
    emit("J2", SalesV2, &j2(), &[after, take]);
}
