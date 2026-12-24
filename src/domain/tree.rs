use super::ChangeKind;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeEntryKind {
    Directory { children: Vec<TreeEntry> },
    File { change: Option<ChangeKind> },
}

/// A node of the project file tree shown in the explorer panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeEntry {
    pub name: String,
    pub kind: TreeEntryKind,
}
