use iced::widget::{Space, button, checkbox, column, container, image, opaque, row, rule, text};
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::config::Preferences;
use crate::ui::message::Message;
use crate::ui::widgets::toolbar_button;
use crate::{PACKAGE_NAME, PACKAGE_VERSION};

pub fn preferences_modal<'a>(prefs: &Preferences) -> Element<'a, Message> {
    let content = column![
        text("Preferences").size(18).color(Color::WHITE),
        rule::horizontal(1),
        text("General")
            .size(14)
            .color(Color::from_rgb(0.85, 0.88, 0.92)),
        checkbox(prefs.hide_full_path)
            .label("Show filename only")
            .on_toggle(Message::ToggleHideFullPath),
        checkbox(prefs.show_detailed_description)
            .label("Show detailed description (FFT size & window function)")
            .on_toggle(Message::ToggleShowDetailedDesc),
        Space::new().height(8),
        row![
            Space::new().width(Length::Fill),
            button(text("OK").size(13))
                .padding([6, 18])
                .on_press(Message::CloseModal),
        ],
    ]
    .spacing(12)
    .width(Length::Fixed(380.0));

    modal_card(content.into())
}

pub fn about_modal<'a>(icon_handle: &image::Handle) -> Element<'a, Message> {
    let header = row![
        image(icon_handle.clone()).width(48).height(48),
        column![
            text(format!("{PACKAGE_NAME} {PACKAGE_VERSION}"))
                .size(19)
                .color(Color::WHITE),
            text("Spektherum - Acoustic Spectrum Analyser (Rust + Iced)")
                .size(13)
                .color(Color::from_rgb(0.78, 0.80, 0.84)),
        ]
        .spacing(3),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let shortcuts = "\
Shortcuts:
  Ctrl+O / Ctrl+S  Open audio / Save PNG
  Ctrl+E           Preferences
  F1 / Shift+F1    Online manual / About
  p / P            Cycle palette (Spectrum, SoX, Mono)
  f / F            Cycle window (Hann, Hamming, Blackman-Harris)
  w / W            Increase / decrease FFT window size
  l / L, u / U     Adjust lower / upper dBFS dynamic range
  c / C, s / S     Switch audio channel / audio stream";

    let content = column![
        header,
        rule::horizontal(1),
        text("Copyright (c) 2026 rpratama-codes.\nDerived from Spek-X (Mike Wang) and Spek (Alexander Kojevnikov).")
            .size(12)
            .color(Color::from_rgb(0.76, 0.78, 0.82)),
        container(
            text(shortcuts)
                .size(11.5)
                .color(Color::from_rgb(0.82, 0.85, 0.90))
        )
        .padding(10)
        .width(Length::Fill)
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.08, 0.09, 0.11))),
            border: Border {
                color: Color::from_rgb(0.22, 0.24, 0.28),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        }),
        row![
            toolbar_button("Spektherum Website", Message::OpenWebsite),
            Space::new().width(Length::Fill),
            button(text("Close").size(13))
                .padding([6, 18])
                .on_press(Message::CloseModal),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12)
    .width(Length::Fixed(440.0));

    modal_card(content.into())
}

pub fn modal_backdrop<'a>(modal: Element<'a, Message>) -> Element<'a, Message> {
    opaque(
        container(modal)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_theme| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.62))),
                ..Default::default()
            }),
    )
}

fn modal_card<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding(18)
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.13, 0.14, 0.17))),
            border: Border {
                color: Color::from_rgb(0.32, 0.35, 0.42),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        })
        .into()
}
