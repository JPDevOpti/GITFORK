use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};
use ratatui::widgets::Paragraph;

use super::files::letter;
use super::{Panel, bordered, clamp, spread};
use crate::adapters::tui::details::Details;
use crate::adapters::tui::theme::Theme;
use crate::app::changed_files;
use crate::domain::{ChangeKind, TreeEntry, TreeEntryKind};

/// One visible row of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeLine {
    /// Connectors drawn before the name, such as `│  ├─ `.
    pub guides: String,
    pub name: String,
    pub kind: TreeLineKind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeLineKind {
    /// `changed` counts the changed files anywhere below the directory.
    Directory {
        expanded: bool,
        changed: usize,
    },
    File {
        change: Option<ChangeKind>,
    },
    /// Stands for the unchanged files of a directory in a compact tree.
    Unchanged,
}

/// Flattens the tree into rows. A directory is opened only when something
/// inside it changed, so the changes are in view without the rest of the
/// project pushing them off screen.
///
/// A `compact` tree also folds the unchanged files of every directory into
/// one row, for projects too large to list in full.
pub fn tree_lines(entries: &[TreeEntry], compact: bool) -> Vec<TreeLine> {
    let mut lines = Vec::new();
    walk(entries, "", compact, &mut lines);
    lines
}

fn walk(entries: &[TreeEntry], prefix: &str, compact: bool, lines: &mut Vec<TreeLine>) {
    let unchanged = |entry: &&TreeEntry| matches!(entry.kind, TreeEntryKind::File { change: None });
    let folded = if compact {
        entries.iter().filter(unchanged).count()
    } else {
        0
    };
    let listed: Vec<&TreeEntry> = entries
        .iter()
        .filter(|entry| folded == 0 || !unchanged(entry))
        .collect();

    for (position, entry) in listed.iter().enumerate() {
        let last = position + 1 == listed.len() && folded == 0;
        let guides = format!("{prefix}{}", if last { "└ " } else { "├ " });

        match &entry.kind {
            TreeEntryKind::File { change } => lines.push(TreeLine {
                guides,
                name: entry.name.clone(),
                kind: TreeLineKind::File { change: *change },
            }),
            TreeEntryKind::Directory { children } => {
                let changed = changed_files(entry);
                let expanded = changed > 0;
                lines.push(TreeLine {
                    guides,
                    name: format!("{}/", entry.name),
                    kind: TreeLineKind::Directory { expanded, changed },
                });
                if expanded {
                    let below = format!("{prefix}{}", if last { "  " } else { "│ " });
                    walk(children, &below, compact, lines);
                }
            }
        }
    }

    if folded > 0 {
        let files = if folded == 1 { "file" } else { "files" };
        lines.push(TreeLine {
            guides: format!("{prefix}└ "),
            name: format!("{folded} unchanged {files}"),
            kind: TreeLineKind::Unchanged,
        });
    }
}

/// Project file tree with the files changed by the selected commit marked.
pub fn render(
    frame: &mut Frame,
    area: Rect,
    focused: bool,
    root_name: &str,
    details: Option<&Details>,
    commit: &str,
    theme: &Theme,
) {
    let block = bordered(Panel::Explorer.title(), focused, theme);
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let dim = Style::new().fg(theme.dim);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let width = usize::from(inner.width);

    let changed = details.map_or(0, |details| details.changes.len());
    let mut lines = vec![spread(
        vec![Span::styled(format!("{root_name}/"), bold)],
        vec![
            Span::styled(
                format!("{changed} changed"),
                Style::new().fg(theme.highlight),
            ),
            Span::styled(format!(" in {commit}"), dim),
        ],
        width,
    )];

    match details {
        None => lines.push(Line::styled("loading…", dim)),
        Some(Details {
            error: Some(error), ..
        }) => {
            lines.push(Line::styled(error.clone(), Style::new().fg(theme.deleted)));
        }
        Some(details) => {
            // The heading takes one row; fold unchanged files if the full tree
            // would not fit below it.
            let room = usize::from(inner.height).saturating_sub(1);
            let mut tree = tree_lines(&details.tree, false);
            if tree.len() > room {
                tree = tree_lines(&details.tree, true);
            }
            lines.extend(tree.into_iter().map(|line| row(line, width, theme)));
        }
    }

    let lines = clamp(lines, usize::from(inner.height), theme);
    frame.render_widget(Paragraph::new(lines), inner);
}

fn row<'a>(line: TreeLine, width: usize, theme: &Theme) -> Line<'a> {
    let guides = Span::styled(line.guides, Style::new().fg(theme.border));
    let bold = Style::new().add_modifier(Modifier::BOLD);

    match line.kind {
        TreeLineKind::Directory { expanded, changed } => {
            let marker = if expanded { "▾ " } else { "▸ " };
            let note = match changed {
                0 => Vec::new(),
                _ => vec![Span::styled(
                    format!("{changed} changed"),
                    Style::new().fg(theme.highlight),
                )],
            };
            spread(
                vec![
                    guides,
                    Span::styled(marker, Style::new().fg(theme.accent)),
                    Span::styled(line.name, bold),
                ],
                note,
                width,
            )
        }
        TreeLineKind::Unchanged => spread(
            vec![
                guides,
                Span::styled(
                    line.name,
                    Style::new().fg(theme.dim).add_modifier(Modifier::ITALIC),
                ),
            ],
            Vec::new(),
            width,
        ),
        TreeLineKind::File { change: None } => spread(
            vec![guides, Span::styled(line.name, Style::new().fg(theme.dim))],
            Vec::new(),
            width,
        ),
        TreeLineKind::File { change: Some(kind) } => {
            let color = theme.change(kind);
            let mut name = Style::new().fg(color).add_modifier(Modifier::BOLD);
            if kind == ChangeKind::Deleted {
                name = name.add_modifier(Modifier::CROSSED_OUT);
            }
            let badge = Style::new()
                .fg(theme.on_color)
                .bg(color)
                .add_modifier(Modifier::BOLD);
            spread(
                vec![guides, Span::styled(line.name, name)],
                vec![Span::styled(format!(" {} ", letter(kind)), badge)],
                width,
            )
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::project_tree;
    use crate::domain::FileChange;
    use std::path::PathBuf;

    fn drawn(lines: &[TreeLine]) -> Vec<String> {
        lines
            .iter()
            .map(|line| format!("{}{}", line.guides, line.name))
            .collect()
    }

    #[test]
    fn tree_opens_only_the_directories_that_hold_a_change() {
        let files = [
            "docs/guide.md",
            "src/graph/lane.rs",
            "src/graph/layout.rs",
            "src/main.rs",
            "README.md",
        ]
        .map(PathBuf::from);
        let changes = [FileChange {
            path: PathBuf::from("src/graph/layout.rs"),
            kind: ChangeKind::Modified,
            added_lines: 4,
            deleted_lines: 1,
        }];

        let lines = tree_lines(&project_tree(&files, &changes), false);

        assert_eq!(
            drawn(&lines),
            [
                "├ docs/",
                "├ src/",
                "│ ├ graph/",
                "│ │ ├ lane.rs",
                "│ │ └ layout.rs",
                "│ └ main.rs",
                "└ README.md",
            ]
        );
        assert_eq!(
            lines[0].kind,
            TreeLineKind::Directory {
                expanded: false,
                changed: 0
            }
        );
        assert_eq!(
            lines[1].kind,
            TreeLineKind::Directory {
                expanded: true,
                changed: 1
            }
        );
        assert_eq!(
            lines[4].kind,
            TreeLineKind::File {
                change: Some(ChangeKind::Modified)
            }
        );
        assert_eq!(lines[5].kind, TreeLineKind::File { change: None });
    }

    #[test]
    fn last_directory_draws_no_guide_below_itself() {
        let files = [
            PathBuf::from("a.txt"),
            PathBuf::from("z/one.txt"),
            PathBuf::from("z/two.txt"),
        ];
        let changes = [FileChange {
            path: PathBuf::from("z/two.txt"),
            kind: ChangeKind::Added,
            added_lines: 1,
            deleted_lines: 0,
        }];

        let lines = tree_lines(&project_tree(&files, &changes), false);

        // Directories sort before files, so `z/` comes first and `a.txt` closes the list.
        assert_eq!(
            drawn(&lines),
            ["├ z/", "│ ├ one.txt", "│ └ two.txt", "└ a.txt"]
        );
    }

    #[test]
    fn compact_tree_folds_the_unchanged_files_of_each_directory() {
        let files = [
            "docs/guide.md",
            "src/a.rs",
            "src/b.rs",
            "src/changed.rs",
            "README.md",
        ]
        .map(PathBuf::from);
        let changes = [FileChange {
            path: PathBuf::from("src/changed.rs"),
            kind: ChangeKind::Modified,
            added_lines: 1,
            deleted_lines: 0,
        }];

        let lines = tree_lines(&project_tree(&files, &changes), true);

        assert_eq!(
            drawn(&lines),
            [
                "├ docs/",
                "├ src/",
                "│ ├ changed.rs",
                "│ └ 2 unchanged files",
                "└ 1 unchanged file",
            ]
        );
        assert_eq!(lines[3].kind, TreeLineKind::Unchanged);
    }
}
