//! Finds the git projects under a set of directories.

use std::fs;
use std::path::{Path, PathBuf};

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
        found
    }

    fn open(&self, path: &Path) -> Result<GitRepository, RepositoryError> {
        GitRepository::open(path)
            .map_err(|error| RepositoryError::new("could not open project", error))
    }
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

    #[test]
    fn projects_are_the_git_repositories_under_the_root_sorted_by_path() {
        let root = tempfile::tempdir().unwrap();
        let work = project(root.path(), "Work/PATHSYS");
        let personal = project(root.path(), "Projects/gitfork");
        fs::create_dir_all(root.path().join("Documents/notes")).unwrap();

        assert_eq!(workspace(root.path()).projects(), [personal, work]);
    }

    #[test]
    fn worktree_whose_git_entry_is_a_file_is_a_project() {
        let root = tempfile::tempdir().unwrap();
        let worktree = root.path().join("linked");
        fs::create_dir_all(&worktree).unwrap();
        fs::write(worktree.join(".git"), "gitdir: /somewhere/else\n").unwrap();

        assert_eq!(workspace(root.path()).projects(), [worktree]);
    }

    #[test]
    fn hidden_and_dependency_directories_are_not_searched() {
        let root = tempfile::tempdir().unwrap();
        let kept = project(root.path(), "app");
        project(root.path(), ".cache/tool");
        project(root.path(), "site/node_modules/library");
        project(root.path(), "crate/target/package");

        assert_eq!(workspace(root.path()).projects(), [kept]);
    }

    #[test]
    fn repositories_inside_a_project_are_not_listed() {
        let root = tempfile::tempdir().unwrap();
        let outer = project(root.path(), "outer");
        project(root.path(), "outer/libs/inner");

        assert_eq!(workspace(root.path()).projects(), [outer]);
    }

    #[test]
    fn search_stops_at_the_depth_limit() {
        let root = tempfile::tempdir().unwrap();
        let at_limit = project(root.path(), "a/b/c/at-limit");
        project(root.path(), "a/b/c/d/too-deep");

        assert_eq!(workspace(root.path()).projects(), [at_limit]);
    }

    #[test]
    fn root_that_is_itself_a_repository_is_listed_and_still_searched() {
        let root = tempfile::tempdir().unwrap();
        let home = project(root.path(), "");
        let inside = project(root.path(), "Projects/app");

        assert_eq!(workspace(root.path()).projects(), [home, inside]);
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
