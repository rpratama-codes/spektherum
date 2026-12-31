use iced::widget::{Space, column, container, mouse_area, row};
#[cfg(not(target_os = "macos"))]
use iced::widget::{button, opaque, rule, stack, text};
use iced::{Alignment, Background, Color, Element, Length, Padding};
#[cfg(not(target_os = "macos"))]
use iced::{Border, Shadow, Vector};

use crate::core::palette::Palette;
use crate::core::pipeline::WindowFunction;
#[cfg(not(target_os = "macos"))]
use crate::core::pipeline::{MAX_FFT_BITS, MAX_RANGE, MIN_FFT_BITS, MIN_RANGE};
use crate::ui::context_menu::TextContextTarget;
use crate::ui::message::{ActiveMenu, Message};
use crate::ui::typography;

pub const MENUBAR_HEIGHT: f32 = 30.0;

const BAR_LEFT_PAD: f32 = 6.0;
#[cfg(not(target_os = "macos"))]
const MENU_BTN_SPACING: f32 = 2.0;
#[cfg(not(target_os = "macos"))]
const FILE_BTN_W: f32 = 44.0;
#[cfg(not(target_os = "macos"))]
const VIEW_BTN_W: f32 = 48.0;
#[cfg(not(target_os = "macos"))]
const ANALYSIS_BTN_W: f32 = 68.0;
#[cfg(not(target_os = "macos"))]
const HELP_BTN_W: f32 = 48.0;
#[cfg(not(target_os = "macos"))]
const DROPDOWN_WIDTH: f32 = 236.0;

pub struct MenubarState<'a> {
    pub active_menu: ActiveMenu,
    pub palette: Palette,
    pub window_function: WindowFunction,
    pub fft_bits: u32,
    pub lrange: i32,
    pub urange: i32,
    pub channels: usize,
    pub channel: usize,
    pub streams: usize,
    pub stream: usize,
    pub show_file_info: bool,
    pub can_save_spectrogram: bool,
    pub can_save_metadata: bool,
    pub metadata_dirty: bool,
    pub is_loading: bool,
    pub status_notice: Option<&'a str>,
}

pub fn menubar<'a>(state: &MenubarState<'a>) -> Element<'a, Message> {
    let (right_text, right_color) = if let Some(notice) = state.status_notice {
        (notice.to_string(), typography::COLOR_WARNING)
    } else if state.is_loading {
        (
            "Analyzing audio stream...".to_string(),
            typography::COLOR_ACCENT,
        )
    } else {
        (
            format!(
                "{}  ·  {}  ·  FFT {}  ·  {}..{} dB",
                state.palette.name(),
                state.window_function.name(),
                1usize << state.fft_bits,
                state.lrange,
                state.urange,
            ),
            typography::COLOR_MUTED,
        )
    };

    let right_area: Element<'a, Message> = {
        let right_copy = right_text.clone();
        let right_label = mouse_area(typography::caption(right_text).color(right_color))
            .on_right_press(Message::OpenTextContextMenu(
                TextContextTarget::ReadOnlyText { text: right_copy },
            ));
        let strip = row![Space::new().width(Length::Fill), right_label]
            .width(Length::Fill)
            .align_y(Alignment::Center);

        if state.active_menu != ActiveMenu::None {
            mouse_area(strip).on_press(Message::CloseMenu).into()
        } else {
            strip.into()
        }
    };

    #[cfg(not(target_os = "macos"))]
    let bar_row = {
        let menu_buttons = row![
            top_menu_button("File", ActiveMenu::File, FILE_BTN_W, state.active_menu),
            top_menu_button("View", ActiveMenu::View, VIEW_BTN_W, state.active_menu),
            top_menu_button(
                "Analysis",
                ActiveMenu::Analysis,
                ANALYSIS_BTN_W,
                state.active_menu,
            ),
            top_menu_button("Help", ActiveMenu::Help, HELP_BTN_W, state.active_menu),
        ]
        .spacing(MENU_BTN_SPACING)
        .align_y(Alignment::Center);

        row![menu_buttons, right_area]
            .spacing(8)
            .align_y(Alignment::Center)
            .width(Length::Fill)
            .height(Length::Fill)
    };

    #[cfg(target_os = "macos")]
    let bar_row = row![right_area]
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .height(Length::Fill);

    let bar = container(bar_row)
        .width(Length::Fill)
        .height(Length::Fixed(MENUBAR_HEIGHT - 1.0))
        .padding(Padding {
            top: 2.0,
            right: 10.0,
            bottom: 2.0,
            left: BAR_LEFT_PAD,
        })
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.11, 0.12, 0.14))),
            ..Default::default()
        });

    column![bar, menu_hairline()]
        .width(Length::Fill)
        .height(Length::Fixed(MENUBAR_HEIGHT))
        .into()
}

#[cfg(target_os = "macos")]
pub fn menu_dropdown_overlay<'a>(_state: &MenubarState<'a>) -> Option<Element<'a, Message>> {
    None
}

#[cfg(not(target_os = "macos"))]
pub fn menu_dropdown_overlay<'a>(state: &MenubarState<'a>) -> Option<Element<'a, Message>> {
    if state.active_menu == ActiveMenu::None {
        return None;
    }

    let (x_offset, dropdown_body) = match state.active_menu {
        ActiveMenu::None => return None,
        ActiveMenu::File => (BAR_LEFT_PAD, file_menu_items(state)),
        ActiveMenu::View => (
            BAR_LEFT_PAD + FILE_BTN_W + MENU_BTN_SPACING,
            view_menu_items(state),
        ),
        ActiveMenu::Analysis => (
            BAR_LEFT_PAD + FILE_BTN_W + MENU_BTN_SPACING + VIEW_BTN_W + MENU_BTN_SPACING,
            analysis_menu_items(state),
        ),
        ActiveMenu::Help => (
            BAR_LEFT_PAD
                + FILE_BTN_W
                + MENU_BTN_SPACING
                + VIEW_BTN_W
                + MENU_BTN_SPACING
                + ANALYSIS_BTN_W
                + MENU_BTN_SPACING,
            help_menu_items(),
        ),
    };

    let card = container(dropdown_body)
        .width(Length::Fixed(DROPDOWN_WIDTH))
        .padding([4, 4])
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.14, 0.15, 0.18))),
            border: Border {
                color: Color::from_rgb(0.28, 0.30, 0.36),
                width: 1.0,
                radius: 5.0.into(),
            },
            shadow: Shadow {
                color: Color::from_rgba(0.0, 0.0, 0.0, 0.45),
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
    .on_press(Message::CloseMenu);

    let positioned_menu = container(opaque(card)).padding(Padding {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: x_offset,
    });

    let below_menubar = stack![dismiss_backdrop, positioned_menu]
        .width(Length::Fill)
        .height(Length::Fill);

    Some(
        column![Space::new().height(MENUBAR_HEIGHT), below_menubar]
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
    )
}

#[cfg(not(target_os = "macos"))]
fn file_menu_items<'a>(state: &MenubarState<'a>) -> Element<'a, Message> {
    let save_meta_label = if state.metadata_dirty {
        "Save Metadata... •"
    } else {
        "Save Metadata..."
    };

    column![
        menu_item("Open...", "Ctrl+O", Some(Message::OpenFileDialog)),
        menu_item(
            save_meta_label,
            "Ctrl+Shift+S",
            state
                .can_save_metadata
                .then_some(Message::RequestSaveMetadata),
        ),
        menu_item(
            "Save Spectrogram...",
            "Ctrl+S",
            state
                .can_save_spectrogram
                .then_some(Message::SaveFileDialog),
        ),
        menu_separator(),
        menu_item("Preferences...", "Ctrl+E", Some(Message::OpenPreferences)),
        menu_separator(),
        menu_item("Quit", "Ctrl+Q", Some(Message::Quit)),
    ]
    .spacing(2)
    .into()
}

#[cfg(not(target_os = "macos"))]
fn view_menu_items<'a>(state: &MenubarState<'a>) -> Element<'a, Message> {
    let pal_label = |p: Palette| {
        if state.palette == p {
            format!("✓  {}", p.name())
        } else {
            format!("    {}", p.name())
        }
    };

    let info_label = if state.show_file_info {
        "✓  File Information Panel"
    } else {
        "    File Information Panel"
    };

    column![
        menu_section_header("Palette"),
        menu_item(
            pal_label(Palette::Spektherum),
            "",
            Some(Message::SetPalette(Palette::Spektherum)),
        ),
        menu_item(
            pal_label(Palette::Spectrum),
            "",
            Some(Message::SetPalette(Palette::Spectrum)),
        ),
        menu_item(
            pal_label(Palette::Sox),
            "",
            Some(Message::SetPalette(Palette::Sox)),
        ),
        menu_item(
            pal_label(Palette::Mono),
            "",
            Some(Message::SetPalette(Palette::Mono)),
        ),
        menu_separator(),
        menu_section_header(format!(
            "Dynamic Range ({}..{} dB)",
            state.lrange, state.urange
        )),
        menu_item(
            "Upper Limit +1 dB",
            "u",
            (state.urange < MAX_RANGE).then_some(Message::IncUpperRange),
        ),
        menu_item(
            "Upper Limit -1 dB",
            "U",
            (state.urange > state.lrange + 1).then_some(Message::DecUpperRange),
        ),
        menu_item(
            "Lower Limit +1 dB",
            "l",
            (state.lrange < state.urange - 1).then_some(Message::IncLowerRange),
        ),
        menu_item(
            "Lower Limit -1 dB",
            "L",
            (state.lrange > MIN_RANGE).then_some(Message::DecLowerRange),
        ),
        menu_separator(),
        menu_item(info_label, "", Some(Message::ToggleFileInfoPanel)),
    ]
    .spacing(2)
    .into()
}

#[cfg(not(target_os = "macos"))]
fn analysis_menu_items<'a>(state: &MenubarState<'a>) -> Element<'a, Message> {
    let wf_label = |wf: WindowFunction| {
        if state.window_function == wf {
            format!("✓  {}", wf.name())
        } else {
            format!("    {}", wf.name())
        }
    };

    let ch_text = if state.channels > 0 {
        format!("Next Channel ({}/{})", state.channel + 1, state.channels)
    } else {
        "Next Channel".to_string()
    };
    let st_text = if state.streams > 0 {
        format!("Next Stream ({}/{})", state.stream + 1, state.streams)
    } else {
        "Next Stream".to_string()
    };

    column![
        menu_section_header("Window Function"),
        menu_item(
            wf_label(WindowFunction::Hann),
            "",
            Some(Message::SetWindowFn(WindowFunction::Hann)),
        ),
        menu_item(
            wf_label(WindowFunction::Hamming),
            "",
            Some(Message::SetWindowFn(WindowFunction::Hamming)),
        ),
        menu_item(
            wf_label(WindowFunction::BlackmanHarris),
            "",
            Some(Message::SetWindowFn(WindowFunction::BlackmanHarris)),
        ),
        menu_separator(),
        menu_section_header(format!("FFT Size ({})", 1usize << state.fft_bits)),
        menu_item(
            "Increase FFT Size",
            "w",
            (state.fft_bits < MAX_FFT_BITS).then_some(Message::IncFftBits),
        ),
        menu_item(
            "Decrease FFT Size",
            "W",
            (state.fft_bits > MIN_FFT_BITS).then_some(Message::DecFftBits),
        ),
        menu_separator(),
        menu_item(
            ch_text,
            "c",
            (state.channels > 1).then_some(Message::NextChannel),
        ),
        menu_item(
            "Previous Channel",
            "C",
            (state.channels > 1).then_some(Message::PrevChannel),
        ),
        menu_item(
            st_text,
            "s",
            (state.streams > 1).then_some(Message::NextStream),
        ),
        menu_item(
            "Previous Stream",
            "S",
            (state.streams > 1).then_some(Message::PrevStream),
        ),
    ]
    .spacing(2)
    .into()
}

#[cfg(not(target_os = "macos"))]
fn help_menu_items<'a>() -> Element<'a, Message> {
    column![
        menu_item("Online Manual", "F1", Some(Message::OpenHelp)),
        menu_separator(),
        menu_item("About Spektherum", "Shift+F1", Some(Message::OpenAbout)),
    ]
    .spacing(2)
    .into()
}

#[cfg(not(target_os = "macos"))]
fn top_menu_button<'a>(
    label: &'a str,
    menu: ActiveMenu,
    width: f32,
    active_menu: ActiveMenu,
) -> Element<'a, Message> {
    let is_open = active_menu == menu;
    let btn_font = if is_open {
        typography::font_medium()
    } else {
        typography::font_regular()
    };
    let btn = button(
        container(text(label).size(typography::SIZE_CONTROL).font(btn_font))
            .width(Length::Fill)
            .center_x(Length::Fill),
    )
    .width(Length::Fixed(width))
    .padding([4, 6])
    .style(move |_theme, status| {
        let bg = if is_open {
            Some(Background::Color(Color::from_rgb(0.22, 0.25, 0.31)))
        } else {
            match status {
                button::Status::Hovered => {
                    Some(Background::Color(Color::from_rgb(0.18, 0.20, 0.25)))
                }
                button::Status::Pressed => {
                    Some(Background::Color(Color::from_rgb(0.22, 0.25, 0.31)))
                }
                _ => None,
            }
        };
        button::Style {
            background: bg,
            text_color: if is_open {
                Color::WHITE
            } else {
                Color::from_rgb(0.88, 0.90, 0.94)
            },
            border: Border {
                radius: 4.0.into(),
                ..Default::default()
            },
            ..Default::default()
        }
    })
    .on_press(Message::ToggleMenu(menu));

    mouse_area(btn).on_enter(Message::HoverMenu(menu)).into()
}

#[cfg(not(target_os = "macos"))]
fn menu_item<'a>(
    label: impl Into<String>,
    shortcut: &'a str,
    msg: Option<Message>,
) -> Element<'a, Message> {
    let enabled = msg.is_some();
    let label_color = if enabled {
        typography::COLOR_PRIMARY
    } else {
        typography::COLOR_DISABLED
    };
    let shortcut_color = if enabled {
        typography::COLOR_MUTED
    } else {
        Color::from_rgb(0.38, 0.41, 0.46)
    };

    let content = row![
        text(label.into())
            .size(typography::SIZE_MENU)
            .color(label_color),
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

#[cfg(not(target_os = "macos"))]
fn menu_section_header<'a>(title: impl Into<String>) -> Element<'a, Message> {
    container(typography::group_heading(title.into()).color(typography::COLOR_MUTED))
        .padding([3, 10])
        .width(Length::Fill)
        .into()
}

#[cfg(not(target_os = "macos"))]
fn menu_separator<'a>() -> Element<'a, Message> {
    container(rule::horizontal(1))
        .padding([3, 6])
        .width(Length::Fill)
        .into()
}

fn menu_hairline<'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.21, 0.23, 0.28))),
            ..Default::default()
        })
        .into()
}
