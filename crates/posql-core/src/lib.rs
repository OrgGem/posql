//! Small shared domain model. Protocol and database types stay in their adapters.

/// Maximum projection width shared by the compiler and the TDS encoder.
pub const MAX_COLUMNS: usize = 32;

/// Physical mappings. The Sales profile also accepts the original customer plans.
pub const MAPPING_VERSION: &str = "customers-v1";
pub const SALES_MAPPING_VERSION: &str = "sales-v2";
pub const CATALOG_MAPPING_VERSION: &str = "catalog-v1";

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
    Catalog { table_id: u32, digest: [u8; 32] },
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

mod blocks;
pub use blocks::*;
mod int_list;
pub use int_list::{MAX_INT_LIST, int_list};
mod read;
pub use read::*;
mod paging;
pub use paging::{PageBounds, PageDomain, PageOrder, PageSpec};
mod scoped;
pub use scoped::*;
mod relational;
pub use relational::{JoinKind, RelationJoin, RelationPlan, SetOp};
mod types;
pub use types::{BindValue, ComputeOp, Kind, TypeSpec, TypedValue, Value};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub kind: Kind,
    pub nullable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OutputOrigin {
    /// Format 8 final output identified by position, even for repeated labels.
    Block {
        ordinal: u8,
    },
    /// Format 5 root output ordinal, interpreted through ScopedPlan.
    Scoped {
        ordinal: u8,
    },
    Computed {
        op: ComputeOp,
        kind: Kind,
        nullable: bool,
        columns: Vec<(u8, u32)>,
        /// One-based positions in the plan's typed parameter list.
        slots: Vec<usize>,
    },
    Mapped {
        occurrence: u8,
        column_id: u32,
    },
    CountStar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CatalogJoin {
    /// The right table. The left table is identified by Source::Catalog.
    pub table_id: u32,
    pub from_column: u32,
    pub to_column: u32,
    pub left: bool,
}

/// Format 2–9 binds and logical dependencies, independent of physical lock order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPlan {
    pub blocks: Option<BlockPlan>,
    /// Format 7 and later typed expressions only. Old paths always leave this absent.
    pub read: Option<ReadProof>,
    /// Format 6 and later. Applies to the ordered root after relational operations.
    pub page: Option<PageSpec>,
    pub scoped: Option<ScopedPlan>,
    /// Present only for format 4–9 relational queries, mutually exclusive with join.
    pub relation: Option<RelationPlan>,
    /// Formats 3–9 collect every referenced (table occurrence, column ID).
    pub dependencies: Vec<(u8, u32)>,
    pub epoch: u64,
    pub join: Option<CatalogJoin>,
    pub params: Vec<BindValue>,
    pub outputs: Vec<OutputOrigin>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QueryPlan {
    pub mapping_version: &'static str,
    pub sql: String,
    pub source: Source,
    /// Present only for formats 2–9. Its typed params replace the integer list.
    pub catalog: Option<Box<CatalogPlan>>,
    /// Integer-only profiles, ordered by PG bind position starting at $1.
    pub params: Vec<Option<i32>>,
    pub columns: Vec<Column>,
}

/// Maximum rows delivered to a client in one response.
pub const MAX_ROWS: usize = 1_000;

/// Adapters only send sanitized events to the optional process-wide sink.
/// The sink must consume the borrowed arguments immediately, without waiting.
pub type EventSink = fn(std::fmt::Arguments<'_>);
static EVENT_SINK: std::sync::OnceLock<EventSink> = std::sync::OnceLock::new();

pub fn install_event_sink(sink: EventSink) -> Result<(), EventSink> {
    EVENT_SINK.set(sink)
}

pub fn emit_event(event: std::fmt::Arguments<'_>) {
    if let Some(sink) = EVENT_SINK.get() {
        sink(event);
    }
}
