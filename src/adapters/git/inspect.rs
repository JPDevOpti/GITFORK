//! Details of a single commit, asked to the `git` binary.
//!
//! These run once per selected commit, so a process each is affordable, and
//! git already computes line counts the way users expect to see them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::app::ports::RepositoryError;
use crate::domain::{ChangeKind, Commit, FileChange, Hash};

/// Object id of the tree with no files, which every repository knows.
const EMPTY_TREE: &str = "4b825dc642cb6eb9a060e54bf8d69288fbee4904";

pub(super) fn changes(root: &Path, commit: &Commit) -> Result<Vec<FileChange>, RepositoryError> {
    let base = commit
        .parents
        .first()
        .map_or(EMPTY_TREE, |parent| parent.0.as_str());
    let output = git(
        root,
        &[
            "diff-tree",
            "-r",
            "-z",
            "--no-renames",
            "--raw",
            "--numstat",
            base,
            &commit.hash.0,
        ],
        "could not list changed files",
    )?;
    Ok(parse_changes(&output))
}

pub(super) fn files(root: &Path, commit: &Hash) -> Result<Vec<PathBuf>, RepositoryError> {
    let output = git(
        root,
        &["ls-tree", "-r", "-z", "--name-only", &commit.0],
        "could not list files",
    )?;
    let mut paths: Vec<PathBuf> = output
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(PathBuf::from)
        .collect();
    paths.sort();
    Ok(paths)
}

/// Reads `git diff-tree -z --raw --numstat`: first one `:modes ids STATUS`
/// record per file followed by its path, then one `added<TAB>deleted<TAB>path`
/// record per file. Every field ends with a NUL byte.
fn parse_changes(output: &str) -> Vec<FileChange> {
    let mut changes: BTreeMap<PathBuf, FileChange> = BTreeMap::new();
    let mut fields = output.split('\0');

    while let Some(field) = fields.next() {
        if field.starts_with(':') {
            let Some(path) = fields.next() else { break };
            let kind = match field.chars().last() {
                Some('A') => ChangeKind::Added,
                Some('D') => ChangeKind::Deleted,
                _ => ChangeKind::Modified,
            };
            changes.insert(
                PathBuf::from(path),
                FileChange {
                    path: PathBuf::from(path),
                    kind,
                    added_lines: 0,
                    deleted_lines: 0,
                },
            );
        } else if let [added, deleted, path] = field.splitn(3, '\t').collect::<Vec<_>>()[..]
            && let Some(change) = changes.get_mut(Path::new(path))
        {
            // Binary files report "-" for both counts; they stay at zero.
            change.added_lines = added.parse().unwrap_or(0);
            change.deleted_lines = deleted.parse().unwrap_or(0);
        }
    }

    changes.into_values().collect()
}

fn git(root: &Path, args: &[&str], context: &'static str) -> Result<String, RepositoryError> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        // Reading must never take a lock another git process is waiting on.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|error| RepositoryError::new(context, error))?;

    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
        return Err(RepositoryError::new(context, message));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use crate::adapters::git::GitRepository;
    use crate::adapters::git::testing::TestRepo;
    use crate::app::ports::Repository;
    use crate::domain::{ChangeKind, Commit, FileChange, Hash};

    fn change(path: &str, kind: ChangeKind, added_lines: u32, deleted_lines: u32) -> FileChange {
        FileChange {
            path: PathBuf::from(path),
            kind,
            added_lines,
            deleted_lines,
        }
    }

    fn find(repository: &GitRepository, hash: &str) -> Commit {
        let commits = repository.commits(100).unwrap();
        commits
            .into_iter()
            .find(|commit| commit.hash.0 == hash)
            .unwrap()
    }

    #[test]
    fn first_commit_reports_every_file_as_added() {
        let mut fixture = TestRepo::new();
        fixture.write("README.md", "one\ntwo\n");
        fixture.write("src/main.rs", "fn main() {}\n");
        let first = fixture.commit_all("first");
        let repository = GitRepository::open(fixture.path()).unwrap();

        let changes = repository.changes(&find(&repository, &first)).unwrap();

        assert_eq!(
            changes,
            [
                change("README.md", ChangeKind::Added, 2, 0),
                change("src/main.rs", ChangeKind::Added, 1, 0),
            ]
        );
    }

    #[test]
    fn later_commit_reports_added_modified_and_deleted_files_with_line_counts() {
        let mut fixture = TestRepo::new();
        fixture.write("README.md", "one\ntwo\n");
        fixture.write("src/old.rs", "gone\n");
        fixture.commit_all("first");
        fixture.write("README.md", "one\n2\nthree\n");
        fixture.remove("src/old.rs");
        fixture.write("src/new file.rs", "a\nb\nc\n");
        let second = fixture.commit_all("second");
        let repository = GitRepository::open(fixture.path()).unwrap();

        let changes = repository.changes(&find(&repository, &second)).unwrap();

        assert_eq!(
            changes,
            [
                change("README.md", ChangeKind::Modified, 2, 1),
                change("src/new file.rs", ChangeKind::Added, 3, 0),
                change("src/old.rs", ChangeKind::Deleted, 0, 1),
            ]
        );
    }

    #[test]
    fn merge_commit_is_compared_with_its_first_parent() {
        let mut fixture = TestRepo::new();
        fixture.write("base.txt", "base\n");
        fixture.commit_all("base");
        fixture.git(&["switch", "--quiet", "-c", "feature"]);
        fixture.write("feature.txt", "feature\n");
        fixture.commit_all("feature work");
        fixture.git(&["switch", "--quiet", "main"]);
        fixture.write("main.txt", "main\n");
        fixture.commit_all("main work");
        fixture.git(&[
            "merge",
            "--quiet",
            "--no-ff",
            "-m",
            "Merge feature",
            "feature",
        ]);
        let merge = fixture.git(&["rev-parse", "HEAD"]);
        let repository = GitRepository::open(fixture.path()).unwrap();

        let changes = repository.changes(&find(&repository, &merge)).unwrap();

        assert_eq!(changes, [change("feature.txt", ChangeKind::Added, 1, 0)]);
    }

    #[test]
    fn files_list_what_is_tracked_at_that_commit() {
        let mut fixture = TestRepo::new();
        fixture.write("b.txt", "b\n");
        fixture.write("dir/a.txt", "a\n");
        let first = fixture.commit_all("first");
        fixture.remove("b.txt");
        fixture.write("c.txt", "c\n");
        let second = fixture.commit_all("second");
        let repository = GitRepository::open(fixture.path()).unwrap();

        let paths = |hash: String| repository.files(&Hash(hash)).unwrap();

        assert_eq!(
            paths(first),
            [PathBuf::from("b.txt"), PathBuf::from("dir/a.txt")]
        );
        assert_eq!(
            paths(second),
            [PathBuf::from("c.txt"), PathBuf::from("dir/a.txt")]
        );
    }

    #[test]
    fn unknown_commit_is_an_error() {
        let mut fixture = TestRepo::new();
        fixture.commit("only");
        let repository = GitRepository::open(fixture.path()).unwrap();

        let error = repository
            .files(&Hash("0123456789012345678901234567890123456789".to_owned()))
            .unwrap_err();

        assert!(
            error.to_string().starts_with("could not list files: "),
            "{error}"
        );
    }
}
