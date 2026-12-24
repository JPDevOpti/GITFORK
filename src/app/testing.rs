//! In-memory `Repository` for tests of everything above the git adapter.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::app::ports::{Repository, RepositoryError, Workspace};
use crate::domain::{Author, Branch, BranchKind, Commit, FileChange, Hash, Tag};

#[derive(Debug, Clone, Default)]
pub struct FakeRepository {
    pub root: PathBuf,
    pub head: Option<Hash>,
    pub commits: Vec<Commit>,
    pub branches: Vec<Branch>,
    pub tags: Vec<Tag>,
    pub changes: HashMap<Hash, Vec<FileChange>>,
    pub files: HashMap<Hash, Vec<PathBuf>>,
    pub working_changes: Vec<FileChange>,
    /// Diff text by commit and path; the working tree is the `None` commit.
    pub diffs: HashMap<(Option<Hash>, PathBuf), String>,
}

impl Repository for FakeRepository {
    fn root(&self) -> &Path {
        &self.root
    }

    fn head_commit(&self) -> Result<Option<Hash>, RepositoryError> {
        Ok(self.head.clone())
    }

    fn commits(&self, limit: usize) -> Result<Vec<Commit>, RepositoryError> {
        Ok(self.commits.iter().take(limit).cloned().collect())
    }

    fn branches(&self) -> Result<Vec<Branch>, RepositoryError> {
        Ok(self.branches.clone())
    }

    fn tags(&self) -> Result<Vec<Tag>, RepositoryError> {
        Ok(self.tags.clone())
    }

    fn changes(&self, commit: &Commit) -> Result<Vec<FileChange>, RepositoryError> {
        Ok(self.changes.get(&commit.hash).cloned().unwrap_or_default())
    }

    fn files(&self, commit: &Hash) -> Result<Vec<PathBuf>, RepositoryError> {
        Ok(self.files.get(commit).cloned().unwrap_or_default())
    }

    fn working_changes(&self) -> Result<Vec<FileChange>, RepositoryError> {
        Ok(self.working_changes.clone())
    }

    fn diff(&self, commit: Option<&Commit>, path: &Path) -> Result<String, RepositoryError> {
        let key = (commit.map(|commit| commit.hash.clone()), path.to_path_buf());
        Ok(self.diffs.get(&key).cloned().unwrap_or_default())
    }
}

/// A machine whose projects are the given repositories, found by their root.
#[derive(Debug, Default)]
pub struct FakeWorkspace {
    pub repositories: Vec<FakeRepository>,
}

impl Workspace for FakeWorkspace {
    type Repository = FakeRepository;

    fn projects(&self) -> Vec<PathBuf> {
        self.repositories
            .iter()
            .map(|repository| repository.root.clone())
            .collect()
    }

    fn open(&self, path: &Path) -> Result<FakeRepository, RepositoryError> {
        self.repositories
            .iter()
            .find(|repository| repository.root == path)
            .cloned()
            .ok_or_else(|| {
                RepositoryError::new(
                    "could not open project",
                    format!("not a git repository: {}", path.display()),
                )
            })
    }
}

pub fn hash(value: &str) -> Hash {
    Hash(value.to_owned())
}

pub fn commit(hash_value: &str, parents: &[&str], author: &str, timestamp: i64) -> Commit {
    Commit {
        hash: hash(hash_value),
        parents: parents.iter().map(|parent| hash(parent)).collect(),
        author: Author {
            name: author.to_owned(),
            email: format!("{author}@example.com"),
        },
        summary: format!("commit {hash_value}"),
        timestamp,
    }
}

pub fn local(name: &str, target: &str, is_head: bool) -> Branch {
    Branch {
        name: name.to_owned(),
        kind: BranchKind::Local,
        target: hash(target),
        is_head,
    }
}

pub fn remote(name: &str, target: &str) -> Branch {
    Branch {
        name: name.to_owned(),
        kind: BranchKind::Remote,
        target: hash(target),
        is_head: false,
    }
}

pub fn tag(name: &str, target: &str) -> Tag {
    Tag {
        name: name.to_owned(),
        target: hash(target),
    }
}

/// `main` with a release, `develop` two commits ahead and partly pushed:
///
/// ```text
/// d2  develop (HEAD), unpushed          t=500
/// d1  origin/develop                    t=400
/// m2  main, origin/main, tag v0.2.0     t=300
/// m1  tag v0.1.0                        t=200
/// m0                                    t=100
/// ```
pub fn sample_repository() -> FakeRepository {
    FakeRepository {
        root: PathBuf::from("/work/gitfork"),
        head: Some(hash("d2")),
        commits: vec![
            commit("d2", &["d1"], "jp", 500),
            commit("d1", &["m2"], "alex", 400),
            commit("m2", &["m1"], "jp", 300),
            commit("m1", &["m0"], "mar", 200),
            commit("m0", &[], "jp", 100),
        ],
        branches: vec![
            local("develop", "d2", true),
            local("main", "m2", false),
            remote("origin/develop", "d1"),
            remote("origin/main", "m2"),
        ],
        tags: vec![tag("v0.1.0", "m1"), tag("v0.2.0", "m2")],
        ..FakeRepository::default()
    }
}
