use super::Lane;
use crate::domain::Hash;

/// A line leaving a commit towards one of its parents.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Connection {
    pub from: Lane,
    pub to: Lane,
}

/// One line of the graph: a commit, the lane it sits on, and its connections.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub commit: Hash,
    pub lane: Lane,
    pub connections: Vec<Connection>,
}
