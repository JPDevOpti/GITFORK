//! `Repository` backed by the `git` binary found on `PATH`.

use std::fmt;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::app::ports::Repository;

#[derive(Debug)]
pub enum GitError {
    /// The `git` binary could not be started.
    GitUnavailable(io::Error),
    /// The path is not inside a git working tree.
    NotARepository(PathBuf),
}

impl fmt::Display for GitError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            GitError::GitUnavailable(source) => write!(f, "could not run git: {source}"),
            GitError::NotARepository(path) => {
                write!(f, "not a git repository: {}", path.display())
            }
        }
    }
}

impl std::error::Error for GitError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            GitError::GitUnavailable(source) => Some(source),
            GitError::NotARepository(_) => None,
        }
    }
}

#[derive(Debug)]
pub struct GitCli {
    root: PathBuf,
}

impl GitCli {
    /// Opens the repository that contains `path`, which may be any directory
    /// inside the working tree.
    pub fn open(path: &Path) -> Result<Self, GitError> {
        let output = Command::new("git")
            .arg("-C")
            .arg(path)
            .args(["rev-parse", "--show-toplevel"])
            .output()
            .map_err(GitError::GitUnavailable)?;

        if !output.status.success() {
            return Err(GitError::NotARepository(path.to_path_buf()));
        }

        let root = String::from_utf8_lossy(&output.stdout)
            .trim_end()
            .to_owned();
        Ok(Self {
            root: PathBuf::from(root),
        })
    }
}

impl Repository for GitCli {
    fn root(&self) -> &Path {
        &self.root
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn init_repository(path: &Path) {
        let status = Command::new("git")
            .arg("-C")
            .arg(path)
            .args(["init", "--quiet"])
            .status()
            .expect("git must be installed to run these tests");
        assert!(status.success());
    }

    #[test]
    fn open_resolves_the_root_from_a_nested_directory() {
        let dir = tempfile::tempdir().unwrap();
        init_repository(dir.path());
        let nested = dir.path().join("src").join("deep");
        fs::create_dir_all(&nested).unwrap();

        let repository = GitCli::open(&nested).unwrap();

        assert_eq!(
            repository.root().canonicalize().unwrap(),
            dir.path().canonicalize().unwrap()
        );
    }

    #[test]
    fn open_rejects_a_directory_outside_any_repository() {
        let dir = tempfile::tempdir().unwrap();

        let error = GitCli::open(dir.path()).unwrap_err();

        assert!(matches!(&error, GitError::NotARepository(path) if path == dir.path()));
        assert_eq!(
            error.to_string(),
            format!("not a git repository: {}", dir.path().display())
        );
    }
}
