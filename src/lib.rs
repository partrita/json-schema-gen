//! json-schema-gen — infer JSON Schema (Draft 2020-12), Python TypedDict and
//! dataclass stubs from JSON/JSONL samples, pure Rust.

pub mod cli;
pub mod helptext;
pub mod ident_table;
pub mod infer;
pub mod json;
pub mod loader;
pub mod printable_table;
pub mod pyfmt;
pub mod pygen;
pub mod pytext;

/// Crate version (kept in sync with `Cargo.toml`).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
/// CLI tool name used in help, reports and error messages.
pub const TOOL_NAME: &str = "json-schema-gen";
