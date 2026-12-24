//! Turns a list of commits into rows of lanes and connections.
//!
//! This module is pure: it knows nothing about git processes or the terminal,
//! so the lane algorithm can be covered with table tests alone.

mod lane;
mod layout;
mod order;

pub use lane::Lane;
pub use layout::{Row, layout};
pub use order::children_first;

#[cfg(test)]
pub(crate) mod testing {
    use crate::domain::{Author, Commit, Hash};

    /// A commit whose only interesting parts are its hash and its parents.
    pub fn commit(hash: &str, parents: &[&str]) -> Commit {
        Commit {
            hash: Hash(hash.to_owned()),
            parents: parents.iter().map(|p| Hash((*p).to_owned())).collect(),
            author: Author {
                name: "jp".to_owned(),
                email: "jp@example.com".to_owned(),
            },
            summary: format!("commit {hash}"),
            timestamp: 0,
        }
    }
}
