//! Use cases and the ports they need from the outside world.

mod age;
pub mod ports;
mod snapshot;
#[cfg(test)]
pub(crate) mod testing;

pub use age::age;
pub use snapshot::{Current, Label, LabelKind, LastPush, Snapshot, Version, Versions};
