//! Small shared domain model. Protocol and database types stay in their adapters.

/// Maximum projection width shared by the compiler and the TDS encoder.
pub const MAX_COLUMNS: usize = 32;

/// Physical mappings. The Sales profile also accepts the original customer plans.
pub const MAPPING_VERSION: &str = "customers-v1";
pub const SALES_MAPPING_VERSION: &str = "sales-v2";

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum SqlProfile {
    #[default]
    CustomersV1,
    SalesV2,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    NoTable,
    Customers,
    CustomersOrders,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SessionCommand {
    Version { named: bool },
    DatabaseName { named: bool },
    SetNoCount(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Query(QueryPlan),
    Session(SessionCommand),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Int,
    NVarChar,
    Bit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    pub nullable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryPlan {
    pub mapping_version: &'static str,
    pub sql: String,
    pub source: Source,
    /// Ordered by PostgreSQL bind position, starting at $1.
    pub params: Vec<Option<i32>>,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Int(i32),
    Text(String),
    Bit(bool),
    Null,
}
