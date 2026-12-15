use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

/// On Windows, AltGr arrives as Ctrl+Alt. Treat those as plain characters so
/// keyboards that need AltGr for @, [, {, # and friends can still type them.
pub fn normalize(mut key: KeyEvent) -> KeyEvent {
    let altgr = KeyModifiers::CONTROL | KeyModifiers::ALT;
    if matches!(key.code, KeyCode::Char(_)) && key.modifiers.contains(altgr) {
        key.modifiers.remove(altgr);
    }
    key
}

pub fn ctrl(key: &KeyEvent) -> bool {
    key.modifiers.contains(KeyModifiers::CONTROL)
}
