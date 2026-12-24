//! `Repository` backed by gitoxide, which reads the repository in process
//! without starting `git`.

mod inspect;
mod log;
mod refs;
#[cfg(test)]
mod testing;
mod workspace;

use std::error::Error;
use std::fmt;
use std::path::{Path, PathBuf};

use crate::app::ports::{Repository, RepositoryError};
use crate::domain::{Branch, Commit, FileChange, Hash, Tag};

pub use workspace::GitWorkspace;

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

    fn head_commit(&self) -> Result<Option<Hash>, RepositoryError> {
        // A repository without commits has a HEAD that resolves to nothing.
        let head = self.repo.head_commit().ok();
        Ok(head.map(|commit| Hash(commit.id.to_string())))
    }

    fn changes(&self, commit: &Commit) -> Result<Vec<FileChange>, RepositoryError> {
        inspect::changes(&self.root, commit)
    }

    fn files(&self, commit: &Hash) -> Result<Vec<PathBuf>, RepositoryError> {
        inspect::files(&self.root, commit)
    }

    fn working_changes(&self) -> Result<Vec<FileChange>, RepositoryError> {
        inspect::working_changes(&self.root, self.head_commit()?.as_ref())
    }

    fn diff(&self, commit: Option<&Commit>, path: &Path) -> Result<String, RepositoryError> {
        match commit {
            Some(commit) => inspect::commit_diff(&self.root, commit, path),
            None => inspect::working_diff(&self.root, self.head_commit()?.as_ref(), path),
        }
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
    fn head_commit_is_the_checked_out_commit_even_when_detached() {
        let mut fixture = TestRepo::new();
        let first = fixture.commit("first");
        let second = fixture.commit("second");

        let on_branch = GitRepository::open(fixture.path()).unwrap();
        assert_eq!(on_branch.head_commit().unwrap(), Some(Hash(second)));

        fixture.git(&["switch", "--quiet", "--detach", &first]);
        let detached = GitRepository::open(fixture.path()).unwrap();
        assert_eq!(detached.head_commit().unwrap(), Some(Hash(first)));
    }

    #[test]
    fn head_commit_is_none_in_a_repository_without_commits() {
        let fixture = TestRepo::new();

        let repository = GitRepository::open(fixture.path()).unwrap();

        assert_eq!(repository.head_commit().unwrap(), None);
    }

    #[test]
    fn open_rejects_a_bare_repository() {
        let dir = tempfile::tempdir().unwrap();
        TestRepo::git_in(dir.path(), &["init", "--quiet", "--bare"]);

        let error = GitRepository::open(dir.path()).unwrap_err();

        assert!(matches!(&error, GitError::NoWorkingTree(path) if path == dir.path()));
    }
}
