use std::fmt;
use std::path::{Path, PathBuf};

use iced::overlay::menu;
use iced::widget::{
    Space, button, checkbox, column, container, image, pick_list, row, rule, scrollable, text,
    text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Shadow, Size, Vector};

use crate::config::{
    DEFAULT_EXPORT_NAME_TEMPLATE, Preferences, default_documents_dir, ensure_export_extension,
    expand_tilde_path,
};
use crate::core::audio::normalize_metadata_key;
use crate::render::ExportImageFormat;
use crate::ui::context_menu::{copyable_text, editable_text_area};
use crate::ui::info_panel::EditableTag;
use crate::ui::message::{ActiveDialog, Message};
use crate::ui::text_editing::EditableField;
use crate::ui::typography;
use crate::{PACKAGE_NAME, PACKAGE_VERSION};

/// Returns the native OS title bar text and initial/min window sizing for each dialog window.
pub fn dialog_window_spec(kind: ActiveDialog) -> (&'static str, Size, Option<Size>, bool) {
    match kind {
        ActiveDialog::Preferences => (
            "Preferences - Spektherum",
            Size::new(540.0, 455.0),
            Some(Size::new(460.0, 390.0)),
            true,
        ),
        ActiveDialog::SaveSpectrogram => (
            "Save Spectrogram - Spektherum",
            Size::new(580.0, 445.0),
            Some(Size::new(500.0, 380.0)),
            true,
        ),
        ActiveDialog::About => (
            "About Spektherum",
            Size::new(480.0, 395.0),
            Some(Size::new(440.0, 350.0)),
            false,
        ),
        ActiveDialog::ConfirmSaveMetadata => (
            "Save Metadata Warning - Spektherum",
            Size::new(490.0, 295.0),
            Some(Size::new(440.0, 260.0)),
            false,
        ),
        ActiveDialog::None => ("Spektherum", Size::new(480.0, 360.0), None, false),
    }
}

pub const MIN_EXPORT_DIMENSION: u32 = 200;
pub const MAX_EXPORT_DIMENSION: u32 = 8192;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportResolutionOption {
    Canvas(u32, u32),
    Hd,
    FullHd,
    Qhd,
    Uhd4k,
    Custom,
}

impl ExportResolutionOption {
    pub fn options_for_canvas(canvas_dims: (u32, u32)) -> [Self; 6] {
        let cw = canvas_dims
            .0
            .clamp(MIN_EXPORT_DIMENSION, MAX_EXPORT_DIMENSION);
        let ch = canvas_dims
            .1
            .clamp(MIN_EXPORT_DIMENSION, MAX_EXPORT_DIMENSION);
        [
            Self::Canvas(cw, ch),
            Self::Hd,
            Self::FullHd,
            Self::Qhd,
            Self::Uhd4k,
            Self::Custom,
        ]
    }

    pub fn dimensions(self) -> Option<(u32, u32)> {
        match self {
            Self::Canvas(w, h) => Some((w, h)),
            Self::Hd => Some((1280, 720)),
            Self::FullHd => Some((1920, 1080)),
            Self::Qhd => Some((2560, 1440)),
            Self::Uhd4k => Some((3840, 2160)),
            Self::Custom => None,
        }
    }

    pub fn from_dimensions(
        dims: Option<(u32, u32)>,
        canvas_dims: (u32, u32),
        prefer_custom: bool,
    ) -> Self {
        if prefer_custom {
            return Self::Custom;
        }
        let cw = canvas_dims
            .0
            .clamp(MIN_EXPORT_DIMENSION, MAX_EXPORT_DIMENSION);
        let ch = canvas_dims
            .1
            .clamp(MIN_EXPORT_DIMENSION, MAX_EXPORT_DIMENSION);
        match dims {
            Some((w, h)) if (w, h) == (cw, ch) => Self::Canvas(cw, ch),
            Some((1280, 720)) => Self::Hd,
            Some((1920, 1080)) => Self::FullHd,
            Some((2560, 1440)) => Self::Qhd,
            Some((3840, 2160)) => Self::Uhd4k,
            _ => Self::Custom,
        }
    }
}

impl fmt::Display for ExportResolutionOption {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Canvas(w, h) => write!(f, "Canvas ({w}×{h})"),
            Self::Hd => write!(f, "HD (1280×720)"),
            Self::FullHd => write!(f, "Full HD (1920×1080)"),
            Self::Qhd => write!(f, "QHD (2560×1440)"),
            Self::Uhd4k => write!(f, "4K UHD (3840×2160)"),
            Self::Custom => write!(f, "Custom"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExportDialogState {
    pub format: ExportImageFormat,
    pub width_input: String,
    pub height_input: String,
    pub directory: String,
    pub filename: String,
    pub filename_manually_edited: bool,
    pub use_custom_resolution: bool,
}

impl ExportDialogState {
    pub fn validated_dimensions(&self) -> Result<(u32, u32), &'static str> {
        let w = self
            .width_input
            .trim()
            .parse::<u32>()
            .map_err(|_| "Width must be a whole number (200–8192).")?;
        let h = self
            .height_input
            .trim()
            .parse::<u32>()
            .map_err(|_| "Height must be a whole number (200–8192).")?;
        if !(MIN_EXPORT_DIMENSION..=MAX_EXPORT_DIMENSION).contains(&w)
            || !(MIN_EXPORT_DIMENSION..=MAX_EXPORT_DIMENSION).contains(&h)
        {
            return Err("Resolution must be between 200 and 8192 pixels.");
        }
        Ok((w, h))
    }

    pub fn output_path(&self) -> PathBuf {
        let dir = if self.directory.trim().is_empty() {
            default_documents_dir()
        } else {
            expand_tilde_path(&self.directory)
        };
        let filename = ensure_export_extension(&self.filename, self.format);
        dir.join(filename)
    }
}

pub fn preferences_dialog<'a>(prefs: &Preferences, name_preview: String) -> Element<'a, Message> {
    let default_dir_hint = default_documents_dir().display().to_string();

    let dir_input = editable_text_area(
        text_input(&default_dir_hint, &prefs.export_dir)
            .id(EditableField::PrefExportDirectory.widget_id())
            .size(typography::SIZE_INPUT)
            .padding([5, 8])
            .width(Length::Fill)
            .style(modal_input_style)
            .on_input(Message::PrefExportDirChanged),
        EditableField::PrefExportDirectory,
        prefs.export_dir.clone(),
        true,
    );

    let name_input = editable_text_area(
        text_input(DEFAULT_EXPORT_NAME_TEMPLATE, &prefs.export_name_template)
            .id(EditableField::PrefExportNameTemplate.widget_id())
            .size(typography::SIZE_INPUT)
            .padding([5, 8])
            .width(Length::Fill)
            .style(modal_input_style)
            .on_input(Message::PrefExportNameTemplateChanged),
        EditableField::PrefExportNameTemplate,
        prefs.export_name_template.clone(),
        true,
    );

    let mut format_row = row![].spacing(6);
    for fmt in ExportImageFormat::ALL {
        format_row = format_row.push(choice_chip(
            fmt.name(),
            prefs.export_format == fmt,
            Message::PrefExportFormatChanged(fmt),
        ));
    }

    let preview_line = format!("Preview: {name_preview}");
    let placeholder_hint = "Placeholders: {stem}  {filename}  {title}  {artist}  {album}  {palette}  {width}  {height}  {fft}";

    let content = column![
        typography::dialog_title("Preferences"),
        rule::horizontal(1),
        typography::section_heading("General"),
        checkbox(prefs.hide_full_path)
            .label("Show filename only")
            .text_size(typography::SIZE_CONTROL)
            .text_line_height(typography::LINE_HEIGHT_UI)
            .on_toggle(Message::ToggleHideFullPath),
        checkbox(prefs.show_detailed_description)
            .label("Show detailed description (FFT size & window function)")
            .text_size(typography::SIZE_CONTROL)
            .text_line_height(typography::LINE_HEIGHT_UI)
            .on_toggle(Message::ToggleShowDetailedDesc),
        Space::new().height(4),
        rule::horizontal(1),
        typography::section_heading("Spectrogram Export"),
        column![
            typography::field_label("Default save folder (blank falls back to Documents)"),
            row![
                dir_input,
                secondary_button("Browse...", Message::PrefBrowseExportDir),
                secondary_button("Default", Message::PrefResetExportDir),
            ]
            .spacing(6)
            .align_y(Alignment::Center),
        ]
        .spacing(4),
        column![
            typography::field_label("Image naming template"),
            name_input,
            copyable_text(typography::caption(placeholder_hint), placeholder_hint),
            copyable_text(
                typography::mono_text(preview_line.clone()).color(typography::COLOR_ACCENT),
                preview_line,
            ),
        ]
        .spacing(4),
        column![typography::field_label("Default image format"), format_row,].spacing(5),
        Space::new().height(4),
        row![
            Space::new().width(Length::Fill),
            button(
                text("OK")
                    .size(typography::SIZE_CONTROL)
                    .font(typography::font_medium())
            )
            .padding([6, 18])
            .on_press(Message::CloseDialog),
        ],
    ]
    .spacing(10)
    .width(Length::Fill);

    dialog_window_surface(content.into())
}

pub fn save_spectrogram_dialog<'a>(
    state: &'a ExportDialogState,
    canvas_dims: (u32, u32),
    can_save_spectrogram: bool,
    is_exporting: bool,
) -> Element<'a, Message> {
    let dim_check = state.validated_dimensions();
    let current_dims = dim_check.ok();

    let mut format_row = row![].spacing(6);
    for fmt in ExportImageFormat::ALL {
        format_row = format_row.push(choice_chip(
            fmt.name(),
            state.format == fmt,
            Message::ExportFormatChanged(fmt),
        ));
    }

    let resolution_options = ExportResolutionOption::options_for_canvas(canvas_dims);
    let selected_resolution = ExportResolutionOption::from_dimensions(
        current_dims,
        canvas_dims,
        state.use_custom_resolution,
    );
    let resolution_dropdown = pick_list(
        resolution_options.to_vec(),
        Some(selected_resolution),
        |choice| match choice.dimensions() {
            Some((pw, ph)) => Message::ExportResolutionPreset(pw, ph),
            None => Message::ExportResolutionCustom,
        },
    )
    .text_size(typography::SIZE_INPUT)
    .padding([5, 10])
    .width(Length::Fill)
    .style(modal_pick_list_style)
    .menu_style(modal_pick_list_menu_style);

    let width_input = editable_text_area(
        text_input("width", &state.width_input)
            .id(EditableField::ExportWidth.widget_id())
            .size(typography::SIZE_INPUT)
            .padding([5, 8])
            .width(Length::Fixed(86.0))
            .style(modal_input_style)
            .on_input(Message::ExportWidthChanged),
        EditableField::ExportWidth,
        state.width_input.clone(),
        !is_exporting,
    );

    let height_input = editable_text_area(
        text_input("height", &state.height_input)
            .id(EditableField::ExportHeight.widget_id())
            .size(typography::SIZE_INPUT)
            .padding([5, 8])
            .width(Length::Fixed(86.0))
            .style(modal_input_style)
            .on_input(Message::ExportHeightChanged),
        EditableField::ExportHeight,
        state.height_input.clone(),
        !is_exporting,
    );

    let default_dir_hint = default_documents_dir().display().to_string();
    let dir_input = editable_text_area(
        text_input(&default_dir_hint, &state.directory)
            .id(EditableField::ExportDirectory.widget_id())
            .size(typography::SIZE_INPUT)
            .padding([5, 8])
            .width(Length::Fill)
            .style(modal_input_style)
            .on_input(Message::ExportDirectoryChanged),
        EditableField::ExportDirectory,
        state.directory.clone(),
        !is_exporting,
    );

    let file_input = editable_text_area(
        text_input("spectrogram.png", &state.filename)
            .id(EditableField::ExportFilename.widget_id())
            .size(typography::SIZE_INPUT)
            .padding([5, 8])
            .width(Length::Fill)
            .style(modal_input_style)
            .on_input(Message::ExportFilenameChanged),
        EditableField::ExportFilename,
        state.filename.clone(),
        !is_exporting,
    );

    let full_output = state.output_path().display().to_string();
    let full_output_label = format!("Destination: {full_output}");

    let can_save = can_save_spectrogram && dim_check.is_ok() && !is_exporting;
    let save_label = if is_exporting {
        "Saving..."
    } else {
        "Save Image"
    };

    let mut content = column![
        typography::dialog_title("Save Spectrogram Image"),
        rule::horizontal(1),
        column![typography::field_label("Format"), format_row,].spacing(5),
        column![
            typography::field_label("Resolution"),
            resolution_dropdown,
            row![
                typography::field_label("Width:"),
                width_input,
                text("×")
                    .size(typography::SIZE_CONTROL)
                    .color(typography::COLOR_MUTED),
                typography::field_label("Height:"),
                height_input,
                typography::caption("px"),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        ]
        .spacing(6),
    ]
    .spacing(10)
    .width(Length::Fill);

    if let Err(err_msg) = dim_check {
        content = content.push(typography::caption(err_msg).color(typography::COLOR_ERROR));
    }

    content = content
        .push(
            column![
                typography::field_label("Save folder"),
                row![
                    dir_input,
                    secondary_button("Browse...", Message::ExportBrowseDirectory),
                ]
                .spacing(6)
                .align_y(Alignment::Center),
            ]
            .spacing(4),
        )
        .push(column![typography::field_label("File name"), file_input,].spacing(4))
        .push(copyable_text(
            container(
                typography::mono_text(full_output_label.clone()).color(typography::COLOR_ACCENT),
            )
            .padding([6, 8])
            .width(Length::Fill)
            .style(|_theme| container::Style {
                background: Some(Background::Color(Color::from_rgb(0.08, 0.09, 0.12))),
                border: Border {
                    color: Color::from_rgb(0.22, 0.24, 0.29),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }),
            full_output,
        ))
        .push(Space::new().height(2))
        .push(
            row![
                Space::new().width(Length::Fill),
                secondary_button("Cancel", Message::CloseDialog),
                button(
                    text(save_label)
                        .size(typography::SIZE_CONTROL)
                        .font(typography::font_medium())
                )
                .padding([6, 18])
                .on_press_maybe(can_save.then_some(Message::ConfirmExportImage)),
            ]
            .spacing(8)
            .align_y(Alignment::Center),
        );

    dialog_window_surface(content.into())
}

pub fn about_dialog<'a>(icon_handle: &image::Handle) -> Element<'a, Message> {
    let title_text = format!("{PACKAGE_NAME} {PACKAGE_VERSION}");
    let subtitle_text = "Spektherum - Acoustic Spectrum Analyser (Rust + Iced)";
    let renderer_text = format!("Renderer: {}", crate::render::gpu::renderer_description());
    let copyright_text = "Copyright (c) 2026 rpratama-codes.\nDerived from Spek-X (Mike Wang) and Spek (Alexander Kojevnikov).";

    let header = row![
        image(icon_handle.clone()).width(48).height(48),
        column![
            copyable_text(typography::dialog_title(title_text.clone()), title_text),
            copyable_text(
                typography::panel_heading(subtitle_text).color(typography::COLOR_PARAGRAPH),
                subtitle_text,
            ),
            copyable_text(
                typography::caption(renderer_text.clone()).color(typography::COLOR_ACCENT),
                renderer_text,
            ),
        ]
        .spacing(3),
    ]
    .spacing(12)
    .align_y(Alignment::Center);

    let shortcuts = "\
Shortcuts:
  Ctrl+O / Ctrl+S  Open audio / Save spectrogram image
  Ctrl+Shift+S     Save edited metadata
  Ctrl+E           Preferences
  F1 / Shift+F1    Online manual / About
  p / P            Cycle palette (Spektherum, Spectrum, SoX, Mono)
  f / F            Cycle window (Hann, Hamming, Blackman-Harris)
  w / W            Increase / decrease FFT window size
  l / L, u / U     Adjust lower / upper dBFS dynamic range
  c / C, s / S     Switch audio channel / audio stream";

    let content = column![
        header,
        rule::horizontal(1),
        copyable_text(typography::paragraph(copyright_text), copyright_text),
        copyable_text(
            container(typography::mono_text(shortcuts))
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
            shortcuts,
        ),
        row![
            secondary_button("Spektherum Website", Message::OpenWebsite),
            Space::new().width(Length::Fill),
            button(
                text("Close")
                    .size(typography::SIZE_CONTROL)
                    .font(typography::font_medium())
            )
            .padding([6, 18])
            .on_press(Message::CloseDialog),
        ]
        .align_y(Alignment::Center),
    ]
    .spacing(12)
    .width(Length::Fill);

    dialog_window_surface(content.into())
}

pub fn confirm_save_metadata_dialog<'a>(
    path: Option<&'a Path>,
    tags: &'a [EditableTag],
) -> Element<'a, Message> {
    let target = path
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| "(no file)".to_string());

    let valid_count = tags
        .iter()
        .filter(|t| normalize_metadata_key(&t.key).is_some() && !t.value.trim().is_empty())
        .count();

    let summary = if valid_count == 0 {
        "All editable metadata tags will be cleared from this file.".to_string()
    } else if valid_count == 1 {
        "1 metadata tag will be written to this file.".to_string()
    } else {
        format!("{valid_count} metadata tags will be written to this file.")
    };

    let warning_text = "Warning: This action cannot be undone.\nAfter saving, the updated metadata will be written directly to the audio file on disk and cannot be undone.";
    let warning_box = copyable_text(
        container(
            column![
                typography::section_heading("Warning: This action cannot be undone.")
                    .color(typography::COLOR_WARNING),
                typography::paragraph(
                    "After saving, the updated metadata will be written directly to the audio file on disk and cannot be undone.",
                )
                .color(typography::COLOR_WARNING_BODY),
            ]
            .spacing(4),
        )
        .padding(10)
        .width(Length::Fill)
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.45, 0.28, 0.06, 0.32))),
            border: Border {
                color: Color::from_rgb(0.82, 0.56, 0.18),
                width: 1.0,
                radius: 5.0.into(),
            },
            ..Default::default()
        }),
        warning_text,
    );

    let save_btn = button(
        text("Save Metadata")
            .size(typography::SIZE_CONTROL)
            .font(typography::font_medium()),
    )
    .padding([6, 16])
    .style(|_theme, status| {
        let bg = match status {
            button::Status::Hovered => Color::from_rgb(0.76, 0.34, 0.16),
            button::Status::Pressed => Color::from_rgb(0.62, 0.26, 0.12),
            _ => Color::from_rgb(0.66, 0.29, 0.14),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: Color::WHITE,
            border: Border {
                color: Color::from_rgb(0.88, 0.48, 0.26),
                width: 1.0,
                radius: 4.0.into(),
            },
            ..Default::default()
        }
    })
    .on_press(Message::ConfirmSaveMetadata);

    let content = column![
        typography::dialog_title("Save Metadata Changes?"),
        rule::horizontal(1),
        warning_box,
        column![
            typography::field_label("Target file:"),
            copyable_text(typography::mono_text(target.clone()), target),
            copyable_text(typography::paragraph(summary.clone()), summary),
        ]
        .spacing(4),
        Space::new().height(4),
        row![
            Space::new().width(Length::Fill),
            secondary_button("Cancel", Message::CloseDialog),
            save_btn,
        ]
        .spacing(8)
        .align_y(Alignment::Center),
    ]
    .spacing(12)
    .width(Length::Fill);

    dialog_window_surface(content.into())
}

fn secondary_button(label: &str, msg: Message) -> Element<'_, Message> {
    button(text(label).size(typography::SIZE_CONTROL))
        .padding([5, 10])
        .style(button::secondary)
        .on_press(msg)
        .into()
}

fn dialog_window_surface<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    container(scrollable(
        container(content).padding([16, 18]).width(Length::Fill),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .style(|_theme| container::Style {
        background: Some(Background::Color(Color::from_rgb(0.11, 0.12, 0.15))),
        ..Default::default()
    })
    .into()
}

fn choice_chip<'a>(label: &'a str, active: bool, msg: Message) -> Element<'a, Message> {
    choice_chip_owned(label.to_string(), active, msg)
}

fn choice_chip_owned<'a>(label: String, active: bool, msg: Message) -> Element<'a, Message> {
    let chip_font = if active {
        typography::font_medium()
    } else {
        typography::font_regular()
    };
    button(text(label).size(typography::SIZE_LABEL).font(chip_font))
        .padding([4, 10])
        .style(move |_theme, status| {
            let (bg, border_color, fg) = if active {
                (
                    Color::from_rgb(0.22, 0.36, 0.56),
                    Color::from_rgb(0.42, 0.66, 0.96),
                    Color::WHITE,
                )
            } else {
                let bg = match status {
                    button::Status::Hovered => Color::from_rgb(0.22, 0.24, 0.30),
                    button::Status::Pressed => Color::from_rgb(0.18, 0.20, 0.25),
                    _ => Color::from_rgb(0.16, 0.18, 0.22),
                };
                (
                    bg,
                    Color::from_rgb(0.28, 0.30, 0.36),
                    Color::from_rgb(0.84, 0.87, 0.92),
                )
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: fg,
                border: Border {
                    color: border_color,
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(msg)
        .into()
}

fn modal_input_style(_theme: &iced::Theme, status: text_input::Status) -> text_input::Style {
    let (bg, border_color) = match status {
        text_input::Status::Focused { .. } => (
            Color::from_rgb(0.10, 0.12, 0.16),
            Color::from_rgb(0.40, 0.64, 0.94),
        ),
        text_input::Status::Hovered => (
            Color::from_rgb(0.09, 0.10, 0.14),
            Color::from_rgb(0.30, 0.33, 0.40),
        ),
        text_input::Status::Disabled => (
            Color::from_rgb(0.08, 0.09, 0.11),
            Color::from_rgb(0.18, 0.20, 0.24),
        ),
        text_input::Status::Active => (
            Color::from_rgb(0.08, 0.09, 0.12),
            Color::from_rgb(0.22, 0.25, 0.31),
        ),
    };
    text_input::Style {
        background: Background::Color(bg),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 4.0.into(),
        },
        icon: Color::from_rgb(0.60, 0.64, 0.70),
        placeholder: Color::from_rgb(0.44, 0.48, 0.54),
        value: Color::from_rgb(0.92, 0.94, 0.97),
        selection: Color::from_rgb(0.24, 0.42, 0.68),
    }
}

fn modal_pick_list_style(_theme: &iced::Theme, status: pick_list::Status) -> pick_list::Style {
    let (bg, border_color) = match status {
        pick_list::Status::Opened { .. } => (
            Color::from_rgb(0.11, 0.13, 0.18),
            Color::from_rgb(0.40, 0.64, 0.94),
        ),
        pick_list::Status::Hovered => (
            Color::from_rgb(0.10, 0.11, 0.15),
            Color::from_rgb(0.32, 0.36, 0.44),
        ),
        pick_list::Status::Active => (
            Color::from_rgb(0.08, 0.09, 0.12),
            Color::from_rgb(0.22, 0.25, 0.31),
        ),
    };
    pick_list::Style {
        text_color: typography::COLOR_PRIMARY,
        placeholder_color: typography::COLOR_MUTED,
        handle_color: typography::COLOR_LABEL,
        background: Background::Color(bg),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 4.0.into(),
        },
    }
}

fn modal_pick_list_menu_style(_theme: &iced::Theme) -> menu::Style {
    menu::Style {
        background: Background::Color(Color::from_rgb(0.13, 0.14, 0.18)),
        border: Border {
            color: Color::from_rgb(0.30, 0.34, 0.42),
            width: 1.0,
            radius: 4.0.into(),
        },
        text_color: typography::COLOR_PRIMARY,
        selected_text_color: Color::WHITE,
        selected_background: Background::Color(Color::from_rgb(0.23, 0.35, 0.52)),
        shadow: Shadow {
            color: Color::from_rgba(0.0, 0.0, 0.0, 0.48),
            offset: Vector::new(0.0, 4.0),
            blur_radius: 10.0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_dropdown_maps_presets_and_custom_dimensions() {
        let canvas = (800, 420);
        assert_eq!(
            ExportResolutionOption::from_dimensions(Some((800, 420)), canvas, false),
            ExportResolutionOption::Canvas(800, 420)
        );
        assert_eq!(
            ExportResolutionOption::from_dimensions(Some((1920, 1080)), canvas, false),
            ExportResolutionOption::FullHd
        );
        assert_eq!(
            ExportResolutionOption::from_dimensions(Some((1600, 900)), canvas, false),
            ExportResolutionOption::Custom
        );
        assert_eq!(
            ExportResolutionOption::from_dimensions(Some((1920, 1080)), canvas, true),
            ExportResolutionOption::Custom
        );
        assert_eq!(
            ExportResolutionOption::Canvas(800, 420).to_string(),
            "Canvas (800×420)"
        );
        assert_eq!(
            ExportResolutionOption::FullHd.to_string(),
            "Full HD (1920×1080)"
        );
        assert_eq!(ExportResolutionOption::Custom.to_string(), "Custom");
    }
}
