//! Optional Vim mode for the pad editor.
//!
//! `text` and `state` are a pure, UI-free core (text + byte offsets in,
//! edits/selection/commands out); `decode_key` maps GPUI keystrokes onto it.
//! The wiring into the editor lives in `pad.rs`.

mod state;
pub mod text;
#[cfg(test)]
mod tests;

pub use state::{Command, Key, Mode, Vim};
#[cfg(test)]
pub use state::Register;

use gpui_kit::Keystroke;

/// Decode a keystroke for the vim core. `None` = not a vim key; let it through
/// (app shortcuts such as ctrl-q / ctrl-, and clipboard keys keep working).
pub fn decode_key(keystroke: &Keystroke) -> Option<Key> {
    let m = &keystroke.modifiers;
    if m.control && !m.alt && !m.platform && !m.function {
        return match keystroke.key.as_str() {
            "r" => Some(Key::CtrlR),
            "[" => Some(Key::Esc),
            _ => None,
        };
    }
    if m.control || m.alt || m.platform || m.function {
        return None;
    }
    Some(match keystroke.key.as_str() {
        "escape" => Key::Esc,
        "enter" => Key::Enter,
        "backspace" => Key::Backspace,
        "left" => Key::Left,
        "right" => Key::Right,
        "up" => Key::Up,
        "down" => Key::Down,
        "delete" => Key::Char('x'),
        "home" => Key::Char('0'),
        "end" => Key::Char('$'),
        "space" => Key::Char(' '),
        // Swallowed in Normal/Visual (no vim meaning, must not edit).
        "tab" => Key::Char('\t'),
        _ => {
            let s = keystroke.key_char.as_deref().unwrap_or(&keystroke.key);
            let mut chars = s.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) if m.shift && keystroke.key_char.is_none() => {
                    Key::Char(c.to_uppercase().next().unwrap_or(c))
                }
                (Some(c), None) => Key::Char(c),
                _ => return None,
            }
        }
    })
}
