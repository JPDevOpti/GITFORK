use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::domain::{Branch, Commit, FileChange, Hash, Tag};

/// What the application needs from a git repository.
///
/// The TUI only ever talks to this trait, so it can be tested with a fake
/// repository and the real implementation can be swapped without touching it.
pub trait Repository {
    /// Absolute path of the working tree root.
    fn root(&self) -> &Path;

    /// Commit that is checked out, or `None` in a repository without commits.
    fn head_commit(&self) -> Result<Option<Hash>, RepositoryError>;

    /// Up to `limit` commits reachable from any branch, any tag or `HEAD`,
    /// newest commit date first and without duplicates.
    ///
    /// The order follows commit dates, so a clock-skewed parent can appear
    /// before its child; callers that need children first must sort.
    fn commits(&self, limit: usize) -> Result<Vec<Commit>, RepositoryError>;

    /// Local branches followed by remote ones, each group sorted by name.
    fn branches(&self) -> Result<Vec<Branch>, RepositoryError>;

    /// Tags that point at a commit, sorted by name. Annotated tags report the
    /// commit they were made on, not the tag object.
    fn tags(&self) -> Result<Vec<Tag>, RepositoryError>;

    /// Files `commit` changed compared with its first parent, sorted by path.
    /// A commit without parents reports every file as added.
    fn changes(&self, commit: &Commit) -> Result<Vec<FileChange>, RepositoryError>;

    /// Every file tracked at `commit`, relative to the root and sorted.
    fn files(&self, commit: &Hash) -> Result<Vec<PathBuf>, RepositoryError>;

    /// Files whose working tree or index state differs from `HEAD`, plus the
    /// untracked ones that are not ignored, one entry per path and sorted by
    /// path. Empty when the working tree is clean.
    ///
    /// Line counts are measured against `HEAD`; untracked and binary files
    /// report none. A rename is a deletion plus an addition. Without commits,
    /// every staged file is an addition.
    fn working_changes(&self) -> Result<Vec<FileChange>, RepositoryError>;

    /// Unified diff of the file at `path`, relative to the root, as plain
    /// text. Empty when the file did not change.
    ///
    /// `Some(commit)` compares the commit with its first parent, as `changes`
    /// does. `None` compares the working tree with `HEAD`, and shows an
    /// untracked file as added in full.
    fn diff(&self, commit: Option<&Commit>, path: &Path) -> Result<String, RepositoryError>;
}

/// The git projects of this machine and the way to open one.
pub trait Workspace {
    type Repository: Repository;

    /// Root of every git project found, most recently modified first.
    fn projects(&self) -> Vec<PathBuf>;

    fn open(&self, path: &Path) -> Result<Self::Repository, RepositoryError>;
}

/// A repository could not be read. `context` says what was being attempted.
#[derive(Debug)]
pub struct RepositoryError {
    context: &'static str,
    source: Box<dyn Error + Send + Sync>,
}

impl RepositoryError {
    pub fn new(context: &'static str, source: impl Into<Box<dyn Error + Send + Sync>>) -> Self {
        Self {
            context,
            source: source.into(),
        }
    }
}

impl fmt::Display for RepositoryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.context, self.source)
    }
}

impl Error for RepositoryError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        Some(self.source.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io;

    #[test]
    fn error_message_joins_the_context_and_the_cause() {
        let error = RepositoryError::new("could not list branches", io::Error::other("disk gone"));

        assert_eq!(error.to_string(), "could not list branches: disk gone");
        assert_eq!(error.source().unwrap().to_string(), "disk gone");
    }
}
