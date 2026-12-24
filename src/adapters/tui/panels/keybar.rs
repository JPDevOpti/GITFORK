use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::Style;
use ratatui::text::Span;

use super::{Panel, spread};
use crate::adapters::tui::theme::Theme;

/// A key, or a pair of keys, and what it does.
type Hint = (&'static str, &'static str);

/// What the keys do right now, which decides the hints to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    /// The diff of a file is open: the keys scroll it or close it.
    Reading,
    /// A search is being typed: every printable key is text.
    Typing,
    /// The usual keys. `searching` is true while a search is kept to move
    /// between its matches.
    Browsing { focus: Panel, searching: bool },
}

/// Keys that work whatever panel is focused. Keep in sync with `keymap`.
const ALWAYS: [Hint; 11] = [
    ("j/k", "move"),
    ("g/G", "first/last"),
    ("ctrl+d/u", "page"),
    ("/", "search"),
    ("0-5", "panels"),
    ("tab", "next panel"),
    ("</>", "width"),
    ("+/-", "height"),
    ("[/]", "side columns"),
    ("f5", "reload"),
    ("o", "open project"),
];
const TYPING: [Hint; 3] = [
    ("enter", "keep match"),
    ("esc", "back to start"),
    ("backspace", "erase"),
];
const READING: [Hint; 4] = [
    ("j/k", "scroll"),
    ("g/G", "first/last"),
    ("ctrl+d/u", "page"),
    ("esc", "close"),
];
const SEARCHING: [Hint; 2] = [("n/N", "next/previous match"), ("esc", "end search")];
const QUIT: Hint = ("q", "quit");

/// Keys that act on the cursor row of `focus`.
fn of_panel(focus: Panel) -> &'static [Hint] {
    match focus {
        Panel::Branches | Panel::Versions => &[("enter", "go to commit")],
        Panel::Files => &[("enter", "diff")],
        Panel::Explorer => &[("enter", "open/close"), ("h/l", "close/open")],
        Panel::Graph | Panel::Status => &[],
    }
}

/// The keys available right now: those of the moment first, since the end of
/// the line is what a narrow screen cuts. Quit stays in view at the right.
pub fn render(frame: &mut Frame, area: Rect, keys: Keys, theme: &Theme) {
    let (hints, quit): (Vec<Hint>, Option<Hint>) = match keys {
        // `q` closes the diff instead of quitting.
        Keys::Reading => (READING.to_vec(), None),
        // `q` is a character of the query while typing.
        Keys::Typing => (TYPING.to_vec(), None),
        Keys::Browsing { focus, searching } => {
            let searching = if searching { &SEARCHING[..] } else { &[] };
            ([of_panel(focus), searching, &ALWAYS].concat(), Some(QUIT))
        }
    };

    let spans = |(key, label): Hint| {
        [
            Span::styled(format!(" {key}"), Style::new().fg(theme.accent)),
            Span::styled(format!(" {label}  "), Style::new().fg(theme.dim)),
        ]
    };
    let left = hints.into_iter().flat_map(spans).collect();
    let right = quit.into_iter().flat_map(spans).collect();
    frame.render_widget(spread(left, right, usize::from(area.width)), area);
}
