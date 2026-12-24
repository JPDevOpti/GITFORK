//! `Repository` backed by gitoxide, which reads the repository in process
//! without starting `git`.

mod log;
mod refs;
#[cfg(test)]
mod testing;

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::app::ports::{Repository, RepositoryError};
use crate::domain::{Branch, Commit, Tag};

#[derive(Debug)]
pub enum GitError {
    /// The path is not inside a git repository.
    NotARepository(PathBuf),
    /// The repository is bare, so there are no files to show.
    NoWorkingTree(PathBuf),
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitError::NotARepository(path) => {
                write!(f, "not a git repository: {}", path.display())
            }
            GitError::NoWorkingTree(path) => {
                write!(f, "repository has no working tree: {}", path.display())
            }
        }
    }
}

impl Error for GitError {}

pub struct GitRepository {
    repo: gix::Repository,
    root: PathBuf,
}

impl GitRepository {
    /// Opens the repository that contains `path`, which may be any directory
    /// inside the working tree.
    pub fn open(path: &Path) -> Result<Self, GitError> {
        let repo = gix::discover(path).map_err(|_| GitError::NotARepository(path.to_path_buf()))?;
        let workdir = repo
            .workdir()
            .ok_or_else(|| GitError::NoWorkingTree(path.to_path_buf()))?;
        let root = workdir
            .canonicalize()
            .unwrap_or_else(|_| workdir.to_path_buf());

        Ok(Self { repo, root })
    }
}

impl fmt::Debug for GitRepository {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GitRepository")
            .field("root", &self.root)
            .finish_non_exhaustive()
    }
}

impl Repository for GitRepository {
    fn root(&self) -> &Path {
        &self.root
    }

    fn commits(&self, limit: usize) -> Result<Vec<Commit>, RepositoryError> {
        log::commits(&self.repo, limit)
    }

    fn branches(&self) -> Result<Vec<Branch>, RepositoryError> {
        refs::branches(&self.repo)
    }

    fn tags(&self) -> Result<Vec<Tag>, RepositoryError> {
        refs::tags(&self.repo)
    }
}

#[cfg(test)]
mod tests {
    use super::testing::TestRepo;
    use super::*;
    use std::fs;

    #[test]
    fn open_resolves_the_root_from_a_nested_directory() {
        let fixture = TestRepo::new();
        let nested = fixture.path().join("src").join("deep");
        fs::create_dir_all(&nested).unwrap();

        let repository = GitRepository::open(&nested).unwrap();

        assert_eq!(repository.root(), fixture.path().canonicalize().unwrap());
    }

    #[test]
    fn open_rejects_a_directory_outside_any_repository() {
        let dir = tempfile::tempdir().unwrap();

        let error = GitRepository::open(dir.path()).unwrap_err();

        assert!(matches!(&error, GitError::NotARepository(path) if path == dir.path()));
        assert_eq!(
            error.to_string(),
            format!("not a git repository: {}", dir.path().display())
        );
    }

    #[test]
    fn open_rejects_a_bare_repository() {
        let dir = tempfile::tempdir().unwrap();
        TestRepo::git_in(dir.path(), &["init", "--quiet", "--bare"]);

        let error = GitRepository::open(dir.path()).unwrap_err();

        assert!(matches!(&error, GitError::NoWorkingTree(path) if path == dir.path()));
    }
}
