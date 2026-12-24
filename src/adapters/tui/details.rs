use crate::app::ports::Repository;
use crate::app::project_tree;
use crate::domain::{Commit, FileChange, TreeEntry};

/// What the side panels show about the selected commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Details {
    /// Position of the commit in the snapshot these details belong to.
    pub commit: usize,
    pub changes: Vec<FileChange>,
    pub tree: Vec<TreeEntry>,
    /// Set when the repository could not be read; the lists are then empty.
    pub error: Option<String>,
}

impl Details {
    pub fn load(repository: &impl Repository, position: usize, commit: &Commit) -> Self {
        let loaded = repository
            .changes(commit)
            .and_then(|changes| Ok((repository.files(&commit.hash)?, changes)));

        match loaded {
            Ok((files, changes)) => Self {
                commit: position,
                tree: project_tree(&files, &changes),
                changes,
                error: None,
            },
            Err(error) => Self {
                commit: position,
                changes: Vec::new(),
                tree: Vec::new(),
                error: Some(error.to_string()),
            },
        }
    }
}
