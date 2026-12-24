//! Turns a list of commits into rows of lanes and connections.
//!
//! This module is pure: it knows nothing about git processes or the terminal,
//! so the lane algorithm can be covered with table tests alone.

mod lane;
mod layout;

pub use lane::Lane;
pub use layout::{Connection, Row};
