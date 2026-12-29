//! The evidence-first genealogy model.
//!
//! Everything here is pure: no files, no database, no clock. The same code runs in the engine and,
//! compiled to WebAssembly, in the web UI, so both always agree on what a date or a conflict means.

pub mod access;
pub mod change;
pub mod check;
pub mod cite;
pub mod date;
pub mod geo;
pub mod id;
pub mod journey;
mod living;
pub mod mention;
pub mod model;
pub mod name;
pub mod paging;
pub mod project;
pub mod reading;
pub mod region;

pub use access::{FAMILY, PUBLIC, Viewer};
pub use change::{Actor, ActorKind, Change, ChangeError, ChangeSet, Op};
pub use check::{Finding, Severity};
pub use date::HistoricalDate;
pub use id::{Id, Kind};
pub use living::LIFETIME;
pub use model::Entity;
pub use project::Project;
pub use region::Region;
