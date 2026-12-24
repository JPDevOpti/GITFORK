use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use crate::domain::{ChangeKind, FileChange, TreeEntry, TreeEntryKind};

/// Builds the project tree of a commit: directories first, then files, both
/// by name. Files the commit deleted are kept so the deletion stays visible.
pub fn project_tree(files: &[PathBuf], changes: &[FileChange]) -> Vec<TreeEntry> {
    let mut root = Directory::default();
    for path in files {
        root.insert(path, None);
    }
    for change in changes {
        root.insert(&change.path, Some(change.kind));
    }
    root.into_entries()
}

/// How many changed files `entry` is or contains.
pub fn changed_files(entry: &TreeEntry) -> usize {
    match &entry.kind {
        TreeEntryKind::File { change } => usize::from(change.is_some()),
        TreeEntryKind::Directory { children } => children.iter().map(changed_files).sum(),
    }
}

#[derive(Default)]
struct Directory {
    directories: BTreeMap<String, Directory>,
    files: BTreeMap<String, Option<ChangeKind>>,
}

impl Directory {
    fn insert(&mut self, path: &Path, change: Option<ChangeKind>) {
        let mut names: Vec<String> = path
            .components()
            .filter_map(|component| match component {
                Component::Normal(name) => Some(name.to_string_lossy().into_owned()),
                _ => None,
            })
            .collect();
        let Some(file) = names.pop() else { return };

        let mut directory = self;
        for name in names {
            directory = directory.directories.entry(name).or_default();
        }
        let slot = directory.files.entry(file).or_insert(None);
        if change.is_some() {
            *slot = change;
        }
    }

    fn into_entries(self) -> Vec<TreeEntry> {
        let directories = self
            .directories
            .into_iter()
            .map(|(name, directory)| TreeEntry {
                name,
                kind: TreeEntryKind::Directory {
                    children: directory.into_entries(),
                },
            });
        let files = self.files.into_iter().map(|(name, change)| TreeEntry {
            name,
            kind: TreeEntryKind::File { change },
        });
        directories.chain(files).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str, change: Option<ChangeKind>) -> TreeEntry {
        TreeEntry {
            name: name.to_owned(),
            kind: TreeEntryKind::File { change },
        }
    }

    fn directory(name: &str, children: Vec<TreeEntry>) -> TreeEntry {
        TreeEntry {
            name: name.to_owned(),
            kind: TreeEntryKind::Directory { children },
        }
    }

    fn change(path: &str, kind: ChangeKind) -> FileChange {
        FileChange {
            path: PathBuf::from(path),
            kind,
            added_lines: 0,
            deleted_lines: 0,
        }
    }

    #[test]
    fn tree_lists_directories_before_files_and_marks_changes() {
        let files = [
            "README.md",
            "src/main.rs",
            "src/graph/lane.rs",
            "Cargo.toml",
        ]
        .map(PathBuf::from);
        let changes = [
            change("src/graph/lane.rs", ChangeKind::Modified),
            change("Cargo.toml", ChangeKind::Added),
        ];

        let tree = project_tree(&files, &changes);

        assert_eq!(
            tree,
            [
                directory(
                    "src",
                    vec![
                        directory("graph", vec![file("lane.rs", Some(ChangeKind::Modified))]),
                        file("main.rs", None),
                    ]
                ),
                file("Cargo.toml", Some(ChangeKind::Added)),
                file("README.md", None),
            ]
        );
    }

    #[test]
    fn deleted_file_stays_in_the_tree() {
        let files = [PathBuf::from("src/main.rs")];
        let changes = [change("src/old.rs", ChangeKind::Deleted)];

        let tree = project_tree(&files, &changes);

        assert_eq!(
            tree,
            [directory(
                "src",
                vec![
                    file("main.rs", None),
                    file("old.rs", Some(ChangeKind::Deleted))
                ]
            )]
        );
    }

    #[test]
    fn changed_files_counts_through_nested_directories() {
        let files = ["a/b/one.rs", "a/two.rs", "three.rs"].map(PathBuf::from);
        let changes = [
            change("a/b/one.rs", ChangeKind::Modified),
            change("a/two.rs", ChangeKind::Modified),
        ];

        let tree = project_tree(&files, &changes);

        assert_eq!(changed_files(&tree[0]), 2);
        assert_eq!(changed_files(&tree[1]), 0);
    }
}
