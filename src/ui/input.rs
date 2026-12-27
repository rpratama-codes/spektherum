use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use iced::keyboard::{self, Key, Modifiers};
use iced::{Point, mouse, window};

use crate::ui::message::Message;

static LAST_CURSOR_BITS: AtomicU64 = AtomicU64::new(0);
static LAST_CURSOR_WINDOW: Mutex<Option<window::Id>> = Mutex::new(None);

fn store_cursor_position(window_id: window::Id, pos: Point) {
    let packed = ((pos.x.to_bits() as u64) << 32) | (pos.y.to_bits() as u64);
    LAST_CURSOR_BITS.store(packed, Ordering::Relaxed);
    if let Ok(mut slot) = LAST_CURSOR_WINDOW.lock() {
        *slot = Some(window_id);
    }
}

/// Returns the most recently observed window-space cursor position without
/// triggering extra Iced update/view cycles on every pointer move.
pub fn last_cursor_position() -> Point {
    let packed = LAST_CURSOR_BITS.load(Ordering::Relaxed);
    let x = f32::from_bits((packed >> 32) as u32);
    let y = f32::from_bits(packed as u32);
    Point::new(x, y)
}

/// Returns the window ID that last received a pointer move event.
pub fn last_cursor_window() -> Option<window::Id> {
    LAST_CURSOR_WINDOW.lock().ok().and_then(|slot| *slot)
}

fn is_undo_redo_key(ev: &iced::Event) -> bool {
    if let iced::Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, .. }) = ev
        && modifiers.control()
        && !modifiers.alt()
        && let Key::Character(c) = key.as_ref()
    {
        return matches!(c.to_ascii_lowercase().as_str(), "z" | "y");
    }
    false
}

pub fn handle_runtime_event_with_status(
    ev: iced::Event,
    status: iced::event::Status,
    window_id: window::Id,
) -> Option<Message> {
    if let iced::Event::Mouse(mouse::Event::CursorMoved { position }) = ev {
        store_cursor_position(window_id, position);
        return None;
    }
    if matches!(ev, iced::Event::Keyboard(_))
        && status == iced::event::Status::Captured
        && !is_undo_redo_key(&ev)
    {
        return None;
    }
    handle_runtime_event(ev, window_id)
}

pub fn handle_runtime_event(ev: iced::Event, window_id: window::Id) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::Resized(size)) => {
            Some(Message::WindowResized(window_id, size))
        }
        iced::Event::Window(window::Event::FileHovered(_)) => Some(Message::FileHovered),
        iced::Event::Window(window::Event::FilesHoveredLeft) => Some(Message::FilesHoveredLeft),
        iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            modifiers,
            ..
        }) => Some(Message::KeyPressed {
            window_id,
            key,
            modified_key,
            modifiers,
        }),
        _ => None,
    }
}

pub fn handle_splitter_drag_event(ev: iced::Event) -> Option<Message> {
    match ev {
        iced::Event::Mouse(mouse::Event::CursorMoved { position }) => {
            Some(Message::SplitterMoved(position.y))
        }
        iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left))
        | iced::Event::Window(window::Event::Unfocused) => Some(Message::EndSplitterDrag),
        _ => None,
    }
}

pub fn map_shortcut(
    key: Key,
    modified_key: Key,
    modifiers: Modifiers,
    in_dialog: bool,
) -> Option<Message> {
    if key == Key::Named(keyboard::key::Named::Escape) && in_dialog {
        return Some(Message::CloseDialog);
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
                "s" if modifiers.shift() => Some(Message::RequestSaveMetadata),
                "s" => Some(Message::SaveFileDialog),
                "e" => Some(Message::OpenPreferences),
                "q" => Some(Message::Quit),
                "z" if modifiers.shift() => Some(Message::UndoRedoActiveField { redo: true }),
                "z" => Some(Message::UndoRedoActiveField { redo: false }),
                "y" => Some(Message::UndoRedoActiveField { redo: true }),
                _ => None,
            };
        }
        return None;
    }

    if in_dialog || modifiers.alt() || modifiers.logo() {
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
                Key::Character("s".into()),
                Key::Character("S".into()),
                Modifiers::CTRL | Modifiers::SHIFT,
                false
            ),
            Some(Message::RequestSaveMetadata)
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
        assert!(matches!(
            map_shortcut(
                Key::Character("z".into()),
                Key::Character("z".into()),
                ctrl,
                false
            ),
            Some(Message::UndoRedoActiveField { redo: false })
        ));
        assert!(matches!(
            map_shortcut(
                Key::Character("y".into()),
                Key::Character("y".into()),
                ctrl,
                false
            ),
            Some(Message::UndoRedoActiveField { redo: true })
        ));
        assert!(matches!(
            map_shortcut(
                Key::Character("z".into()),
                Key::Character("Z".into()),
                Modifiers::CTRL | Modifiers::SHIFT,
                true
            ),
            Some(Message::UndoRedoActiveField { redo: true })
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
            Some(Message::CloseDialog)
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
        let wid = window::Id::unique();
        let resized = iced::Event::Window(window::Event::Resized(iced::Size::new(800.0, 600.0)));
        assert!(matches!(
            handle_runtime_event(resized, wid),
            Some(Message::WindowResized(id, s)) if id == wid && s.width == 800.0 && s.height == 600.0
        ));

        let dropped = iced::Event::Window(window::Event::FileDropped(std::path::PathBuf::from(
            "a.flac",
        )));
        assert!(matches!(
            handle_runtime_event(dropped, wid),
            Some(Message::FileDropped(p)) if p == std::path::Path::new("a.flac")
        ));

        let hovered = iced::Event::Window(window::Event::FileHovered(std::path::PathBuf::from(
            "a.flac",
        )));
        assert!(matches!(
            handle_runtime_event(hovered, wid),
            Some(Message::FileHovered)
        ));

        let hover_left = iced::Event::Window(window::Event::FilesHoveredLeft);
        assert!(matches!(
            handle_runtime_event(hover_left, wid),
            Some(Message::FilesHoveredLeft)
        ));

        let unfocused = iced::Event::Window(window::Event::Unfocused);
        assert!(handle_runtime_event(unfocused, wid).is_none());
    }

    #[test]
    fn handle_splitter_drag_event_tracks_move_release_and_unfocus() {
        let moved = iced::Event::Mouse(mouse::Event::CursorMoved {
            position: iced::Point::new(120.0, 340.0),
        });
        assert!(matches!(
            handle_splitter_drag_event(moved),
            Some(Message::SplitterMoved(y)) if (y - 340.0).abs() < f32::EPSILON
        ));

        let released = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left));
        assert!(matches!(
            handle_splitter_drag_event(released),
            Some(Message::EndSplitterDrag)
        ));

        let right_released = iced::Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Right));
        assert!(handle_splitter_drag_event(right_released).is_none());

        let unfocused = iced::Event::Window(window::Event::Unfocused);
        assert!(matches!(
            handle_splitter_drag_event(unfocused),
            Some(Message::EndSplitterDrag)
        ));
    }
}
