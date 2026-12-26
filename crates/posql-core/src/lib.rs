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
pub enum BindValue {
    Int(Option<i32>),
    NVarChar { units: u16, value: Option<String> },
}

impl BindValue {
    pub fn valid(&self) -> bool {
        match self {
            Self::Int(_) => true,
            Self::NVarChar { units, value } => {
                (1..=4000).contains(units)
                    && value.as_ref().is_none_or(|s| {
                        !s.contains('\0') && s.encode_utf16().count() <= usize::from(*units)
                    })
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OutputOrigin {
    Mapped { occurrence: u8, column_id: u32 },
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

/// Format 2 binds and logical dependencies, independent of physical lock order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogPlan {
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
    /// Present only for format 2. Its typed params replace the integer list.
    pub catalog: Option<Box<CatalogPlan>>,
    /// Integer-only profiles, ordered by PG bind position starting at $1.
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
