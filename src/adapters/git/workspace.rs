//! Finds the git projects under a set of directories.

use std::cmp::Reverse;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::GitRepository;
use crate::app::ports::{RepositoryError, Workspace};

/// Levels below a root that are searched. A project directly inside the root
/// is at level one.
pub const MAX_DEPTH: usize = 4;

/// Directories that hold dependencies or build output, never projects of
/// their own.
const SKIPPED: [&str; 7] = [
    "node_modules",
    "target",
    "vendor",
    "dist",
    "build",
    "venv",
    "__pycache__",
];

#[derive(Debug, Clone)]
pub struct GitWorkspace {
    roots: Vec<PathBuf>,
}

impl GitWorkspace {
    /// Searches for projects under each of `roots`, typically the home
    /// directory.
    pub fn new(roots: Vec<PathBuf>) -> Self {
        Self { roots }
    }
}

impl Workspace for GitWorkspace {
    type Repository = GitRepository;

    fn projects(&self) -> Vec<PathBuf> {
        let mut found = Vec::new();
        for root in &self.roots {
            search(root, 0, &mut found);
        }
        found.sort();
        found.dedup();
        // Newest first; the path order above settles ties.
        found.sort_by_cached_key(|project| Reverse(modified(project)));
        found
    }

    fn open(&self, path: &Path) -> Result<GitRepository, RepositoryError> {
        GitRepository::open(path)
            .map_err(|error| RepositoryError::new("could not open project", error))
    }
}

/// When `project` was last worked on: the newest change among its folder and
/// the files git rewrites on a commit, a checkout or staging. Fetching is
/// left out, since tools do it in the background.
fn modified(project: &Path) -> SystemTime {
    const GIT_ACTIVITY: [&str; 3] = [".git/HEAD", ".git/index", ".git/logs/HEAD"];

    std::iter::once(project.to_path_buf())
        .chain(GIT_ACTIVITY.iter().map(|file| project.join(file)))
        .filter_map(|path| fs::metadata(path).ok()?.modified().ok())
        .max()
        .unwrap_or(SystemTime::UNIX_EPOCH)
}

/// Adds the projects at or below `directory`. A project is not searched for
/// more projects inside it, except a root: a home directory kept in git still
/// holds every other project.
fn search(directory: &Path, depth: usize, found: &mut Vec<PathBuf>) {
    if directory.join(".git").exists() {
        found.push(directory.to_path_buf());
        if depth > 0 {
            return;
        }
    }
    if depth == MAX_DEPTH {
        return;
    }
    // Directories that cannot be read are skipped, like `find` would.
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        // `file_type` does not follow symbolic links, so links are skipped.
        let is_directory = entry.file_type().is_ok_and(|kind| kind.is_dir());
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if is_directory && !name.starts_with('.') && !SKIPPED.contains(&name.as_ref()) {
            search(&entry.path(), depth + 1, found);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::adapters::git::testing::TestRepo;
    use crate::app::ports::Repository;
    use std::time::{Duration, SystemTime};

    /// Creates `path` under `root` and turns it into a git repository.
    fn project(root: &Path, path: &str) -> PathBuf {
        let directory = root.join(path);
        fs::create_dir_all(&directory).unwrap();
        TestRepo::git_in(&directory, &["init", "--quiet"]);
        directory
    }

    fn workspace(root: &Path) -> GitWorkspace {
        GitWorkspace::new(vec![root.to_path_buf()])
    }

    /// Sets when `path` was last modified, in seconds since the Unix epoch.
    fn set_modified(path: &Path, seconds: u64) {
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        fs::File::open(path).unwrap().set_modified(time).unwrap();
    }

    /// A project whose folder and git activity all date from `seconds`.
    fn project_modified_at(root: &Path, path: &str, seconds: u64) -> PathBuf {
        let directory = project(root, path);
        set_modified(&directory.join(".git/HEAD"), seconds);
        set_modified(&directory, seconds);
        directory
    }

    /// The projects found, in path order, for tests that are not about order.
    fn found(root: &Path) -> Vec<PathBuf> {
        let mut projects = workspace(root).projects();
        projects.sort();
        projects
    }

    #[test]
    fn projects_are_listed_most_recently_modified_first() {
        let root = tempfile::tempdir().unwrap();
        let oldest = project_modified_at(root.path(), "Work/alpha", 1_000);
        let newest = project_modified_at(root.path(), "Work/beta", 3_000);
        let middle = project_modified_at(root.path(), "Projects/gamma", 2_000);
        fs::create_dir_all(root.path().join("Documents/notes")).unwrap();

        assert_eq!(workspace(root.path()).projects(), [newest, middle, oldest]);
    }

    #[test]
    fn git_activity_counts_as_a_modification_of_the_project() {
        let root = tempfile::tempdir().unwrap();
        let committed = project_modified_at(root.path(), "z-committed", 1_000);
        let staged = project_modified_at(root.path(), "m-staged", 1_000);
        let untouched = project_modified_at(root.path(), "a-untouched", 2_000);
        // A commit or a checkout rewrites HEAD; staging rewrites the index.
        set_modified(&committed.join(".git/HEAD"), 4_000);
        fs::write(staged.join(".git/index"), "").unwrap();
        set_modified(&staged.join(".git/index"), 3_000);

        assert_eq!(
            workspace(root.path()).projects(),
            [committed, staged, untouched]
        );
    }

    #[test]
    fn projects_modified_at_the_same_time_are_listed_by_path() {
        let root = tempfile::tempdir().unwrap();
        let second = project_modified_at(root.path(), "b", 1_000);
        let first = project_modified_at(root.path(), "a", 1_000);

        assert_eq!(workspace(root.path()).projects(), [first, second]);
    }

    #[test]
    fn worktree_whose_git_entry_is_a_file_is_a_project() {
        let root = tempfile::tempdir().unwrap();
        let worktree = root.path().join("linked");
        fs::create_dir_all(&worktree).unwrap();
        fs::write(worktree.join(".git"), "gitdir: /somewhere/else\n").unwrap();

        assert_eq!(found(root.path()), [worktree]);
    }

    #[test]
    fn hidden_and_dependency_directories_are_not_searched() {
        let root = tempfile::tempdir().unwrap();
        let kept = project(root.path(), "app");
        project(root.path(), ".cache/tool");
        project(root.path(), "site/node_modules/library");
        project(root.path(), "crate/target/package");

        assert_eq!(found(root.path()), [kept]);
    }

    #[test]
    fn repositories_inside_a_project_are_not_listed() {
        let root = tempfile::tempdir().unwrap();
        let outer = project(root.path(), "outer");
        project(root.path(), "outer/libs/inner");

        assert_eq!(found(root.path()), [outer]);
    }

    #[test]
    fn search_stops_at_the_depth_limit() {
        let root = tempfile::tempdir().unwrap();
        let at_limit = project(root.path(), "a/b/c/at-limit");
        project(root.path(), "a/b/c/d/too-deep");

        assert_eq!(found(root.path()), [at_limit]);
    }

    #[test]
    fn root_that_is_itself_a_repository_is_listed_and_still_searched() {
        let root = tempfile::tempdir().unwrap();
        let home = project(root.path(), "");
        let inside = project(root.path(), "Projects/app");

        assert_eq!(found(root.path()), [home, inside]);
    }

    #[test]
    fn missing_root_yields_no_projects() {
        let root = tempfile::tempdir().unwrap();

        assert!(workspace(&root.path().join("gone")).projects().is_empty());
    }

    #[test]
    fn open_returns_the_repository_or_says_why_not() {
        let root = tempfile::tempdir().unwrap();
        let app = project(root.path(), "app");
        fs::create_dir_all(root.path().join("plain")).unwrap();
        let workspace = workspace(root.path());

        let opened = workspace.open(&app).unwrap();
        assert_eq!(opened.root(), app.canonicalize().unwrap());

        let error = workspace.open(&root.path().join("plain")).unwrap_err();
        assert!(
            error
                .to_string()
                .starts_with("could not open project: not a git repository: "),
            "{error}"
        );
    }
}
