use std::collections::HashMap;
use std::path::{Path, PathBuf};

use ratatui::Frame;
use ratatui::layout::{Margin, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Span};

use super::files::letter;
use super::{Panel, bordered, draw_rows, rows_area, spread, with_position};
use crate::adapters::tui::cursor::Cursor;
use crate::adapters::tui::details::Details;
use crate::adapters::tui::theme::{Theme, Tone};
use crate::app::changed_files;
use crate::domain::{ChangeKind, TreeEntry, TreeEntryKind};

/// One visible row of the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeLine {
    /// Connectors drawn before the name, such as `│  ├─ `.
    pub guides: String,
    pub name: String,
    /// Path of the entry from the root of the project. The row of the
    /// unchanged files carries the path of the directory that holds them.
    pub path: PathBuf,
    pub kind: TreeLineKind,
}

impl TreeLine {
    /// True when both rows stand for the same entry of the project, however
    /// each of them is drawn.
    pub fn is_same_entry(&self, other: &TreeLine) -> bool {
        let is_fold = |line: &TreeLine| line.kind == TreeLineKind::Unchanged;
        self.path == other.path && is_fold(self) == is_fold(other)
    }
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

/// Folders the user opened or closed by hand, by their path from the root of
/// the project. A folder that is not here is open when it holds a change.
/// The root goes by the empty path: it is always open, and "opened by hand"
/// once its unchanged files were asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Folds {
    by_hand: HashMap<PathBuf, bool>,
}

impl Folds {
    pub fn set(&mut self, folder: &Path, open: bool) {
        self.by_hand.insert(folder.to_path_buf(), open);
    }

    /// What the user chose for `folder`, if anything.
    pub fn choice(&self, folder: &Path) -> Option<bool> {
        self.by_hand.get(folder).copied()
    }
}

/// Flattens the tree into rows. A directory is opened when something
/// inside it changed, so the changes are in view without the rest of the
/// project pushing them off screen, unless `folds` says otherwise.
///
/// A `compact` tree also folds the unchanged files of every directory into
/// one row, for projects too large to list in full. A directory opened by
/// hand is the exception: it lists every file it holds.
pub fn tree_lines(entries: &[TreeEntry], compact: bool, folds: &Folds) -> Vec<TreeLine> {
    let mut walk = Walk {
        compact,
        folds,
        lines: Vec::new(),
    };
    let root = Path::new("");
    walk.directory(entries, "", root, folds.choice(root) == Some(true));
    walk.lines
}

/// The rows the Explorer lists when `room` of them fit on screen: the whole
/// tree, or the compact one when the whole tree would need scrolling.
pub fn tree(entries: &[TreeEntry], room: usize, folds: &Folds) -> Vec<TreeLine> {
    let whole = tree_lines(entries, false, folds);
    if whole.len() > room {
        tree_lines(entries, true, folds)
    } else {
        whole
    }
}

struct Walk<'a> {
    compact: bool,
    folds: &'a Folds,
    lines: Vec<TreeLine>,
}

impl Walk<'_> {
    /// Adds the rows of the directory at `path`. `opened_by_hand` keeps its
    /// unchanged files listed in a compact tree.
    fn directory(
        &mut self,
        entries: &[TreeEntry],
        prefix: &str,
        path: &Path,
        opened_by_hand: bool,
    ) {
        let unchanged =
            |entry: &&TreeEntry| matches!(entry.kind, TreeEntryKind::File { change: None });
        let folded = if self.compact && !opened_by_hand {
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
            let path = path.join(&entry.name);

            match &entry.kind {
                TreeEntryKind::File { change } => self.lines.push(TreeLine {
                    guides,
                    name: entry.name.clone(),
                    path,
                    kind: TreeLineKind::File { change: *change },
                }),
                TreeEntryKind::Directory { children } => {
                    let changed = changed_files(entry);
                    // A folder that holds nothing but another folder shares
                    // its row, so a long path costs one row and one level.
                    let mut name = format!("{}/", entry.name);
                    let (mut path, mut children) = (path, children);
                    while let [
                        TreeEntry {
                            name: inner,
                            kind: TreeEntryKind::Directory { children: below },
                        },
                    ] = children.as_slice()
                    {
                        name.push_str(inner);
                        name.push('/');
                        path = path.join(inner);
                        children = below;
                    }
                    let choice = self.folds.choice(&path);
                    let expanded = choice.unwrap_or(changed > 0);
                    self.lines.push(TreeLine {
                        guides,
                        name,
                        path: path.clone(),
                        kind: TreeLineKind::Directory { expanded, changed },
                    });
                    if expanded {
                        let below = format!("{prefix}{}", if last { "  " } else { "│ " });
                        self.directory(children, &below, &path, choice == Some(true));
                    }
                }
            }
        }

        if folded > 0 {
            let files = if folded == 1 { "file" } else { "files" };
            self.lines.push(TreeLine {
                guides: format!("{prefix}└ "),
                name: format!("{folded} unchanged {files}"),
                path: path.to_path_buf(),
                kind: TreeLineKind::Unchanged,
            });
        }
    }
}

/// Project file tree with the files changed by the selected commit marked.
/// `tree` holds the rows to list below the heading; the cursor row is drawn
/// across the panel while the panel is focused.
#[allow(clippy::too_many_arguments)]
pub fn render(
    frame: &mut Frame,
    area: Rect,
    focused: bool,
    root_name: &str,
    details: Option<&Details>,
    tree: &[TreeLine],
    commit: &str,
    cursor: Cursor,
    icons: bool,
    theme: &Theme,
) {
    let inner = area.inner(Margin::new(1, 1));
    let list = rows_area(Panel::Explorer, area);
    let block = bordered(Panel::Explorer.title(), focused, theme);
    frame.render_widget(
        with_position(block, (cursor.row, tree.len()), tree.len(), list),
        area,
    );

    let dim = Style::new().fg(theme.dim);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let width = usize::from(inner.width);

    let changed = details.map_or(0, |details| details.changes.len());
    let heading = spread(
        vec![Span::styled(format!(" {root_name}/"), bold)],
        vec![
            Span::styled(changed.to_string(), Style::new().fg(theme.highlight)),
            Span::styled(format!(" changed · {commit} "), dim),
        ],
        width,
    );
    frame.render_widget(heading, inner);

    let lines: HashMap<&Path, (u32, u32)> = details
        .map(|details| {
            details
                .changes
                .iter()
                .map(|change| {
                    (
                        change.path.as_path(),
                        (change.added_lines, change.deleted_lines),
                    )
                })
                .collect()
        })
        .unwrap_or_default();

    match details {
        None => frame.render_widget(Line::styled("loading…", dim), list),
        Some(Details {
            error: Some(error), ..
        }) => frame.render_widget(
            Line::styled(error.clone(), Style::new().fg(theme.deleted)),
            list,
        ),
        Some(_) => draw_rows(
            frame,
            list,
            (tree.len(), cursor.scroll),
            focused.then_some(cursor.row),
            theme,
            |row| {
                let line = &tree[row];
                let look = Look {
                    under_cursor: focused && row == cursor.row,
                    icons,
                    lines: lines.get(line.path.as_path()).copied(),
                };
                tree_line(line, look, width, theme)
            },
        ),
    }
}

/// What a row needs besides the entry itself.
#[derive(Debug, Clone, Copy, Default)]
struct Look {
    under_cursor: bool,
    /// Draw a folder or file type icon; needs a terminal with those symbols.
    icons: bool,
    /// Lines the commit added to and deleted from the file.
    lines: Option<(u32, u32)>,
}

/// The icon of a file and its color, by extension. Code points of the Seti
/// set of Nerd Fonts.
fn file_icon(name: &str) -> (char, Tone) {
    let extension = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase();
    match extension.as_str() {
        "py" => ('\u{e606}', Tone::Blue),
        "rs" => ('\u{e68b}', Tone::Peach),
        "go" => ('\u{e627}', Tone::Blue),
        "ts" => ('\u{e628}', Tone::Blue),
        "tsx" | "jsx" => ('\u{e625}', Tone::Blue),
        "js" | "mjs" | "cjs" => ('\u{e60c}', Tone::Yellow),
        "json" => ('\u{e60b}', Tone::Yellow),
        "md" => ('\u{e609}', Tone::Blue),
        "html" => ('\u{e60e}', Tone::Peach),
        "css" | "scss" => ('\u{e614}', Tone::Blue),
        "yml" | "yaml" => ('\u{e6a8}', Tone::Mauve),
        "toml" => ('\u{e6b2}', Tone::Plain),
        "sql" | "db" => ('\u{e64d}', Tone::Peach),
        "sh" | "bash" | "zsh" | "fish" => ('\u{e691}', Tone::Green),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "svg" => ('\u{e60d}', Tone::Mauve),
        "lock" => ('\u{e672}', Tone::Plain),
        _ => ('\u{e64e}', Tone::Plain),
    }
}

const FOLDER: char = '\u{f07b}';
const OPEN_FOLDER: char = '\u{f07c}';

fn tree_line<'a>(line: &TreeLine, look: Look, width: usize, theme: &Theme) -> Line<'a> {
    let dim = Style::new().fg(theme.dim);
    // One rule per level above the entry; the bar marks the cursor row.
    let depth = (line.guides.chars().count() / 2).saturating_sub(1);
    let bar = if look.under_cursor {
        Span::styled("▎", Style::new().fg(theme.accent))
    } else {
        Span::raw(" ")
    };
    let rules = Span::styled("│ ".repeat(depth), Style::new().fg(theme.rule));
    let mut left = vec![bar, rules];
    let name = line.name.clone();

    match line.kind {
        TreeLineKind::Directory { expanded, changed } => {
            let has_changes = changed > 0;
            let color = if has_changes { theme.folder } else { theme.dim };
            left.push(Span::styled(if expanded { "▾ " } else { "▸ " }, dim));
            if look.icons {
                let icon = if expanded { OPEN_FOLDER } else { FOLDER };
                left.push(Span::styled(format!("{icon} "), Style::new().fg(color)));
            }
            let mut style = Style::new().fg(color);
            if has_changes {
                style = style.add_modifier(Modifier::BOLD);
            }
            left.push(Span::styled(name, style));
            let note = match changed {
                0 => Vec::new(),
                _ => vec![Span::styled(
                    format!("{changed} "),
                    Style::new().fg(theme.highlight),
                )],
            };
            spread(left, note, width)
        }
        TreeLineKind::Unchanged => {
            let count = name.split(' ').next().unwrap_or_default();
            left.push(Span::styled(format!("  · {count} unchanged"), dim));
            spread(left, Vec::new(), width)
        }
        TreeLineKind::File { change } => {
            left.push(Span::raw("  "));
            if look.icons {
                let (icon, tone) = file_icon(&name);
                left.push(Span::styled(
                    format!("{icon} "),
                    Style::new().fg(theme.tone(tone)),
                ));
            }
            let Some(kind) = change else {
                left.push(Span::styled(name, dim));
                return spread(left, Vec::new(), width);
            };
            let color = theme.change(kind);
            let mut marked = Style::new().fg(color);
            if kind == ChangeKind::Deleted {
                marked = marked.add_modifier(Modifier::CROSSED_OUT);
            }
            left.push(Span::styled(name, marked));

            let mut right = Vec::new();
            // The name comes first: the counts show only while it fits whole.
            let name_width: usize = left.iter().map(Span::width).sum();
            let counts = look.lines.filter(|(added, deleted)| {
                let digits = |lines: &u32| match lines {
                    0 => 0,
                    _ => lines.to_string().len() + 2,
                };
                name_width + digits(added) + digits(deleted) + 4 <= width
            });
            if let Some((added, deleted)) = counts {
                if added > 0 {
                    right.push(Span::styled(
                        format!("+{added} "),
                        Style::new().fg(theme.added),
                    ));
                }
                if deleted > 0 {
                    right.push(Span::styled(
                        format!("-{deleted} "),
                        Style::new().fg(theme.deleted),
                    ));
                }
            }
            right.push(Span::styled(
                format!(" {} ", letter(kind)),
                Style::new().fg(color).add_modifier(Modifier::BOLD),
            ));
            spread(left, right, width)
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

        let lines = tree_lines(&project_tree(&files, &changes), false, &Folds::default());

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

        let lines = tree_lines(&project_tree(&files, &changes), false, &Folds::default());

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

        let lines = tree_lines(&project_tree(&files, &changes), true, &Folds::default());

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

    /// `docs/` and `src/` with two unchanged files each, one change in `src/`.
    fn two_folders() -> Vec<TreeEntry> {
        let files = [
            "docs/guide.md",
            "docs/notes.md",
            "src/a.rs",
            "src/b.rs",
            "src/changed.rs",
        ]
        .map(PathBuf::from);
        let changes = [FileChange {
            path: PathBuf::from("src/changed.rs"),
            kind: ChangeKind::Modified,
            added_lines: 1,
            deleted_lines: 0,
        }];
        project_tree(&files, &changes)
    }

    #[test]
    fn folder_closed_by_hand_hides_its_change_and_one_opened_by_hand_lists_its_files() {
        let mut folds = Folds::default();
        folds.set(Path::new("docs"), true);
        folds.set(Path::new("src"), false);

        let lines = tree_lines(&two_folders(), false, &folds);

        assert_eq!(
            drawn(&lines),
            ["├ docs/", "│ ├ guide.md", "│ └ notes.md", "└ src/"]
        );
        assert_eq!(
            lines[3].kind,
            TreeLineKind::Directory {
                expanded: false,
                changed: 1
            }
        );
        assert_eq!(lines[1].path, Path::new("docs/guide.md"));
    }

    #[test]
    fn compact_tree_lists_every_file_of_a_folder_opened_by_hand() {
        let mut folds = Folds::default();
        folds.set(Path::new("docs"), true);

        let lines = tree_lines(&two_folders(), true, &folds);

        // `src/` opened by itself, so its unchanged files stay folded.
        assert_eq!(
            drawn(&lines),
            [
                "├ docs/",
                "│ ├ guide.md",
                "│ └ notes.md",
                "└ src/",
                "  ├ changed.rs",
                "  └ 2 unchanged files",
            ]
        );
        assert_eq!(lines[5].path, Path::new("src"));
        assert!(!lines[5].is_same_entry(&lines[3]));
    }

    #[test]
    fn compact_tree_lists_the_unchanged_files_of_the_root_once_it_is_opened_by_hand() {
        let files = ["src/a.rs", "src/changed.rs", "LICENSE", "README.md"].map(PathBuf::from);
        let changes = [FileChange {
            path: PathBuf::from("src/changed.rs"),
            kind: ChangeKind::Modified,
            added_lines: 1,
            deleted_lines: 0,
        }];
        let entries = project_tree(&files, &changes);
        let mut folds = Folds::default();
        let folded = tree_lines(&entries, true, &folds);
        assert_eq!(drawn(&folded)[3], "└ 2 unchanged files");
        assert_eq!(folded[3].path, Path::new(""));

        // The root has no row of its own: its choice goes by the empty path.
        folds.set(&folded[3].path, true);

        assert_eq!(
            drawn(&tree_lines(&entries, true, &folds)),
            [
                "├ src/",
                "│ ├ changed.rs",
                "│ └ 1 unchanged file",
                "├ LICENSE",
                "└ README.md",
            ]
        );
    }

    #[test]
    fn tree_folds_only_when_it_does_not_fit_the_room() {
        let entries = two_folders();
        let folds = Folds::default();

        // docs/, src/ and its three files.
        assert_eq!(tree(&entries, 5, &folds).len(), 5);
        assert_eq!(
            drawn(&tree(&entries, 4, &folds)),
            [
                "├ docs/",
                "└ src/",
                "  ├ changed.rs",
                "  └ 2 unchanged files"
            ]
        );
    }

    #[test]
    fn folders_that_only_hold_another_folder_share_one_row() {
        let files =
            ["backend/app/api/mcp.py", "backend/app/main.py", "README.md"].map(PathBuf::from);
        let changes = [FileChange {
            path: PathBuf::from("backend/app/api/mcp.py"),
            kind: ChangeKind::Modified,
            added_lines: 30,
            deleted_lines: 11,
        }];

        let lines = tree_lines(&project_tree(&files, &changes), false, &Folds::default());

        assert_eq!(
            drawn(&lines),
            [
                "├ backend/app/",
                "│ ├ api/",
                "│ │ └ mcp.py",
                "│ └ main.py",
                "└ README.md",
            ]
        );
        // The row stands for the innermost folder: that is the one a key or
        // a click opens and closes.
        assert_eq!(lines[0].path, PathBuf::from("backend/app"));
        assert_eq!(
            lines[0].kind,
            TreeLineKind::Directory {
                expanded: true,
                changed: 1
            }
        );
    }

    fn text(line: &Line) -> String {
        line.spans
            .iter()
            .map(|span| span.content.as_ref())
            .collect()
    }

    fn line(guides: &str, name: &str, kind: TreeLineKind) -> TreeLine {
        TreeLine {
            guides: guides.to_owned(),
            name: name.to_owned(),
            path: PathBuf::from(name),
            kind,
        }
    }

    #[test]
    fn row_shows_rules_per_level_the_change_and_its_line_counts() {
        let theme = Theme::default();
        let modified = TreeLineKind::File {
            change: Some(ChangeKind::Modified),
        };
        let folder = TreeLineKind::Directory {
            expanded: true,
            changed: 4,
        };
        let look = Look {
            lines: Some((12, 4)),
            ..Look::default()
        };

        let cases = [
            (
                line("├ ", "src/", folder),
                Look::default(),
                " ▾ src/               4 ",
            ),
            (
                line("│ └ ", "main.rs", modified),
                look,
                " │   main.rs  +12 -4  M ",
            ),
            (
                line("│ └ ", "main.rs", modified),
                Look {
                    lines: Some((0, 7)),
                    under_cursor: true,
                    ..Look::default()
                },
                "▎│   main.rs      -7  M ",
            ),
            (
                line("│ └ ", "a_rather_long_name.rs", modified),
                look,
                " │   a_rather_long_…  M ",
            ),
            (
                line("│ └ ", "3 unchanged files", TreeLineKind::Unchanged),
                Look::default(),
                " │   · 3 unchanged      ",
            ),
            (
                line("└ ", "LICENSE", TreeLineKind::File { change: None }),
                Look::default(),
                "   LICENSE              ",
            ),
        ];

        for (line, look, expected) in cases {
            assert_eq!(text(&tree_line(&line, look, 24, &theme)), expected);
        }
    }

    #[test]
    fn icons_show_the_folder_state_and_the_file_type() {
        let theme = Theme::default();
        let look = Look {
            icons: true,
            ..Look::default()
        };
        let folder = |expanded| TreeLineKind::Directory {
            expanded,
            changed: 0,
        };
        let file = TreeLineKind::File { change: None };

        let cases = [
            (line("├ ", "src/", folder(true)), " ▾ \u{f07c} src/"),
            (line("├ ", "docs/", folder(false)), " ▸ \u{f07b} docs/"),
            (line("├ ", "tools.py", file), "   \u{e606} tools.py"),
            (line("├ ", "Cargo.TOML", file), "   \u{e6b2} Cargo.TOML"),
            (line("├ ", "LICENSE", file), "   \u{e64e} LICENSE"),
        ];

        for (line, expected) in cases {
            assert_eq!(
                text(&tree_line(&line, look, 30, &theme)).trim_end(),
                expected
            );
        }
    }
}
