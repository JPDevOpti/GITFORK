use super::Hash;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BranchKind {
    Local,
    Remote,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Branch {
    /// Short name: `develop` for a local branch, `origin/develop` for a remote one.
    pub name: String,
    pub kind: BranchKind,
    pub target: Hash,
    /// True for the branch that is currently checked out.
    pub is_head: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    pub name: String,
    pub target: Hash,
}
