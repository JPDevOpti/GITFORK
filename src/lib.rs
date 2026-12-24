//! gitfork: a terminal UI that maps a git repository as a branch graph.
//!
//! Dependencies point inwards: `adapters` depend on `app`, `app` depends on
//! `domain` and `graph`, and those two depend on nothing outside the crate.

pub mod adapters;
pub mod app;
pub mod domain;
pub mod graph;
