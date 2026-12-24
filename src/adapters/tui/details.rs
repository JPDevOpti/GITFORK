use std::path::PathBuf;

use crate::app::ports::{Repository, RepositoryError};
use crate::app::project_tree;
use crate::domain::{Commit, FileChange, Hash, TreeEntry};

/// What the side panels show about the selected row of the graph: a commit,
/// or the working tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Details {
    /// Row of the graph these details belong to.
    pub row: usize,
    pub changes: Vec<FileChange>,
    pub tree: Vec<TreeEntry>,
    /// Set when the repository could not be read; the lists are then empty.
    pub error: Option<String>,
}

impl Details {
    /// The files `commit` changed, on the tree of that commit.
    pub fn load(repository: &impl Repository, row: usize, commit: &Commit) -> Self {
        let loaded = repository
            .changes(commit)
            .and_then(|changes| Ok((repository.files(&commit.hash)?, changes)));
        Self::of(row, loaded)
    }

    /// The uncommitted `changes`, on the tree of `head`, the checked-out
    /// commit. Files git does not know yet are added to that tree.
    pub fn working(
        repository: &impl Repository,
        row: usize,
        head: Option<&Hash>,
        changes: &[FileChange],
    ) -> Self {
        let files = head.map_or_else(|| Ok(Vec::new()), |head| repository.files(head));
        Self::of(row, files.map(|files| (files, changes.to_vec())))
    }

    fn of(row: usize, loaded: Result<(Vec<PathBuf>, Vec<FileChange>), RepositoryError>) -> Self {
        match loaded {
            Ok((files, changes)) => Self {
                row,
                tree: project_tree(&files, &changes),
                changes,
                error: None,
            },
            Err(error) => Self {
                row,
                changes: Vec::new(),
                tree: Vec::new(),
                error: Some(error.to_string()),
            },
        }
    }
}
