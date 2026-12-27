use iced::widget::{Space, button, container, row, text};
use iced::{Alignment, Background, Border, Color, Element, Length};

use crate::core::palette::Palette;
use crate::core::pipeline::WindowFunction;
use crate::ui::message::Message;
use crate::{PACKAGE_NAME, PACKAGE_VERSION};

pub const TOOLBAR_HEIGHT: f32 = 38.0;
pub const STATUSBAR_HEIGHT: f32 = 24.0;

pub struct ToolbarState {
    pub palette: Palette,
    pub window_function: WindowFunction,
    pub fft_bits: u32,
    pub channels: usize,
    pub channel: usize,
    pub streams: usize,
    pub stream: usize,
}

pub fn toolbar<'a>(state: ToolbarState) -> Element<'a, Message> {
    let mut bar = row![
        toolbar_button("Open", Message::OpenFileDialog),
        toolbar_button("Save PNG", Message::SaveFileDialog),
        toolbar_button("Preferences", Message::OpenPreferences),
    ]
    .spacing(6)
    .align_y(Alignment::Center);

    bar = bar.push(Space::new().width(10));
    bar = bar.push(chip_button(
        format!("Palette: {}", state.palette.name()),
        Message::NextPalette,
    ));
    bar = bar.push(chip_button(
        format!("Window: {}", state.window_function.name()),
        Message::NextWindowFn,
    ));
    bar = bar.push(chip_button(
        format!("FFT: {}", 1usize << state.fft_bits),
        Message::IncFftBits,
    ));

    if state.channels > 1 {
        bar = bar.push(chip_button(
            format!("Ch: {}/{}", state.channel + 1, state.channels),
            Message::NextChannel,
        ));
    }
    if state.streams > 1 {
        bar = bar.push(chip_button(
            format!("Stream: {}/{}", state.stream + 1, state.streams),
            Message::NextStream,
        ));
    }

    bar = bar.push(Space::new().width(Length::Fill));
    bar = bar.push(toolbar_button("Help", Message::OpenHelp));
    bar = bar.push(toolbar_button("About", Message::OpenAbout));

    container(bar)
        .width(Length::Fill)
        .height(Length::Fixed(TOOLBAR_HEIGHT))
        .padding([4, 8])
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.11, 0.12, 0.14))),
            border: Border {
                color: Color::from_rgb(0.22, 0.23, 0.26),
                width: 0.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        })
        .into()
}

pub fn statusbar<'a>(
    status_notice: Option<&str>,
    is_loading: bool,
    lrange: i32,
    urange: i32,
) -> Element<'a, Message> {
    let left_text = if let Some(notice) = status_notice {
        notice.to_string()
    } else if is_loading {
        "Analyzing audio stream...".to_string()
    } else {
        format!(
            "dB: {lrange}..{urange}  |  Keys: [p] Palette  [f] Window  [w] FFT  [l/u] dB  [c] Ch  [s] Stream"
        )
    };

    let content = row![
        text(left_text)
            .size(11)
            .color(Color::from_rgb(0.72, 0.74, 0.78)),
        Space::new().width(Length::Fill),
        text(format!("{PACKAGE_NAME} {PACKAGE_VERSION}"))
            .size(11)
            .color(Color::from_rgb(0.55, 0.58, 0.62)),
    ]
    .align_y(Alignment::Center);

    container(content)
        .width(Length::Fill)
        .height(Length::Fixed(STATUSBAR_HEIGHT))
        .padding([3, 10])
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.08, 0.09, 0.11))),
            ..Default::default()
        })
        .into()
}

pub fn toolbar_button(label: &str, msg: Message) -> Element<'_, Message> {
    button(text(label).size(12.5))
        .padding([5, 10])
        .style(button::secondary)
        .on_press(msg)
        .into()
}

pub fn chip_button(label: String, msg: Message) -> Element<'static, Message> {
    button(text(label).size(11.5))
        .padding([4, 8])
        .style(|_theme, status| {
            let bg = match status {
                button::Status::Hovered => Color::from_rgb(0.24, 0.26, 0.31),
                button::Status::Pressed => Color::from_rgb(0.18, 0.20, 0.24),
                _ => Color::from_rgb(0.17, 0.19, 0.23),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: Color::from_rgb(0.90, 0.92, 0.95),
                border: Border {
                    color: Color::from_rgb(0.28, 0.30, 0.36),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(msg)
        .into()
}
