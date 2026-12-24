use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::panels::Panel;

/// What a key press asks the application to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    Focus(Panel),
    FocusNext,
    FocusPrevious,
}

pub fn action_for(key: &KeyEvent) -> Option<Action> {
    match key.code {
        KeyCode::Char('c') if key.modifiers.contains(KeyModifiers::CONTROL) => Some(Action::Quit),
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Tab => Some(Action::FocusNext),
        KeyCode::BackTab => Some(Action::FocusPrevious),
        KeyCode::Char(digit) => digit
            .to_digit(10)
            .and_then(|number| Panel::from_number(number as u8))
            .map(Action::Focus),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(code: KeyCode) -> KeyEvent {
        KeyEvent::new(code, KeyModifiers::NONE)
    }

    #[test]
    fn q_and_ctrl_c_quit() {
        assert_eq!(action_for(&press(KeyCode::Char('q'))), Some(Action::Quit));
        assert_eq!(
            action_for(&KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
            Some(Action::Quit)
        );
    }

    #[test]
    fn plain_c_does_not_quit() {
        assert_eq!(action_for(&press(KeyCode::Char('c'))), None);
    }

    #[test]
    fn digits_focus_the_panel_with_that_number() {
        assert_eq!(
            action_for(&press(KeyCode::Char('0'))),
            Some(Action::Focus(Panel::Graph))
        );
        assert_eq!(
            action_for(&press(KeyCode::Char('5'))),
            Some(Action::Focus(Panel::Explorer))
        );
    }

    #[test]
    fn digit_without_a_panel_does_nothing() {
        assert_eq!(action_for(&press(KeyCode::Char('6'))), None);
    }

    #[test]
    fn tab_and_shift_tab_cycle_focus() {
        assert_eq!(action_for(&press(KeyCode::Tab)), Some(Action::FocusNext));
        assert_eq!(
            action_for(&press(KeyCode::BackTab)),
            Some(Action::FocusPrevious)
        );
    }
}
