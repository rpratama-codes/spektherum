use iced::keyboard::{self, Key, Modifiers};
use iced::window;

use crate::ui::message::Message;

pub fn handle_runtime_event(ev: iced::Event) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::Resized(size)) => Some(Message::WindowResized(size)),
        iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            modifiers,
            ..
        }) => Some(Message::KeyPressed {
            key,
            modified_key,
            modifiers,
        }),
        _ => None,
    }
}

pub fn map_shortcut(
    key: Key,
    modified_key: Key,
    modifiers: Modifiers,
    modal_open: bool,
) -> Option<Message> {
    if key == Key::Named(keyboard::key::Named::Escape) && modal_open {
        return Some(Message::CloseModal);
    }

    if key == Key::Named(keyboard::key::Named::F1) {
        return if modifiers.shift() {
            Some(Message::OpenAbout)
        } else {
            Some(Message::OpenHelp)
        };
    }

    if modifiers.control() && !modifiers.alt() {
        if let Key::Character(c) = key.as_ref() {
            return match c.to_ascii_lowercase().as_str() {
                "o" => Some(Message::OpenFileDialog),
                "s" => Some(Message::SaveFileDialog),
                "e" => Some(Message::OpenPreferences),
                "q" => Some(Message::Quit),
                _ => None,
            };
        }
        return None;
    }

    if modal_open || modifiers.alt() || modifiers.logo() {
        return None;
    }

    if let Key::Character(c) = modified_key.as_ref() {
        return match c {
            "c" => Some(Message::NextChannel),
            "C" => Some(Message::PrevChannel),
            "f" => Some(Message::NextWindowFn),
            "F" => Some(Message::PrevWindowFn),
            "l" => Some(Message::IncLowerRange),
            "L" => Some(Message::DecLowerRange),
            "p" => Some(Message::NextPalette),
            "P" => Some(Message::PrevPalette),
            "s" => Some(Message::NextStream),
            "S" => Some(Message::PrevStream),
            "u" => Some(Message::IncUpperRange),
            "U" => Some(Message::DecUpperRange),
            "w" => Some(Message::IncFftBits),
            "W" => Some(Message::DecFftBits),
            _ => None,
        };
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maps_ctrl_and_modal_shortcuts() {
        let ctrl = Modifiers::CTRL;
        assert!(matches!(
            map_shortcut(
                Key::Character("o".into()),
                Key::Character("o".into()),
                ctrl,
                false
            ),
            Some(Message::OpenFileDialog)
        ));
        assert!(matches!(
            map_shortcut(
                Key::Named(keyboard::key::Named::Escape),
                Key::Named(keyboard::key::Named::Escape),
                Modifiers::empty(),
                true
            ),
            Some(Message::CloseModal)
        ));
        assert!(
            map_shortcut(
                Key::Character("p".into()),
                Key::Character("p".into()),
                Modifiers::empty(),
                true
            )
            .is_none()
        );
    }

    #[test]
    fn maps_analysis_hotkeys() {
        assert!(matches!(
            map_shortcut(
                Key::Character("p".into()),
                Key::Character("p".into()),
                Modifiers::empty(),
                false
            ),
            Some(Message::NextPalette)
        ));
        assert!(matches!(
            map_shortcut(
                Key::Character("p".into()),
                Key::Character("P".into()),
                Modifiers::SHIFT,
                false
            ),
            Some(Message::PrevPalette)
        ));
    }
}
