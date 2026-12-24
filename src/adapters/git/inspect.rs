//! Details of a single commit or of the working tree, asked to the `git`
//! binary.
//!
//! These run once per selected commit, so a process each is affordable, and
//! git already computes line counts the way users expect to see them.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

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

/// Compares the working tree with `head`, or with the empty tree while the
/// repository has no commits, so that everything staged counts as added.
///
/// Only `git status` and plumbing are used: `git diff` saves the index after
/// looking at files whose timestamp changed, and a viewer must not write.
pub(super) fn working_changes(
    root: &Path,
    head: Option<&Hash>,
) -> Result<Vec<FileChange>, RepositoryError> {
    const CONTEXT: &str = "could not read the working tree";
    let status = git(
        root,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
        ],
        CONTEXT,
    )?;
    let counts = git(
        root,
        &[
            "diff-index",
            "-z",
            "--no-renames",
            "--numstat",
            base_of(head),
            "--",
        ],
        CONTEXT,
    )?;

    let mut changes = BTreeMap::new();
    // Each record is two status letters, a space and the path.
    for record in status.split('\0') {
        let mut letters = record.chars();
        let (Some(index), Some(tree), Some(path)) =
            (letters.next(), letters.next(), record.get(3..))
        else {
            continue;
        };
        // A file removed from the index but left on disk is listed twice,
        // deleted and then untracked. One entry per path: the first one,
        // which is what a commit would record.
        changes
            .entry(PathBuf::from(path))
            .or_insert_with(|| FileChange {
                path: PathBuf::from(path),
                kind: status_kind(index, tree),
                added_lines: 0,
                deleted_lines: 0,
            });
    }
    for field in counts.split('\0') {
        count_lines(&mut changes, field);
    }
    Ok(changes.into_values().collect())
}

/// Kind of change from the letters `git status` gives for the index and for
/// the working tree.
fn status_kind(index: char, tree: char) -> ChangeKind {
    match (index, tree) {
        ('?', '?') => ChangeKind::Untracked,
        ('A', _) | (_, 'A') => ChangeKind::Added,
        ('D', _) | (_, 'D') => ChangeKind::Deleted,
        _ => ChangeKind::Modified,
    }
}

pub(super) fn commit_diff(
    root: &Path,
    commit: &Commit,
    path: &Path,
) -> Result<String, RepositoryError> {
    let base = commit
        .parents
        .first()
        .map_or(EMPTY_TREE, |parent| parent.0.as_str());
    let path = path.to_string_lossy();
    let mut args = vec!["--literal-pathspecs", "diff-tree"];
    args.extend(PATCH);
    args.extend([base, &commit.hash.0, "--", &path]);
    git(root, &args, DIFF_CONTEXT)
}

/// Diff of `path` between the working tree and `head`; see `working_changes`
/// for a repository without commits.
pub(super) fn working_diff(
    root: &Path,
    head: Option<&Hash>,
    path: &Path,
) -> Result<String, RepositoryError> {
    let name = path.to_string_lossy();
    let mut args = vec!["--literal-pathspecs", "diff-index"];
    args.extend(PATCH);
    args.extend([base_of(head), "--", &name]);
    let tracked = git(root, &args, DIFF_CONTEXT)?;
    if !tracked.is_empty() {
        return Ok(tracked);
    }

    let untracked = git(
        root,
        &[
            "--literal-pathspecs",
            "ls-files",
            "-z",
            "--others",
            "--exclude-standard",
            "--",
            &name,
        ],
        DIFF_CONTEXT,
    )?;
    // A directory lists the files under it, which are not `path` itself.
    if !untracked.split('\0').any(|file| Path::new(file) == path) {
        return Ok(String::new());
    }

    // git knows nothing about the file, so it is compared with no file at all.
    let mut args = vec!["diff", "--no-index", "--no-textconv"];
    args.extend(PATCH);
    args.extend(["--", "/dev/null", &name]);
    let output = run(root, &args, DIFF_CONTEXT)?;
    // With `--no-index`, finding differences ends with status 1.
    match output.status.code() {
        Some(0 | 1) => Ok(String::from_utf8_lossy(&output.stdout).into_owned()),
        _ => Err(failure(DIFF_CONTEXT, &output)),
    }
}

const DIFF_CONTEXT: &str = "could not read the diff";

/// A patch as plain text whatever the user configured: no colors, no external
/// diff program, no rename pairing and the usual `a/` and `b/` prefixes.
const PATCH: [&str; 6] = [
    "-p",
    "--no-color",
    "--no-ext-diff",
    "--no-renames",
    "--src-prefix=a/",
    "--dst-prefix=b/",
];

fn base_of(head: Option<&Hash>) -> &str {
    head.map_or(EMPTY_TREE, |head| head.0.as_str())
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
        } else {
            count_lines(&mut changes, field);
        }
    }

    changes.into_values().collect()
}

/// Copies the counts of one `added<TAB>deleted<TAB>path` numstat record to
/// the change of that path, when there is one.
fn count_lines(changes: &mut BTreeMap<PathBuf, FileChange>, field: &str) {
    if let [added, deleted, path] = field.splitn(3, '\t').collect::<Vec<_>>()[..]
        && let Some(change) = changes.get_mut(Path::new(path))
    {
        // Binary files report "-" for both counts; they stay at zero.
        change.added_lines = added.parse().unwrap_or(0);
        change.deleted_lines = deleted.parse().unwrap_or(0);
    }
}

fn git(root: &Path, args: &[&str], context: &'static str) -> Result<String, RepositoryError> {
    let output = run(root, args, context)?;
    if !output.status.success() {
        return Err(failure(context, &output));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

fn run(root: &Path, args: &[&str], context: &'static str) -> Result<Output, RepositoryError> {
    Command::new("git")
        .arg("-C")
        .arg(root)
        .args(args)
        // Reading must never take a lock another git process is waiting on.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|error| RepositoryError::new(context, error))
}

fn failure(context: &'static str, output: &Output) -> RepositoryError {
    let message = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    RepositoryError::new(context, message)
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use crate::adapters::git::GitRepository;
    use crate::adapters::git::testing::TestRepo;
    use crate::app::ports::Repository;
    use crate::app::testing::commit;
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

    /// A repository with one commit holding the given files.
    fn committed(files: &[(&str, &str)]) -> TestRepo {
        let mut fixture = TestRepo::new();
        for (path, content) in files {
            fixture.write(path, content);
        }
        fixture.commit_all("first");
        fixture
    }

    fn working_changes(fixture: &TestRepo) -> Vec<FileChange> {
        let repository = GitRepository::open(fixture.path()).unwrap();
        repository.working_changes().unwrap()
    }

    /// The diff split in lines, without the `index` line: how many digits its
    /// abbreviated ids take is up to git.
    fn diff_lines(diff: &str) -> Vec<&str> {
        diff.lines()
            .filter(|line| !line.starts_with("index "))
            .collect()
    }

    #[test]
    fn clean_working_tree_has_no_changes() {
        let fixture = committed(&[("README.md", "one\n")]);

        assert_eq!(working_changes(&fixture), []);
    }

    #[test]
    fn modified_files_count_lines_against_head_whether_staged_or_not() {
        let fixture = committed(&[("staged.txt", "one\ntwo\n"), ("unstaged.txt", "one\n")]);
        fixture.write("staged.txt", "one\n2\n");
        fixture.git(&["add", "staged.txt"]);
        fixture.write("staged.txt", "one\n2\nthree\n");
        fixture.write("unstaged.txt", "one\ntwo\n");

        assert_eq!(
            working_changes(&fixture),
            [
                change("staged.txt", ChangeKind::Modified, 2, 1),
                change("unstaged.txt", ChangeKind::Modified, 1, 0),
            ]
        );
    }

    #[test]
    fn file_new_in_the_index_is_added() {
        let fixture = committed(&[("README.md", "one\n")]);
        fixture.write("src/new.rs", "a\nb\n");
        fixture.git(&["add", "src/new.rs"]);

        assert_eq!(
            working_changes(&fixture),
            [change("src/new.rs", ChangeKind::Added, 2, 0)]
        );
    }

    #[test]
    fn removed_files_are_deleted_whether_staged_or_not() {
        let fixture = committed(&[("staged.txt", "one\ntwo\n"), ("unstaged.txt", "one\n")]);
        fixture.git(&["rm", "--quiet", "staged.txt"]);
        fixture.remove("unstaged.txt");

        assert_eq!(
            working_changes(&fixture),
            [
                change("staged.txt", ChangeKind::Deleted, 0, 2),
                change("unstaged.txt", ChangeKind::Deleted, 0, 1),
            ]
        );
    }

    #[test]
    fn untracked_files_are_listed_one_by_one_without_line_counts() {
        let fixture = committed(&[("README.md", "one\n")]);
        fixture.write("notes.txt", "a\nb\n");
        fixture.write("drafts/deep/idea.md", "c\n");

        assert_eq!(
            working_changes(&fixture),
            [
                change("drafts/deep/idea.md", ChangeKind::Untracked, 0, 0),
                change("notes.txt", ChangeKind::Untracked, 0, 0),
            ]
        );
    }

    #[test]
    fn ignored_files_never_appear() {
        let fixture = committed(&[(".gitignore", "target/\n*.log\n")]);
        fixture.write("target/debug/gitfork", "binary\n");
        fixture.write("run.log", "noise\n");

        assert_eq!(working_changes(&fixture), []);
    }

    #[test]
    fn rename_is_a_deletion_plus_an_addition() {
        let fixture = committed(&[("old.txt", "one\ntwo\n")]);
        fixture.git(&["mv", "old.txt", "new.txt"]);

        assert_eq!(
            working_changes(&fixture),
            [
                change("new.txt", ChangeKind::Added, 2, 0),
                change("old.txt", ChangeKind::Deleted, 0, 2),
            ]
        );
    }

    #[test]
    fn binary_file_reports_no_line_counts() {
        let fixture = committed(&[("logo.bin", "\0\u{1}\u{2}\n")]);
        fixture.write("logo.bin", "\0\u{3}\u{4}\n\0\n");

        assert_eq!(
            working_changes(&fixture),
            [change("logo.bin", ChangeKind::Modified, 0, 0)]
        );
    }

    #[test]
    fn working_changes_of_every_kind_are_sorted_by_path() {
        let fixture = committed(&[("b.txt", "b\n"), ("d.txt", "d\n")]);
        fixture.write("a.txt", "a\n");
        fixture.write("b.txt", "B\n");
        fixture.write("c.txt", "c\n");
        fixture.git(&["add", "c.txt"]);
        fixture.remove("d.txt");
        fixture.write("e.txt", "e\n");

        assert_eq!(
            working_changes(&fixture),
            [
                change("a.txt", ChangeKind::Untracked, 0, 0),
                change("b.txt", ChangeKind::Modified, 1, 1),
                change("c.txt", ChangeKind::Added, 1, 0),
                change("d.txt", ChangeKind::Deleted, 0, 1),
                change("e.txt", ChangeKind::Untracked, 0, 0),
            ]
        );
    }

    #[test]
    fn file_dropped_from_the_index_but_kept_on_disk_is_listed_once_as_deleted() {
        let fixture = committed(&[("README.md", "one\n")]);
        fixture.git(&["rm", "--quiet", "--cached", "README.md"]);

        assert_eq!(
            working_changes(&fixture),
            [change("README.md", ChangeKind::Deleted, 0, 1)]
        );
    }

    #[test]
    fn repository_without_commits_reports_staged_files_as_added() {
        let fixture = TestRepo::new();
        fixture.write("README.md", "one\ntwo\n");
        fixture.git(&["add", "README.md"]);
        fixture.write("notes.txt", "a\n");
        let repository = GitRepository::open(fixture.path()).unwrap();

        assert_eq!(
            repository.working_changes().unwrap(),
            [
                change("README.md", ChangeKind::Added, 2, 0),
                change("notes.txt", ChangeKind::Untracked, 0, 0),
            ]
        );
        assert_eq!(
            diff_lines(&repository.diff(None, Path::new("README.md")).unwrap()),
            [
                "diff --git a/README.md b/README.md",
                "new file mode 100644",
                "--- /dev/null",
                "+++ b/README.md",
                "@@ -0,0 +1,2 @@",
                "+one",
                "+two",
            ]
        );
    }

    #[test]
    fn files_touched_without_a_change_are_clean_and_the_index_is_not_rewritten() {
        let fixture = committed(&[("README.md", "one\n"), ("logo.bin", "\0\u{1}\n")]);
        fixture.backdate("README.md");
        fixture.backdate("logo.bin");
        let index = fixture.path().join(".git/index");
        let before = std::fs::read(&index).unwrap();
        let repository = GitRepository::open(fixture.path()).unwrap();

        assert_eq!(repository.working_changes().unwrap(), []);
        assert_eq!(repository.diff(None, Path::new("README.md")).unwrap(), "");
        assert_eq!(repository.diff(None, Path::new("logo.bin")).unwrap(), "");
        // git would rather save what it just learned; a viewer must not write.
        assert!(std::fs::read(&index).unwrap() == before, "index rewritten");
    }

    #[test]
    fn diff_of_a_commit_compares_it_with_its_first_parent() {
        let mut fixture = committed(&[("README.md", "one\ntwo\n"), ("other.txt", "x\n")]);
        fixture.write("README.md", "one\n2\nthree\n");
        fixture.write("other.txt", "y\n");
        let second = fixture.commit_all("second");
        let repository = GitRepository::open(fixture.path()).unwrap();

        let diff = repository
            .diff(Some(&find(&repository, &second)), Path::new("README.md"))
            .unwrap();

        assert_eq!(
            diff_lines(&diff),
            [
                "diff --git a/README.md b/README.md",
                "--- a/README.md",
                "+++ b/README.md",
                "@@ -1,2 +1,3 @@",
                " one",
                "-two",
                "+2",
                "+three",
            ]
        );
        assert!(!diff.contains('\u{1b}'), "{diff:?}");
    }

    #[test]
    fn diff_of_a_commit_without_parents_adds_the_whole_file() {
        let fixture = committed(&[("README.md", "one\ntwo\n")]);
        let first = fixture.git(&["rev-parse", "HEAD"]);
        let repository = GitRepository::open(fixture.path()).unwrap();

        let diff = repository
            .diff(Some(&find(&repository, &first)), Path::new("README.md"))
            .unwrap();

        assert_eq!(
            diff_lines(&diff),
            [
                "diff --git a/README.md b/README.md",
                "new file mode 100644",
                "--- /dev/null",
                "+++ b/README.md",
                "@@ -0,0 +1,2 @@",
                "+one",
                "+two",
            ]
        );
    }

    #[test]
    fn diff_of_the_working_tree_compares_it_with_head() {
        let fixture = committed(&[("README.md", "one\ntwo\n")]);
        fixture.write("README.md", "one\n2\n");
        fixture.git(&["add", "README.md"]);
        fixture.write("README.md", "one\n2\nthree\n");
        let repository = GitRepository::open(fixture.path()).unwrap();

        let diff = repository.diff(None, Path::new("README.md")).unwrap();

        assert_eq!(
            diff_lines(&diff),
            [
                "diff --git a/README.md b/README.md",
                "--- a/README.md",
                "+++ b/README.md",
                "@@ -1,2 +1,3 @@",
                " one",
                "-two",
                "+2",
                "+three",
            ]
        );
        assert!(!diff.contains('\u{1b}'), "{diff:?}");
    }

    #[test]
    fn diff_of_an_untracked_file_adds_the_whole_file() {
        let fixture = committed(&[("README.md", "one\n")]);
        fixture.write("drafts/notes.txt", "a\nb\n");
        let repository = GitRepository::open(fixture.path()).unwrap();

        let diff = repository
            .diff(None, Path::new("drafts/notes.txt"))
            .unwrap();

        assert_eq!(
            diff_lines(&diff),
            [
                "diff --git a/drafts/notes.txt b/drafts/notes.txt",
                "new file mode 100644",
                "--- /dev/null",
                "+++ b/drafts/notes.txt",
                "@@ -0,0 +1,2 @@",
                "+a",
                "+b",
            ]
        );
        assert!(!diff.contains('\u{1b}'), "{diff:?}");
    }

    #[test]
    fn diff_of_a_path_that_did_not_change_is_empty() {
        let mut fixture = committed(&[("README.md", "one\n"), ("other.txt", "x\n")]);
        fixture.write("other.txt", "y\n");
        let second = fixture.commit_all("second");
        fixture.write("other.txt", "z\n");
        fixture.write(".gitignore", "*.log\n");
        fixture.write("run.log", "noise\n");
        let repository = GitRepository::open(fixture.path()).unwrap();
        let commit = find(&repository, &second);

        let diff = |commit, path: &str| repository.diff(commit, Path::new(path)).unwrap();

        assert_eq!(diff(Some(&commit), "README.md"), "");
        assert_eq!(diff(None, "README.md"), "");
        assert_eq!(diff(None, "run.log"), "");
        assert_eq!(diff(None, "missing.txt"), "");
    }

    #[test]
    fn diff_takes_the_path_literally() {
        let mut fixture = committed(&[("a.txt", "one\n"), ("[ab].txt", "one\n")]);
        fixture.write("a.txt", "two\n");
        fixture.write("[ab].txt", "two\n");
        let second = fixture.commit_all("second");
        fixture.write("a.txt", "three\n");
        fixture.write("[ab].txt", "three\n");
        let repository = GitRepository::open(fixture.path()).unwrap();
        let commit = find(&repository, &second);

        let headers = |commit| -> Vec<String> {
            let diff = repository.diff(commit, Path::new("[ab].txt")).unwrap();
            let headers = diff.lines().filter(|line| line.starts_with("diff --git"));
            headers.map(str::to_owned).collect()
        };

        assert_eq!(headers(Some(&commit)), ["diff --git a/[ab].txt b/[ab].txt"]);
        assert_eq!(headers(None), ["diff --git a/[ab].txt b/[ab].txt"]);
    }

    #[test]
    fn diff_of_an_unknown_commit_is_an_error() {
        let fixture = committed(&[("README.md", "one\n")]);
        let repository = GitRepository::open(fixture.path()).unwrap();
        let unknown = commit("0123456789012345678901234567890123456789", &[], "jp", 0);

        let error = repository
            .diff(Some(&unknown), Path::new("README.md"))
            .unwrap_err();

        assert!(
            error.to_string().starts_with("could not read the diff: "),
            "{error}"
        );
    }
}
