//! Terminal interface built on Ratatui.
//!
//! `app` holds state and reacts to actions; everything under `panels` is a
//! pure function that draws one region of the screen.

pub mod app;
pub mod cursor;
pub mod details;
pub mod diff;
pub mod keymap;
pub mod layout;
pub mod panels;
pub mod picker;
pub mod search;
pub mod theme;

pub use app::App;
