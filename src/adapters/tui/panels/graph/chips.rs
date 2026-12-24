use crate::adapters::tui::panels::fit;
use crate::app::{Label, LabelKind};

/// A branch or tag name ready to be drawn next to its commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chip {
    pub text: String,
    /// `None` for the `+N` counter of the labels that did not fit.
    pub kind: Option<LabelKind>,
}

/// Lays the labels of a commit out in `width` columns. Whatever does not
/// fit is replaced by a `+N` counter, and a single label that is too long
/// on its own is cut.
pub fn chips(labels: &[Label], width: usize) -> Vec<Chip> {
    let mut chips: Vec<Chip> = Vec::new();

    for (position, label) in labels.iter().enumerate() {
        let after = labels.len() - position - 1;
        // Room the counter would need if the labels after this one are dropped.
        let reserve = if after > 0 {
            counter(after).len() + 1
        } else {
            0
        };
        let separator = usize::from(!chips.is_empty());
        let text = text_of(label, usize::MAX);

        if total_width(&chips) + separator + text.chars().count() + reserve <= width {
            chips.push(Chip {
                text,
                kind: Some(label.kind),
            });
            continue;
        }

        if chips.is_empty() {
            chips.push(Chip {
                text: text_of(label, width.saturating_sub(reserve)),
                kind: Some(label.kind),
            });
        }
        let hidden = labels.len() - chips.len();
        if hidden > 0 {
            chips.push(Chip {
                text: counter(hidden),
                kind: None,
            });
        }
        break;
    }

    chips
}

/// Columns the chips take, with one space between each.
pub fn total_width(chips: &[Chip]) -> usize {
    let text: usize = chips.iter().map(|chip| chip.text.chars().count()).sum();
    text + chips.len().saturating_sub(1)
}

fn counter(hidden: usize) -> String {
    format!("+{hidden}")
}

/// Local branches and tags are drawn as filled chips, so they carry a
/// space on each side; remote branches are plain colored text.
fn text_of(label: &Label, width: usize) -> String {
    let name = if label.is_head {
        format!("* {}", label.name)
    } else {
        label.name.clone()
    };
    match label.kind {
        LabelKind::RemoteBranch => fit(&name, width),
        LabelKind::LocalBranch | LabelKind::Tag => {
            format!(" {} ", fit(&name, width.saturating_sub(2)))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn label(name: &str, kind: LabelKind, is_head: bool) -> Label {
        Label {
            name: name.to_owned(),
            kind,
            is_head,
        }
    }

    fn texts(chips: &[Chip]) -> Vec<&str> {
        chips.iter().map(|chip| chip.text.as_str()).collect()
    }

    fn release_labels() -> Vec<Label> {
        vec![
            label("main", LabelKind::LocalBranch, true),
            label("origin/main", LabelKind::RemoteBranch, false),
            label("v0.2.0", LabelKind::Tag, false),
        ]
    }

    #[test]
    fn every_label_is_shown_when_there_is_room() {
        let chips = chips(&release_labels(), 40);

        assert_eq!(texts(&chips), [" * main ", "origin/main", " v0.2.0 "]);
        assert_eq!(chips[2].kind, Some(LabelKind::Tag));
        assert_eq!(total_width(&chips), 8 + 1 + 11 + 1 + 8);
    }

    #[test]
    fn labels_that_do_not_fit_become_a_counter() {
        let chips = chips(&release_labels(), 16);

        assert_eq!(texts(&chips), [" * main ", "+2"]);
        assert_eq!(chips[1].kind, None);
        assert!(total_width(&chips) <= 16);
    }

    #[test]
    fn single_label_longer_than_the_column_is_cut() {
        let labels = [label("feature/graph-render", LabelKind::LocalBranch, false)];

        let chips = chips(&labels, 12);

        assert_eq!(texts(&chips), [" feature/g… "]);
        assert_eq!(total_width(&chips), 12);
    }

    #[test]
    fn commit_without_labels_has_no_chips() {
        assert!(chips(&[], 24).is_empty());
    }
}
