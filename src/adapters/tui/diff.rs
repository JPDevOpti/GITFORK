//! The modal that shows the diff of one file.

use ratatui::Frame;
use ratatui::layout::{Position, Rect};
use ratatui::style::{Modifier, Style};
use ratatui::text::Line;
use ratatui::widgets::{Block, BorderType, Clear};

use super::panels::fit;
use super::theme::Theme;

/// Columns and rows kept free around the modal.
const MARGIN: u16 = 2;
/// Columns a tab advances to, as `git diff` shows them in a terminal.
const TAB_WIDTH: usize = 8;

/// What a line of a unified diff is, which decides its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LineKind {
    /// What comes before the first hunk of a file: names, modes, object ids.
    Header,
    /// `@@ -1,4 +1,5 @@`: where the lines that follow are in both files.
    Hunk,
    Added,
    Removed,
    Context,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Diff {
    /// The file and what it is compared in: a commit, or the working tree.
    title: String,
    lines: Vec<(LineKind, String)>,
    /// Why the diff could not be read, shown in its place.
    error: Option<String>,
    /// First line drawn.
    scroll: usize,
    /// Where the modal was drawn last, to read mouse clicks, and how many
    /// lines it had room for: one page.
    area: Rect,
    page: usize,
}

impl Diff {
    /// `read` is the unified diff as text, or why it could not be read.
    pub fn new(title: String, read: Result<String, String>) -> Self {
        let (lines, error) = match read {
            Ok(text) => (lines(&text), None),
            Err(error) => (Vec::new(), Some(error)),
        };
        Self {
            title,
            lines,
            error,
            scroll: 0,
            area: Rect::default(),
            page: 0,
        }
    }

    /// Moves the view `rows` down, or up when negative, stopping once the
    /// first or the last line is in view.
    pub fn scroll_by(&mut self, rows: isize) {
        self.scroll = self.scroll.saturating_add_signed(rows).min(self.furthest());
    }

    /// Moves the view by as many lines as the modal shows.
    pub fn page_by(&mut self, pages: isize) {
        self.scroll_by(pages * self.page.max(1) as isize);
    }

    pub fn scroll_to_start(&mut self) {
        self.scroll = 0;
    }

    pub fn scroll_to_end(&mut self) {
        self.scroll = self.furthest();
    }

    /// The scroll that puts the last line at the bottom of the modal.
    fn furthest(&self) -> usize {
        self.lines.len().saturating_sub(self.page.max(1))
    }

    /// True when `at` is on the modal, border included.
    pub fn contains(&self, at: Position) -> bool {
        self.area.contains(at)
    }

    /// Draws the modal centered on `screen`, as tall as the diff needs and
    /// the screen allows.
    pub fn render(&mut self, frame: &mut Frame, screen: Rect, theme: &Theme) {
        let dim = Style::new().fg(theme.dim);
        // A diff without lines still has one row, for the message.
        let wanted = self.lines.len().max(1).saturating_add(2);
        let width = screen.width.saturating_sub(MARGIN * 2);
        let height = screen
            .height
            .saturating_sub(MARGIN * 2)
            .min(u16::try_from(wanted).unwrap_or(u16::MAX));
        self.area = Rect::new(
            screen.x + (screen.width - width) / 2,
            screen.y + (screen.height - height) / 2,
            width,
            height,
        );

        let mut block = Block::bordered()
            .border_type(BorderType::Rounded)
            .border_style(Style::new().fg(theme.accent))
            .title(format!(
                " {} ",
                fit(&self.title, usize::from(width.saturating_sub(4)))
            ))
            .title_style(Style::new().fg(theme.accent).add_modifier(Modifier::BOLD))
            .title_bottom(Line::styled(" j/k scroll · esc close ", dim))
            .style(Style::new().bg(theme.background).fg(theme.text));
        let inner = block.inner(self.area);
        self.page = usize::from(inner.height);
        self.scroll = self.scroll.min(self.furthest());
        let end = (self.scroll + self.page).min(self.lines.len());
        if self.lines.len() > self.page {
            // How far the view has come: the last line it shows.
            let position = format!(" {end}/{} ", self.lines.len());
            block = block.title_bottom(Line::styled(position, dim).right_aligned());
        }
        frame.render_widget(Clear, self.area);
        frame.render_widget(block, self.area);
        if inner.is_empty() {
            return;
        }

        let message = match &self.error {
            Some(error) => Some(Line::styled(
                format!(" {error}"),
                Style::new().fg(theme.deleted),
            )),
            None if self.lines.is_empty() => Some(Line::styled(" no differences to show", dim)),
            None => None,
        };
        if let Some(message) = message {
            frame.render_widget(message, inner);
            return;
        }

        let text_width = usize::from(inner.width);
        for (offset, (kind, text)) in self.lines[self.scroll..end].iter().enumerate() {
            let rect = Rect::new(inner.x, inner.y + offset as u16, inner.width, 1);
            let style = match kind {
                LineKind::Header => dim,
                LineKind::Hunk => {
                    // A band across the modal, so the eye finds each hunk.
                    frame.render_widget(Block::new().style(Style::new().bg(theme.selection)), rect);
                    Style::new().fg(theme.accent).add_modifier(Modifier::BOLD)
                }
                LineKind::Added => Style::new().fg(theme.added),
                LineKind::Removed => Style::new().fg(theme.deleted),
                LineKind::Context => Style::new(),
            };
            frame.render_widget(Line::styled(fit(text, text_width), style), rect);
        }
    }
}

/// Splits a unified diff into lines and says what each of them is. Tabs
/// become spaces, since a terminal cell holds one character.
pub fn lines(text: &str) -> Vec<(LineKind, String)> {
    let mut in_hunk = false;
    text.lines()
        .map(|line| {
            let kind = if line.starts_with("diff --git ") {
                in_hunk = false;
                LineKind::Header
            } else if line.starts_with("@@") {
                in_hunk = true;
                LineKind::Hunk
            } else if !in_hunk {
                // `---` and `+++` name the two files here. Inside a hunk the
                // same characters start a line that was removed or added.
                LineKind::Header
            } else {
                match line.chars().next() {
                    Some('+') => LineKind::Added,
                    Some('-') => LineKind::Removed,
                    _ => LineKind::Context,
                }
            };
            (kind, expand_tabs(line.trim_end_matches('\r')))
        })
        .collect()
}

/// `line` with each tab replaced by the spaces that reach the next tab stop.
/// The first column is the marker of the diff, so stops count after it.
fn expand_tabs(line: &str) -> String {
    let mut expanded = String::with_capacity(line.len());
    for character in line.chars() {
        if character == '\t' {
            let column = expanded.chars().count().saturating_sub(1);
            expanded.push_str(&" ".repeat(TAB_WIDTH - column % TAB_WIDTH));
        } else {
            expanded.push(character);
        }
    }
    expanded
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "\
diff --git a/notes.sql b/notes.sql
index 1111111..2222222 100644
--- a/notes.sql
+++ b/notes.sql
@@ -1,4 +1,4 @@ create table
 select 1;
--- a comment that was removed
+++ a line that starts with two pluses
\\ No newline at end of file
";

    fn kinds(text: &str) -> Vec<LineKind> {
        lines(text).into_iter().map(|(kind, _)| kind).collect()
    }

    #[test]
    fn lines_are_told_apart_by_where_they_are_and_how_they_start() {
        use LineKind::{Added, Context, Header, Hunk, Removed};

        assert_eq!(
            kinds(DIFF),
            [
                Header, Header, Header, Header, Hunk, Context, Removed, Added, Context
            ]
        );
        assert_eq!(lines(DIFF)[6].1, "--- a comment that was removed");
    }

    #[test]
    fn second_file_starts_with_its_own_header() {
        let text = "\
diff --git a/one b/one
--- a/one
+++ b/one
@@ -1 +1 @@
-old
+new
diff --git a/two b/two
new file mode 100644
--- /dev/null
+++ b/two
@@ -0,0 +1 @@
+added
";

        let kinds = kinds(text);

        assert_eq!(kinds[4..6], [LineKind::Removed, LineKind::Added]);
        assert_eq!(kinds[6..10], [LineKind::Header; 4]);
        assert_eq!(kinds[10..], [LineKind::Hunk, LineKind::Added]);
    }

    #[test]
    fn text_before_any_hunk_is_header_and_no_text_has_no_lines() {
        assert_eq!(
            kinds("Binary files a/logo.png and b/logo.png differ\n"),
            [LineKind::Header]
        );
        assert!(lines("").is_empty());
    }

    #[test]
    fn tabs_reach_the_next_stop_counted_after_the_marker() {
        let text = "@@ -1 +1 @@\n+\tindented\n \tab\tc\r\n";

        let lines = lines(text);

        assert_eq!(lines[1].1, "+        indented");
        assert_eq!(lines[2].1, "         ab      c");
    }

    fn numbered(count: usize) -> Diff {
        let text: String = (1..=count).map(|line| format!(" line {line}\n")).collect();
        let mut diff = Diff::new("file".to_owned(), Ok(format!("@@ -1 +1 @@\n{text}")));
        // As if drawn in a modal with room for ten lines.
        diff.page = 10;
        diff
    }

    #[test]
    fn view_scrolls_and_stops_with_the_last_line_at_the_bottom() {
        let mut diff = numbered(29);

        diff.scroll_by(-1);
        assert_eq!(diff.scroll, 0);
        diff.scroll_by(3);
        assert_eq!(diff.scroll, 3);
        diff.page_by(1);
        assert_eq!(diff.scroll, 13);
        diff.page_by(1);
        assert_eq!(diff.scroll, 20, "thirty lines, ten in view");
        diff.page_by(-1);
        assert_eq!(diff.scroll, 10);
        diff.scroll_to_end();
        assert_eq!(diff.scroll, 20);
        diff.scroll_to_start();
        assert_eq!(diff.scroll, 0);
    }

    #[test]
    fn diff_that_fits_does_not_scroll() {
        let mut diff = numbered(5);

        diff.scroll_by(3);
        diff.page_by(1);
        diff.scroll_to_end();

        assert_eq!(diff.scroll, 0);
    }

    #[test]
    fn diff_that_could_not_be_read_has_no_lines_and_keeps_the_reason() {
        let mut diff = Diff::new("file".to_owned(), Err("could not read: gone".to_owned()));

        diff.scroll_by(5);

        assert!(diff.lines.is_empty());
        assert_eq!(diff.scroll, 0);
        assert_eq!(diff.error.as_deref(), Some("could not read: gone"));
    }
}
