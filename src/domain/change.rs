use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChangeKind {
    Added,
    Modified,
    Deleted,
    /// In the working tree but unknown to git, and not ignored.
    Untracked,
}

/// One file touched by a commit or by the working tree, with its line counts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileChange {
    /// Path relative to the repository root.
    pub path: PathBuf,
    pub kind: ChangeKind,
    pub added_lines: u32,
    pub deleted_lines: u32,
}
