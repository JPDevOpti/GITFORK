use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::layout::Resize;
use super::panels::Panel;

/// What a key press asks the application to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    Quit,
    Focus(Panel),
    FocusNext,
    FocusPrevious,
    /// Move within the focused panel: the selected commit in the graph, the
    /// cursor row in a panel that lists rows.
    SelectNext,
    SelectPrevious,
    SelectFirst,
    SelectLast,
    PageDown,
    PageUp,
    /// Resize the focused panel.
    Resize(Resize),
    /// Show the list of projects to switch to another one.
    OpenProjects,
    /// Act on the cursor row of the focused panel, or accept what is open,
    /// such as the project list.
    Confirm,
    /// Dismiss what is open.
    Cancel,
    /// Read the repository again.
    Reload,
    /// Open, close or flip the folder under the cursor of the Explorer.
    OpenFolder,
    CloseFolder,
    ToggleFolder,
}

pub fn action_for(key: &KeyEvent) -> Option<Action> {
    let control = key.modifiers.contains(KeyModifiers::CONTROL);
    match key.code {
        KeyCode::Char('c') if control => Some(Action::Quit),
        KeyCode::Char('d') if control => Some(Action::PageDown),
        KeyCode::Char('u') if control => Some(Action::PageUp),
        // Plain `r` is kept for the Commands menu.
        KeyCode::Char('r') if control => Some(Action::Reload),
        KeyCode::F(5) => Some(Action::Reload),
        KeyCode::Char('q') => Some(Action::Quit),
        KeyCode::Char('o') => Some(Action::OpenProjects),
        KeyCode::Enter => Some(Action::Confirm),
        KeyCode::Esc => Some(Action::Cancel),
        KeyCode::Char('j') | KeyCode::Down => Some(Action::SelectNext),
        KeyCode::Char('k') | KeyCode::Up => Some(Action::SelectPrevious),
        KeyCode::Char('g') | KeyCode::Home => Some(Action::SelectFirst),
        KeyCode::Char('G') | KeyCode::End => Some(Action::SelectLast),
        KeyCode::PageDown => Some(Action::PageDown),
        KeyCode::PageUp => Some(Action::PageUp),
        KeyCode::Char(' ') => Some(Action::ToggleFolder),
        KeyCode::Char('l') | KeyCode::Right => Some(Action::OpenFolder),
        KeyCode::Char('h') | KeyCode::Left => Some(Action::CloseFolder),
        KeyCode::Char('>') => Some(Action::Resize(Resize::Wider)),
        KeyCode::Char('<') => Some(Action::Resize(Resize::Narrower)),
        // `=` is `+` without Shift on most keyboards.
        KeyCode::Char('+' | '=') => Some(Action::Resize(Resize::Taller)),
        KeyCode::Char('-') => Some(Action::Resize(Resize::Shorter)),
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

    fn press(code: KeyCode) -> Option<Action> {
        action_for(&KeyEvent::new(code, KeyModifiers::NONE))
    }

    fn control(character: char) -> Option<Action> {
        action_for(&KeyEvent::new(
            KeyCode::Char(character),
            KeyModifiers::CONTROL,
        ))
    }

    #[test]
    fn q_and_ctrl_c_quit() {
        assert_eq!(press(KeyCode::Char('q')), Some(Action::Quit));
        assert_eq!(control('c'), Some(Action::Quit));
    }

    #[test]
    fn plain_c_does_not_quit() {
        assert_eq!(press(KeyCode::Char('c')), None);
    }

    #[test]
    fn digits_focus_the_panel_with_that_number() {
        assert_eq!(press(KeyCode::Char('0')), Some(Action::Focus(Panel::Graph)));
        assert_eq!(
            press(KeyCode::Char('5')),
            Some(Action::Focus(Panel::Explorer))
        );
    }

    #[test]
    fn digit_without_a_panel_does_nothing() {
        assert_eq!(press(KeyCode::Char('6')), None);
    }

    #[test]
    fn tab_and_shift_tab_cycle_focus() {
        assert_eq!(press(KeyCode::Tab), Some(Action::FocusNext));
        assert_eq!(press(KeyCode::BackTab), Some(Action::FocusPrevious));
    }

    #[test]
    fn vim_keys_and_arrows_move_within_the_focused_panel() {
        let cases = [
            (KeyCode::Char('j'), Action::SelectNext),
            (KeyCode::Down, Action::SelectNext),
            (KeyCode::Char('k'), Action::SelectPrevious),
            (KeyCode::Up, Action::SelectPrevious),
            (KeyCode::Char('g'), Action::SelectFirst),
            (KeyCode::Home, Action::SelectFirst),
            (KeyCode::Char('G'), Action::SelectLast),
            (KeyCode::End, Action::SelectLast),
            (KeyCode::PageDown, Action::PageDown),
            (KeyCode::PageUp, Action::PageUp),
        ];

        for (code, action) in cases {
            assert_eq!(press(code), Some(action), "{code:?}");
        }
    }

    #[test]
    fn angle_brackets_and_plus_minus_resize_the_focused_panel() {
        let cases = [
            ('>', Resize::Wider),
            ('<', Resize::Narrower),
            ('+', Resize::Taller),
            ('=', Resize::Taller),
            ('-', Resize::Shorter),
        ];

        for (character, resize) in cases {
            assert_eq!(
                press(KeyCode::Char(character)),
                Some(Action::Resize(resize)),
                "{character}"
            );
        }
    }

    #[test]
    fn space_toggles_a_folder_and_h_and_l_close_and_open_it() {
        let cases = [
            (KeyCode::Char(' '), Action::ToggleFolder),
            (KeyCode::Char('l'), Action::OpenFolder),
            (KeyCode::Right, Action::OpenFolder),
            (KeyCode::Char('h'), Action::CloseFolder),
            (KeyCode::Left, Action::CloseFolder),
        ];

        for (code, action) in cases {
            assert_eq!(press(code), Some(action), "{code:?}");
        }
    }

    #[test]
    fn ctrl_r_and_f5_reload_and_plain_r_stays_free_for_the_commands_menu() {
        assert_eq!(control('r'), Some(Action::Reload));
        assert_eq!(press(KeyCode::F(5)), Some(Action::Reload));
        assert_eq!(press(KeyCode::Char('r')), None);
    }

    #[test]
    fn o_opens_the_project_list_and_enter_and_esc_answer_it() {
        assert_eq!(press(KeyCode::Char('o')), Some(Action::OpenProjects));
        assert_eq!(press(KeyCode::Enter), Some(Action::Confirm));
        assert_eq!(press(KeyCode::Esc), Some(Action::Cancel));
    }

    #[test]
    fn ctrl_d_and_ctrl_u_move_one_page() {
        assert_eq!(control('d'), Some(Action::PageDown));
        assert_eq!(control('u'), Some(Action::PageUp));
    }
}
