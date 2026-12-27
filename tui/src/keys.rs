//! What the terminal calls a key, in the words of the engine.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use rustvim_engine::Key;

/// The keys that one event stands for. None if the engine has no such key.
pub fn of(event: KeyEvent) -> Vec<Key> {
    let control = event.modifiers.contains(KeyModifiers::CONTROL);
    let shift = event.modifiers.contains(KeyModifiers::SHIFT);
    let key = match event.code {
        // A terminal sends CTRL with ] ^ _ and a blank as bytes that crossterm calls by these names.
        KeyCode::Char(c) if control => Key::Ctrl(match c {
            ' ' => '@',
            '4' => '\\',
            '5' => ']',
            '6' => '^',
            '7' => '_',
            c => c.to_ascii_lowercase(),
        }),
        KeyCode::Char(c) => Key::Char(c),
        KeyCode::Esc => Key::Esc,
        KeyCode::Enter => Key::Enter,
        KeyCode::Backspace => Key::Backspace,
        KeyCode::Delete => Key::Delete,
        KeyCode::Tab => Key::Tab,
        KeyCode::Insert => Key::Insert,
        KeyCode::Up => Key::Up,
        KeyCode::Down => Key::Down,
        KeyCode::Left if control => Key::CtrlLeft,
        KeyCode::Left if shift => Key::ShiftLeft,
        KeyCode::Left => Key::Left,
        KeyCode::Right if control => Key::CtrlRight,
        KeyCode::Right if shift => Key::ShiftRight,
        KeyCode::Right => Key::Right,
        KeyCode::Home if control => Key::CtrlHome,
        KeyCode::Home => Key::Home,
        KeyCode::End if control => Key::CtrlEnd,
        KeyCode::End => Key::End,
        _ => return Vec::new(),
    };
    // An Escape and a key right behind it arrive as one key with ALT. Neovim takes them apart too where it has no use for that.
    let fast = matches!(
        key,
        Key::Char(_) | Key::Ctrl(_) | Key::Enter | Key::Backspace | Key::Tab
    );
    if fast && event.modifiers.contains(KeyModifiers::ALT) {
        vec![Key::Esc, key]
    } else {
        vec![key]
    }
}
