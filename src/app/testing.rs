//! In-memory `Repository` for tests of everything above the git adapter.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::app::ports::{Repository, RepositoryError};
use crate::domain::{Author, Branch, BranchKind, Commit, FileChange, Hash, Tag};

#[derive(Debug, Default)]
pub struct FakeRepository {
    pub head: Option<Hash>,
    pub commits: Vec<Commit>,
    pub branches: Vec<Branch>,
    pub tags: Vec<Tag>,
    pub changes: HashMap<Hash, Vec<FileChange>>,
    pub files: HashMap<Hash, Vec<PathBuf>>,
}

impl Repository for FakeRepository {
    fn root(&self) -> &Path {
        Path::new("/work/gitfork")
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
