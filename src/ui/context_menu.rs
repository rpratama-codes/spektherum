use iced::advanced::layout::{self, Layout};
use iced::advanced::widget::tree::{self, Tree};
use iced::advanced::widget::{Operation, Widget};
use iced::advanced::{Clipboard, Shell, overlay, renderer};
use iced::widget::{Space, button, column, container, mouse_area, opaque, row, rule, stack, text};
use iced::{
    Alignment, Background, Border, Color, Element, Event, Length, Padding, Point, Rectangle,
    Renderer, Shadow, Size, Theme, Vector, mouse, window,
};

use crate::ui::message::Message;
use crate::ui::text_editing::{EditableField, TextCursorSnapshot, TextUndoHistory};
use crate::ui::typography;

const MENU_WIDTH: f32 = 196.0;
const ITEM_HEIGHT: f32 = 27.0;
const SEP_HEIGHT: f32 = 9.0;
const MENU_PAD_V: f32 = 8.0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TextContextTarget {
    /// Editable text input field (Undo, Redo, Cut, Copy, Paste, Clear, Select All).
    EditableInput {
        field: EditableField,
        text: String,
        editable: bool,
        cursor: TextCursorSnapshot,
    },
    /// Read-only technical key/value row in the `ffprobe` panel.
    InfoRow { label: String, value: String },
    /// Spectrogram canvas area with file/stream info copy options.
    Canvas {
        file_path: String,
        file_name: String,
        stream_info: String,
    },
    /// Generic read-only text anywhere in the app (menubar notices, dialogs, headers, errors).
    ReadOnlyText { text: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct ContextMenuState {
    pub window_id: window::Id,
    pub position: Point,
    pub target: TextContextTarget,
}

/// Wraps any read-only text widget so right-clicking it opens a Copy context menu.
pub fn copyable_text<'a>(
    content: impl Into<Element<'a, Message>>,
    text_to_copy: impl Into<String>,
) -> Element<'a, Message> {
    let text = text_to_copy.into();
    if text.is_empty() {
        content.into()
    } else {
        mouse_area(content)
            .on_right_press(Message::OpenTextContextMenu(
                TextContextTarget::ReadOnlyText { text },
            ))
            .into()
    }
}

/// Wraps an editable `text_input` widget so right-clicking synchronously snapshots its
/// live caret/selection state and opens Undo/Redo/Cut/Copy/Paste/Clear/Select All.
pub fn editable_text_area<'a>(
    content: impl Into<Element<'a, Message>>,
    field: EditableField,
    current_text: String,
    editable: bool,
) -> Element<'a, Message> {
    Element::new(RightClickTextInput {
        child: content.into(),
        field,
        current_text,
        editable,
    })
}

struct RightClickTextInput<'a> {
    child: Element<'a, Message>,
    field: EditableField,
    current_text: String,
    editable: bool,
}

impl<'a> Widget<Message, Theme, Renderer> for RightClickTextInput<'a> {
    fn tag(&self) -> tree::Tag {
        tree::Tag::stateless()
    }

    fn state(&self) -> tree::State {
        tree::State::None
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.child)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.child));
    }

    fn size(&self) -> Size<Length> {
        self.child.as_widget().size()
    }

    fn size_hint(&self) -> Size<Length> {
        self.child.as_widget().size_hint()
    }

    fn layout(
        &mut self,
        tree: &mut Tree,
        renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        self.child
            .as_widget_mut()
            .layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(
        &mut self,
        tree: &mut Tree,
        layout: Layout<'_>,
        renderer: &Renderer,
        operation: &mut dyn Operation,
    ) {
        self.child
            .as_widget_mut()
            .operate(&mut tree.children[0], layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) {
        if matches!(
            event,
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right))
        ) && cursor.is_over(layout.bounds())
        {
            type Paragraph = <Renderer as iced::advanced::text::Renderer>::Paragraph;
            let ti_state = tree.children[0]
                .state
                .downcast_ref::<iced::widget::text_input::State<Paragraph>>();
            let snapshot = if !ti_state.is_focused() {
                TextCursorSnapshot::Unfocused
            } else {
                let value = iced::widget::text_input::Value::new(&self.current_text);
                match ti_state.cursor().state(&value) {
                    iced::widget::text_input::cursor::State::Index(pos) => {
                        TextCursorSnapshot::Caret(pos)
                    }
                    iced::widget::text_input::cursor::State::Selection { start, end } => {
                        TextCursorSnapshot::Selection { start, end }
                    }
                }
            };

            shell.publish(Message::OpenTextContextMenu(
                TextContextTarget::EditableInput {
                    field: self.field,
                    text: self.current_text.clone(),
                    editable: self.editable,
                    cursor: snapshot,
                },
            ));
            shell.capture_event();
            return;
        }

        self.child.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &Renderer,
    ) -> mouse::Interaction {
        self.child.as_widget().mouse_interaction(
            &tree.children[0],
            layout,
            cursor,
            viewport,
            renderer,
        )
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.child.as_widget().draw(
            &tree.children[0],
            renderer,
            theme,
            style,
            layout,
            cursor,
            viewport,
        );
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &Renderer,
        viewport: &Rectangle,
        translation: Vector,
    ) -> Option<overlay::Element<'b, Message, Theme, Renderer>> {
        self.child.as_widget_mut().overlay(
            &mut tree.children[0],
            layout,
            renderer,
            viewport,
            translation,
        )
    }
}

/// Clamps the popup coordinates so the context menu stays completely inside the window.
pub fn clamp_context_menu_position(
    cursor: Point,
    window_size: Size,
    menu_width: f32,
    menu_height: f32,
) -> Point {
    let margin = 4.0;
    let max_x = (window_size.width - menu_width - margin).max(margin);
    let max_y = (window_size.height - menu_height - margin).max(margin);
    Point::new(cursor.x.clamp(margin, max_x), cursor.y.clamp(margin, max_y))
}

/// Renders the floating right-click context menu overlay.
pub fn context_menu_overlay<'a>(
    menu: &'a ContextMenuState,
    window_size: Size,
    undo_history: &TextUndoHistory,
) -> Element<'a, Message> {
    let (body, est_height): (Element<'a, Message>, f32) = match &menu.target {
        TextContextTarget::EditableInput {
            field,
            text,
            editable,
            cursor: _,
        } => {
            let has_text = !text.is_empty();
            let field = *field;
            let editable = *editable;
            let can_undo = editable && undo_history.can_undo(field);
            let can_redo = editable && undo_history.can_redo(field);
            let col = column![
                ctx_item(
                    "Undo",
                    "Ctrl+Z",
                    can_undo.then_some(Message::ContextUndo(field)),
                ),
                ctx_item(
                    "Redo",
                    "Ctrl+Y",
                    can_redo.then_some(Message::ContextRedo(field)),
                ),
                ctx_separator(),
                ctx_item(
                    "Cut",
                    "Ctrl+X",
                    (editable && has_text).then_some(Message::ContextCut(field)),
                ),
                ctx_item(
                    "Copy",
                    "Ctrl+C",
                    has_text.then_some(Message::ContextCopy(field)),
                ),
                ctx_item(
                    "Paste",
                    "Ctrl+V",
                    editable.then_some(Message::ContextRequestPaste(field)),
                ),
                ctx_item(
                    "Clear",
                    "Del",
                    (editable && has_text).then_some(Message::ContextClear(field)),
                ),
                ctx_separator(),
                ctx_item(
                    "Select All",
                    "Ctrl+A",
                    has_text.then_some(Message::ContextSelectAll(field)),
                ),
            ]
            .spacing(2);
            (
                col.into(),
                MENU_PAD_V + 7.0 * ITEM_HEIGHT + 2.0 * SEP_HEIGHT,
            )
        }
        TextContextTarget::InfoRow { label, value } => {
            let has_value = !value.is_empty();
            let row_text = format!("{label}: {value}");
            let col = column![
                ctx_item(
                    "Copy Value",
                    "Ctrl+C",
                    has_value.then_some(Message::CopyToClipboard(value.clone())),
                ),
                ctx_item(
                    "Copy Row",
                    "",
                    has_value.then_some(Message::CopyToClipboard(row_text)),
                ),
                ctx_separator(),
                ctx_item("Copy All File Info", "", Some(Message::CopyAllFileInfo)),
            ]
            .spacing(2);
            (col.into(), MENU_PAD_V + 3.0 * ITEM_HEIGHT + SEP_HEIGHT)
        }
        TextContextTarget::Canvas {
            file_path,
            file_name,
            stream_info,
        } => {
            let col = column![
                ctx_item(
                    "Copy File Path",
                    "",
                    (!file_path.is_empty()).then_some(Message::CopyToClipboard(file_path.clone())),
                ),
                ctx_item(
                    "Copy File Name",
                    "",
                    (!file_name.is_empty()).then_some(Message::CopyToClipboard(file_name.clone())),
                ),
                ctx_item(
                    "Copy Stream Info",
                    "",
                    (!stream_info.is_empty())
                        .then_some(Message::CopyToClipboard(stream_info.clone())),
                ),
                ctx_separator(),
                ctx_item("Copy All File Info", "", Some(Message::CopyAllFileInfo)),
            ]
            .spacing(2);
            (col.into(), MENU_PAD_V + 4.0 * ITEM_HEIGHT + SEP_HEIGHT)
        }
        TextContextTarget::ReadOnlyText { text } => {
            let col = column![ctx_item(
                "Copy",
                "Ctrl+C",
                (!text.is_empty()).then_some(Message::CopyToClipboard(text.clone())),
            )]
            .spacing(2);
            (col.into(), MENU_PAD_V + ITEM_HEIGHT)
        }
    };

    let pos = clamp_context_menu_position(menu.position, window_size, MENU_WIDTH, est_height);

    let card = container(body)
        .width(Length::Fixed(MENU_WIDTH))
        .padding([4, 4])
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.14, 0.15, 0.19))),
            border: Border {
                color: Color::from_rgb(0.30, 0.33, 0.40),
                width: 1.0,
                radius: 5.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.52),
                offset: Vector::new(0.0, 4.0),
                blur_radius: 12.0,
            },
            ..Default::default()
        });

    let dismiss_backdrop = mouse_area(
        container(Space::new())
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::CloseContextMenu)
    .on_right_press(Message::CloseContextMenu);

    let positioned = container(opaque(card)).padding(Padding {
        top: pos.y,
        right: 0.0,
        bottom: 0.0,
        left: pos.x,
    });

    stack![dismiss_backdrop, positioned]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

fn ctx_item<'a>(label: &'a str, shortcut: &'a str, msg: Option<Message>) -> Element<'a, Message> {
    let enabled = msg.is_some();
    let label_color = if enabled {
        typography::COLOR_PRIMARY
    } else {
        typography::COLOR_DISABLED
    };
    let shortcut_color = if enabled {
        typography::COLOR_MUTED
    } else {
        Color::from_rgb(0.36, 0.39, 0.44)
    };

    let content = row![
        text(label).size(typography::SIZE_MENU).color(label_color),
        Space::new().width(Length::Fill),
        text(shortcut)
            .size(typography::SIZE_BADGE)
            .font(typography::font_mono())
            .color(shortcut_color),
    ]
    .align_y(Alignment::Center)
    .width(Length::Fill);

    button(content)
        .width(Length::Fill)
        .padding([5, 10])
        .style(move |_theme, status| {
            let bg = if !enabled {
                None
            } else {
                match status {
                    button::Status::Hovered => {
                        Some(Background::Color(Color::from_rgb(0.23, 0.33, 0.48)))
                    }
                    button::Status::Pressed => {
                        Some(Background::Color(Color::from_rgb(0.19, 0.28, 0.41)))
                    }
                    _ => None,
                }
            };
            button::Style {
                background: bg,
                text_color: label_color,
                border: Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .on_press_maybe(msg)
        .into()
}

fn ctx_separator<'a>() -> Element<'a, Message> {
    container(rule::horizontal(1))
        .padding([3, 6])
        .width(Length::Fill)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamps_context_menu_within_window_bounds() {
        let win = Size::new(640.0, 480.0);
        // Normal interior position unchanged
        assert_eq!(
            clamp_context_menu_position(Point::new(100.0, 120.0), win, 196.0, 150.0),
            Point::new(100.0, 120.0)
        );
        // Bottom-right corner clamps cleanly inside window
        assert_eq!(
            clamp_context_menu_position(Point::new(630.0, 470.0), win, 196.0, 150.0),
            Point::new(440.0, 326.0)
        );
        // Negative / tiny coordinates clamp to margin
        assert_eq!(
            clamp_context_menu_position(Point::new(-10.0, 0.0), win, 196.0, 150.0),
            Point::new(4.0, 4.0)
        );
    }
}
