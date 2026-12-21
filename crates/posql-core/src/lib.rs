//! Small shared domain model. Protocol and database types stay in their adapters.

/// Maximum projection width shared by the compiler and the TDS encoder.
pub const MAX_COLUMNS: usize = 32;

/// Version of the mapping carried by every plan.
pub const MAPPING_VERSION: &str = "customers-v1";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Int,
    NVarChar,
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
    pub reads_customers: bool,
    /// Ordered by PostgreSQL bind position, starting at $1.
    pub params: Vec<Option<i32>>,
    pub columns: Vec<Column>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Int(i32),
    Text(String),
    Null,
}
