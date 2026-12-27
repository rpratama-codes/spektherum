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
                Key::Character("S".into()),
                Key::Character("S".into()),
                ctrl,
                false
            ),
            Some(Message::SaveFileDialog)
        ));
        assert!(matches!(
            map_shortcut(
                Key::Character("e".into()),
                Key::Character("e".into()),
                ctrl,
                false
            ),
            Some(Message::OpenPreferences)
        ));
        assert!(matches!(
            map_shortcut(
                Key::Character("q".into()),
                Key::Character("q".into()),
                ctrl,
                false
            ),
            Some(Message::Quit)
        ));
        assert!(
            map_shortcut(
                Key::Character("o".into()),
                Key::Character("o".into()),
                Modifiers::CTRL | Modifiers::ALT,
                false
            )
            .is_none()
        );

        let f1 = Key::Named(keyboard::key::Named::F1);
        assert!(matches!(
            map_shortcut(f1.clone(), f1.clone(), Modifiers::empty(), false),
            Some(Message::OpenHelp)
        ));
        assert!(matches!(
            map_shortcut(f1.clone(), f1, Modifiers::SHIFT, false),
            Some(Message::OpenAbout)
        ));

        let esc = Key::Named(keyboard::key::Named::Escape);
        assert!(matches!(
            map_shortcut(esc.clone(), esc.clone(), Modifiers::empty(), true),
            Some(Message::CloseModal)
        ));
        assert!(map_shortcut(esc.clone(), esc, Modifiers::empty(), false).is_none());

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
    fn maps_all_analysis_hotkeys_and_ignores_alt_logo() {
        type ShortcutCheck = (&'static str, fn(&Message) -> bool);
        let cases: &[ShortcutCheck] = &[
            ("c", |m| matches!(m, Message::NextChannel)),
            ("C", |m| matches!(m, Message::PrevChannel)),
            ("f", |m| matches!(m, Message::NextWindowFn)),
            ("F", |m| matches!(m, Message::PrevWindowFn)),
            ("l", |m| matches!(m, Message::IncLowerRange)),
            ("L", |m| matches!(m, Message::DecLowerRange)),
            ("p", |m| matches!(m, Message::NextPalette)),
            ("P", |m| matches!(m, Message::PrevPalette)),
            ("s", |m| matches!(m, Message::NextStream)),
            ("S", |m| matches!(m, Message::PrevStream)),
            ("u", |m| matches!(m, Message::IncUpperRange)),
            ("U", |m| matches!(m, Message::DecUpperRange)),
            ("w", |m| matches!(m, Message::IncFftBits)),
            ("W", |m| matches!(m, Message::DecFftBits)),
        ];

        for &(ch, check) in cases {
            let mods = if ch.chars().all(char::is_uppercase) {
                Modifiers::SHIFT
            } else {
                Modifiers::empty()
            };
            let msg = map_shortcut(
                Key::Character(ch.to_ascii_lowercase().into()),
                Key::Character(ch.into()),
                mods,
                false,
            )
            .unwrap_or_else(|| panic!("expected shortcut for {ch}"));
            assert!(check(&msg), "unexpected message for {ch}: {msg:?}");
        }

        assert!(
            map_shortcut(
                Key::Character("p".into()),
                Key::Character("p".into()),
                Modifiers::ALT,
                false
            )
            .is_none()
        );
        assert!(
            map_shortcut(
                Key::Character("p".into()),
                Key::Character("p".into()),
                Modifiers::LOGO,
                false
            )
            .is_none()
        );
    }

    #[test]
    fn handle_runtime_event_filters_relevant_events() {
        let resized = iced::Event::Window(window::Event::Resized(iced::Size::new(800.0, 600.0)));
        assert!(matches!(
            handle_runtime_event(resized),
            Some(Message::WindowResized(s)) if s.width == 800.0 && s.height == 600.0
        ));

        let dropped = iced::Event::Window(window::Event::FileDropped(std::path::PathBuf::from(
            "a.flac",
        )));
        assert!(matches!(
            handle_runtime_event(dropped),
            Some(Message::FileDropped(p)) if p == std::path::Path::new("a.flac")
        ));

        let unfocused = iced::Event::Window(window::Event::Unfocused);
        assert!(handle_runtime_event(unfocused).is_none());
    }
}
