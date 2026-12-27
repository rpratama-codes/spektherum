use std::path::Path;

use iced::widget::{
    Space, button, column, container, mouse_area, row, rule, scrollable, text, text_input,
};
use iced::{Alignment, Background, Border, Color, Element, Length, mouse};

use crate::core::audio::{AudioInfo, ProbeTag};
use crate::core::pipeline::PipelineMeta;
use crate::ui::context_menu::{TextContextTarget, copyable_text, editable_text_area};
use crate::ui::message::Message;
use crate::ui::text_editing::EditableField;
use crate::ui::typography;
use crate::{PACKAGE_NAME, PACKAGE_VERSION};

/// Editable metadata tag row shown in the `ffprobe` file information panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditableTag {
    pub key: String,
    pub value: String,
}

impl From<&ProbeTag> for EditableTag {
    fn from(tag: &ProbeTag) -> Self {
        Self {
            key: tag.key.clone(),
            value: tag.value.clone(),
        }
    }
}

pub const DEFAULT_INFO_PANEL_HEIGHT: f32 = 152.0;
pub const MIN_INFO_PANEL_HEIGHT: f32 = 64.0;
pub const MIN_CANVAS_HEIGHT: f32 = 160.0;
pub const SPLITTER_HEIGHT: f32 = 7.0;
const HEADER_HEIGHT: f32 = 26.0;

/// Clamps the info panel height so both the spectrogram canvas and the info panel
/// remain usable regardless of window height.
pub fn clamp_info_panel_height(desired: f32, window_height: f32, menubar_height: f32) -> f32 {
    let max_height = (window_height - menubar_height - SPLITTER_HEIGHT - MIN_CANVAS_HEIGHT)
        .max(MIN_INFO_PANEL_HEIGHT);
    desired.clamp(MIN_INFO_PANEL_HEIGHT, max_height)
}

/// Renders the draggable horizontal splitter between the spectrogram canvas and the info panel.
pub fn resize_splitter<'a>(is_hovered: bool, is_dragging: bool) -> Element<'a, Message> {
    let bg_color = if is_dragging {
        Color::from_rgb(0.18, 0.24, 0.34)
    } else if is_hovered {
        Color::from_rgb(0.14, 0.16, 0.21)
    } else {
        Color::from_rgb(0.09, 0.10, 0.13)
    };

    let grip_color = if is_dragging {
        Color::from_rgb(0.48, 0.72, 0.98)
    } else if is_hovered {
        Color::from_rgb(0.58, 0.65, 0.76)
    } else {
        Color::from_rgb(0.32, 0.35, 0.42)
    };

    let grip = container(Space::new())
        .width(Length::Fixed(40.0))
        .height(Length::Fixed(2.0))
        .style(move |_theme| container::Style {
            background: Some(Background::Color(grip_color)),
            border: Border {
                radius: 1.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

    let bar = container(grip)
        .width(Length::Fill)
        .height(Length::Fixed(SPLITTER_HEIGHT - 1.0))
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(move |_theme| container::Style {
            background: Some(Background::Color(bg_color)),
            ..Default::default()
        });

    let handle = column![panel_hairline(), bar]
        .width(Length::Fill)
        .height(Length::Fixed(SPLITTER_HEIGHT));

    mouse_area(handle)
        .interaction(mouse::Interaction::ResizingVertically)
        .on_press(Message::StartSplitterDrag)
        .on_double_click(Message::ResetInfoPanelHeight)
        .on_enter(Message::SplitterHovered(true))
        .on_exit(Message::SplitterHovered(false))
        .into()
}

/// Renders the bottom `ffprobe` file information panel with editable metadata tags.
pub fn file_info_panel<'a>(
    path: Option<&'a Path>,
    meta: Option<&'a PipelineMeta>,
    editable_tags: &'a [EditableTag],
    metadata_dirty: bool,
    is_saving_metadata: bool,
    is_loading: bool,
    height: f32,
) -> Element<'a, Message> {
    let header_badge = match meta {
        Some(m) if !m.info.error.is_ok() => {
            (m.info.error.message().to_string(), typography::COLOR_ERROR)
        }
        Some(m) => {
            let mut parts = Vec::new();
            if m.info.probe.file_size > 0 {
                parts.push(format_bytes(m.info.probe.file_size));
            }
            if m.info.duration > 0.0 {
                parts.push(format_duration(m.info.duration));
            }
            if is_saving_metadata {
                parts.push("Saving metadata...".to_string());
            } else if is_loading {
                parts.push("Analyzing...".to_string());
            } else if metadata_dirty {
                parts.push("Unsaved metadata changes".to_string());
            }
            let color = if metadata_dirty && !is_saving_metadata {
                typography::COLOR_WARNING
            } else {
                typography::COLOR_LABEL
            };
            (parts.join("  ·  "), color)
        }
        None if is_loading => ("Probing file...".to_string(), typography::COLOR_ACCENT),
        None => (String::new(), typography::COLOR_MUTED),
    };

    let version_text = format!("{PACKAGE_NAME} {PACKAGE_VERSION}");
    let badge_copy = header_badge.0.clone();

    let header = container(
        row![
            copyable_text(
                typography::panel_heading("File Information (ffprobe)"),
                "File Information (ffprobe)",
            ),
            Space::new().width(12),
            copyable_text(
                typography::caption(header_badge.0).color(header_badge.1),
                badge_copy,
            ),
            Space::new().width(Length::Fill),
            copyable_text(
                typography::caption(version_text.clone()).color(typography::COLOR_SUBTLE),
                version_text,
            ),
        ]
        .align_y(Alignment::Center)
        .width(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fixed(HEADER_HEIGHT))
    .padding([3, 12])
    .style(|_theme| container::Style {
        background: Some(Background::Color(Color::from_rgb(0.10, 0.11, 0.14))),
        ..Default::default()
    });

    let body_content: Element<'a, Message> = match meta {
        Some(m) if !m.info.error.is_ok() => {
            let file_display = path
                .map(|p| p.display().to_string())
                .unwrap_or_else(|| m.info.path.display().to_string());
            let err_msg = m.info.error.message().to_string();
            column![
                kv_row("File", file_display),
                copyable_text(
                    row![
                        text("Error")
                            .size(typography::SIZE_LABEL)
                            .font(typography::font_medium())
                            .color(typography::COLOR_MUTED)
                            .width(Length::Fixed(96.0)),
                        typography::paragraph(err_msg.clone()).color(typography::COLOR_ERROR),
                    ]
                    .spacing(8),
                    err_msg,
                ),
            ]
            .spacing(4)
            .into()
        }
        Some(m) => {
            let tech_rows = build_technical_rows(&m.info, m.stream);
            let mut left_col = column![section_title("Stream & Container")].spacing(3);
            for (k, v) in tech_rows {
                left_col = left_col.push(kv_row(k, v));
            }

            let mut tags_header = row![section_title("Metadata Tags")]
                .spacing(6)
                .align_y(Alignment::Center)
                .width(Length::Fill);

            if metadata_dirty {
                tags_header = tags_header.push(
                    text("• Modified")
                        .size(typography::SIZE_BADGE)
                        .font(typography::font_semibold())
                        .color(typography::COLOR_WARNING),
                );
            }

            tags_header = tags_header.push(Space::new().width(Length::Fill));

            if editable_tags.is_empty() && !is_saving_metadata {
                tags_header =
                    tags_header.push(mini_button("+ Common", Some(Message::AddCommonMetadataTags)));
            }
            tags_header = tags_header.push(mini_button(
                "+ Add Tag",
                (!is_saving_metadata).then_some(Message::AddMetadataTag),
            ));
            if metadata_dirty {
                tags_header = tags_header.push(mini_button(
                    "Revert",
                    (!is_saving_metadata).then_some(Message::RevertMetadataEdits),
                ));
                tags_header = tags_header.push(mini_accent_button(
                    "Save",
                    (!is_saving_metadata).then_some(Message::RequestSaveMetadata),
                ));
            }

            let mut right_col = column![tags_header].spacing(4);
            if editable_tags.is_empty() {
                right_col = right_col.push(
                    typography::caption(
                        "No metadata tags — click + Add Tag or + Common to add tags.",
                    )
                    .color(typography::COLOR_SUBTLE),
                );
            } else {
                for (idx, tag) in editable_tags.iter().enumerate() {
                    right_col = right_col.push(editable_tag_row(idx, tag, !is_saving_metadata));
                }
            }

            row![
                container(left_col).width(Length::FillPortion(1)),
                rule::vertical(1),
                container(right_col).width(Length::FillPortion(1)),
            ]
            .spacing(14)
            .width(Length::Fill)
            .into()
        }
        None if path.is_some() => typography::paragraph("Probing audio metadata with ffprobe...")
            .color(typography::COLOR_MUTED)
            .into(),
        None => typography::paragraph(
            "No audio file loaded — use File → Open (Ctrl+O) or drag and drop a file onto the window to inspect ffprobe details.",
        )
        .color(typography::COLOR_MUTED)
        .into(),
    };

    let body = container(scrollable(
        container(body_content).padding([8, 12]).width(Length::Fill),
    ))
    .width(Length::Fill)
    .height(Length::Fill)
    .style(|_theme| container::Style {
        background: Some(Background::Color(Color::from_rgb(0.07, 0.08, 0.10))),
        ..Default::default()
    });

    column![header, panel_hairline(), body]
        .width(Length::Fill)
        .height(Length::Fixed(height))
        .into()
}

fn section_title<'a>(label: &'a str) -> Element<'a, Message> {
    typography::group_heading(label).into()
}

fn kv_row<'a>(key: &'a str, value: String) -> Element<'a, Message> {
    let target = TextContextTarget::InfoRow {
        label: key.to_string(),
        value: value.clone(),
    };
    mouse_area(
        row![
            text(key)
                .size(typography::SIZE_LABEL)
                .font(typography::font_medium())
                .color(typography::COLOR_MUTED)
                .width(Length::Fixed(96.0)),
            text(value)
                .size(typography::SIZE_LABEL)
                .color(typography::COLOR_PRIMARY)
                .width(Length::Fill),
        ]
        .spacing(8)
        .align_y(Alignment::Start)
        .width(Length::Fill),
    )
    .on_right_press(Message::OpenTextContextMenu(target))
    .into()
}

fn editable_tag_row<'a>(idx: usize, tag: &'a EditableTag, enabled: bool) -> Element<'a, Message> {
    let key_field = EditableField::MetadataKey(idx);
    let val_field = EditableField::MetadataValue(idx);

    let mut key_input = text_input("tag", &tag.key)
        .id(key_field.widget_id())
        .size(typography::SIZE_COMPACT_INPUT)
        .padding([3, 6])
        .width(Length::Fixed(104.0))
        .style(tag_input_style);
    let mut val_input = text_input("value", &tag.value)
        .id(val_field.widget_id())
        .size(typography::SIZE_COMPACT_INPUT)
        .padding([3, 6])
        .width(Length::Fill)
        .style(tag_input_style);

    if enabled {
        key_input = key_input.on_input(move |v| Message::MetadataTagKeyChanged(idx, v));
        val_input = val_input.on_input(move |v| Message::MetadataTagValueChanged(idx, v));
    }

    let key_area = editable_text_area(key_input, key_field, tag.key.clone(), enabled);
    let val_area = editable_text_area(val_input, val_field, tag.value.clone(), enabled);

    let remove_btn = button(text("×").size(typography::SIZE_MENU))
        .padding([2, 6])
        .style(|_theme, status| {
            let (bg, fg) = match status {
                button::Status::Hovered => (
                    Some(Background::Color(Color::from_rgb(0.45, 0.16, 0.16))),
                    Color::WHITE,
                ),
                button::Status::Pressed => (
                    Some(Background::Color(Color::from_rgb(0.36, 0.12, 0.12))),
                    Color::WHITE,
                ),
                button::Status::Disabled => (None, Color::from_rgb(0.35, 0.38, 0.42)),
                button::Status::Active => (None, Color::from_rgb(0.58, 0.62, 0.68)),
            };
            button::Style {
                background: bg,
                text_color: fg,
                border: Border {
                    radius: 3.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            }
        })
        .on_press_maybe(enabled.then_some(Message::RemoveMetadataTag(idx)));

    row![key_area, val_area, remove_btn]
        .spacing(6)
        .align_y(Alignment::Center)
        .width(Length::Fill)
        .into()
}

fn tag_input_style(_theme: &iced::Theme, status: text_input::Status) -> text_input::Style {
    let (bg, border_color) = match status {
        text_input::Status::Focused { .. } => (
            Color::from_rgb(0.11, 0.13, 0.17),
            Color::from_rgb(0.38, 0.60, 0.90),
        ),
        text_input::Status::Hovered => (
            Color::from_rgb(0.10, 0.11, 0.15),
            Color::from_rgb(0.28, 0.31, 0.38),
        ),
        text_input::Status::Disabled => (
            Color::from_rgb(0.08, 0.09, 0.11),
            Color::from_rgb(0.16, 0.18, 0.22),
        ),
        text_input::Status::Active => (
            Color::from_rgb(0.09, 0.10, 0.13),
            Color::from_rgb(0.20, 0.22, 0.27),
        ),
    };
    text_input::Style {
        background: Background::Color(bg),
        border: Border {
            color: border_color,
            width: 1.0,
            radius: 3.0.into(),
        },
        icon: Color::from_rgb(0.60, 0.64, 0.70),
        placeholder: Color::from_rgb(0.42, 0.46, 0.52),
        value: Color::from_rgb(0.90, 0.92, 0.95),
        selection: Color::from_rgb(0.24, 0.42, 0.68),
    }
}

fn mini_button<'a>(label: &'a str, msg: Option<Message>) -> Element<'a, Message> {
    button(
        text(label)
            .size(typography::SIZE_BADGE)
            .font(typography::font_medium()),
    )
    .padding([2, 7])
    .style(|_theme, status| {
        let (bg, fg) = match status {
            button::Status::Hovered => (
                Color::from_rgb(0.22, 0.25, 0.31),
                Color::from_rgb(0.95, 0.96, 0.98),
            ),
            button::Status::Pressed => (Color::from_rgb(0.18, 0.20, 0.25), Color::WHITE),
            button::Status::Disabled => (
                Color::from_rgb(0.12, 0.13, 0.16),
                Color::from_rgb(0.42, 0.45, 0.50),
            ),
            button::Status::Active => (
                Color::from_rgb(0.15, 0.17, 0.21),
                Color::from_rgb(0.82, 0.85, 0.90),
            ),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: Color::from_rgb(0.26, 0.29, 0.35),
                width: 1.0,
                radius: 3.0.into(),
            },
            ..Default::default()
        }
    })
    .on_press_maybe(msg)
    .into()
}

fn mini_accent_button<'a>(label: &'a str, msg: Option<Message>) -> Element<'a, Message> {
    button(
        text(label)
            .size(typography::SIZE_BADGE)
            .font(typography::font_semibold()),
    )
    .padding([2, 8])
    .style(|_theme, status| {
        let (bg, fg) = match status {
            button::Status::Hovered => (Color::from_rgb(0.68, 0.46, 0.14), Color::WHITE),
            button::Status::Pressed => (Color::from_rgb(0.56, 0.37, 0.10), Color::WHITE),
            button::Status::Disabled => (
                Color::from_rgb(0.22, 0.20, 0.16),
                Color::from_rgb(0.50, 0.48, 0.44),
            ),
            button::Status::Active => (Color::from_rgb(0.58, 0.39, 0.12), Color::WHITE),
        };
        button::Style {
            background: Some(Background::Color(bg)),
            text_color: fg,
            border: Border {
                color: Color::from_rgb(0.82, 0.58, 0.22),
                width: 1.0,
                radius: 3.0.into(),
            },
            ..Default::default()
        }
    })
    .on_press_maybe(msg)
    .into()
}

fn panel_hairline<'a>() -> Element<'a, Message> {
    container(Space::new())
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.20, 0.22, 0.27))),
            ..Default::default()
        })
        .into()
}

/// Formats the complete `ffprobe` file summary (technical properties + metadata tags)
/// for "Copy All File Info".
pub fn format_all_file_info(info: &AudioInfo, stream_idx: usize, tags: &[EditableTag]) -> String {
    let mut lines = Vec::new();
    lines.push(format!("Path: {}", info.path.display()));
    for (k, v) in build_technical_rows(info, stream_idx) {
        lines.push(format!("{k}: {v}"));
    }
    let non_empty_tags: Vec<&EditableTag> = tags
        .iter()
        .filter(|t| !t.key.trim().is_empty() || !t.value.trim().is_empty())
        .collect();
    if !non_empty_tags.is_empty() {
        lines.push(String::new());
        lines.push("[Metadata Tags]".to_string());
        for t in non_empty_tags {
            lines.push(format!("{}: {}", t.key.trim(), t.value.trim()));
        }
    }
    lines.join("\n")
}

/// Builds the ordered key/value rows describing technical `ffprobe` container and stream data.
pub fn build_technical_rows(info: &AudioInfo, stream_idx: usize) -> Vec<(&'static str, String)> {
    let mut rows = Vec::new();
    let probe = &info.probe;

    let filename = info
        .path
        .file_name()
        .and_then(|n| n.to_str())
        .map(ToString::to_string)
        .unwrap_or_else(|| info.path.display().to_string());
    rows.push(("File", filename));

    if !probe.format_long_name.is_empty() || !probe.format_name.is_empty() {
        let fmt_str = match (
            probe.format_long_name.is_empty(),
            probe.format_name.is_empty(),
        ) {
            (false, false)
                if !probe
                    .format_long_name
                    .eq_ignore_ascii_case(&probe.format_name) =>
            {
                format!("{} ({})", probe.format_long_name, probe.format_name)
            }
            (false, _) => probe.format_long_name.clone(),
            (true, false) => probe.format_name.clone(),
            (true, true) => String::new(),
        };
        if !fmt_str.is_empty() {
            rows.push(("Format", fmt_str));
        }
    }

    if !info.codec_name.is_empty() {
        let codec_str = if !probe.profile.is_empty() {
            format!("{} [{}]", info.codec_name, probe.profile)
        } else {
            info.codec_name.clone()
        };
        rows.push(("Codec", codec_str));
    }

    if info.sample_rate > 0 {
        rows.push(("Sample Rate", format_sample_rate(info.sample_rate)));
    }

    if info.channels > 0 {
        let ch_str = if !probe.channel_layout.is_empty() {
            format!("{} ({})", info.channels, probe.channel_layout)
        } else {
            info.channels.to_string()
        };
        rows.push(("Channels", ch_str));
    }

    match (info.bits_per_sample > 0, !probe.sample_fmt.is_empty()) {
        (true, true) => rows.push((
            "Bit Depth",
            format!("{}-bit ({})", info.bits_per_sample, probe.sample_fmt),
        )),
        (true, false) => rows.push(("Bit Depth", format!("{}-bit", info.bits_per_sample))),
        (false, true) => rows.push(("Sample Fmt", probe.sample_fmt.clone())),
        (false, false) => {}
    }

    let effective_stream_br = if info.bit_rate > 0 {
        info.bit_rate
    } else {
        probe.stream_bit_rate
    };
    if effective_stream_br > 0 {
        let br = if probe.format_bit_rate > 0
            && (probe.format_bit_rate - effective_stream_br).abs() >= 1000
        {
            format!(
                "{} (overall {})",
                format_bitrate(effective_stream_br),
                format_bitrate(probe.format_bit_rate)
            )
        } else {
            format_bitrate(effective_stream_br)
        };
        rows.push(("Bitrate", br));
    } else if probe.format_bit_rate > 0 {
        rows.push((
            "Bitrate",
            format!("{} (overall)", format_bitrate(probe.format_bit_rate)),
        ));
    }

    if info.duration > 0.0 {
        rows.push(("Duration", format_duration(info.duration)));
    }

    if probe.file_size > 0 {
        rows.push(("File Size", format_bytes(probe.file_size)));
    }

    if info.streams > 0 {
        let streams_str = if probe.total_streams > info.streams {
            format!(
                "Audio {} / {} ({} total)",
                stream_idx + 1,
                info.streams,
                probe.total_streams
            )
        } else {
            format!("Audio {} / {}", stream_idx + 1, info.streams)
        };
        rows.push(("Streams", streams_str));
    }

    rows
}

pub fn format_sample_rate(hz: u32) -> String {
    let khz = hz as f64 / 1000.0;
    if hz.is_multiple_of(1000) {
        format!("{hz} Hz ({khz:.0} kHz)")
    } else {
        format!("{hz} Hz ({khz:.1} kHz)")
    }
}

pub fn format_bitrate(bps: i64) -> String {
    let kbps = (bps + 500) / 1000;
    format!("{kbps} kbps")
}

pub fn format_duration(seconds: f64) -> String {
    if !seconds.is_finite() || seconds < 0.0 {
        return "0:00.00".to_string();
    }
    let total_hundredths = (seconds * 100.0).round() as u64;
    let hundredths = total_hundredths % 100;
    let total_secs = total_hundredths / 100;
    let secs = total_secs % 60;
    let mins = (total_secs / 60) % 60;
    let hours = total_secs / 3600;
    if hours > 0 {
        format!("{hours}:{mins:02}:{secs:02}.{hundredths:02}")
    } else {
        format!("{mins}:{secs:02}.{hundredths:02}")
    }
}

pub fn format_bytes(bytes: u64) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    const GIB: f64 = MIB * 1024.0;
    let b = bytes as f64;
    if b >= GIB {
        format!("{:.2} GiB", b / GIB)
    } else if b >= MIB {
        format!("{:.2} MiB", b / MIB)
    } else if b >= KIB {
        format!("{:.1} KiB", b / KIB)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::core::audio::{AudioError, ProbeMetadata};

    #[test]
    fn format_helpers_handle_common_values() {
        assert_eq!(format_sample_rate(48_000), "48000 Hz (48 kHz)");
        assert_eq!(format_sample_rate(44_100), "44100 Hz (44.1 kHz)");
        assert_eq!(format_bitrate(320_000), "320 kbps");
        assert_eq!(format_bitrate(159_649), "160 kbps");
        assert_eq!(format_duration(0.1), "0:00.10");
        assert_eq!(format_duration(225.42), "3:45.42");
        assert_eq!(format_duration(3661.5), "1:01:01.50");
        assert_eq!(format_bytes(512), "512 B");
        assert_eq!(format_bytes(3061), "3.0 KiB");
        assert_eq!(format_bytes(10 * 1024 * 1024), "10.00 MiB");
    }

    #[test]
    fn build_technical_rows_extracts_ffprobe_fields() {
        let info = AudioInfo {
            path: PathBuf::from("/music/album/01 - Track.flac"),
            error: AudioError::Ok,
            audio_stream_index: 0,
            codec_name: "FLAC (Free Lossless Audio Codec)".to_string(),
            bit_rate: 0,
            sample_rate: 48_000,
            bits_per_sample: 24,
            streams: 1,
            channels: 2,
            duration: 185.25,
            time_base_num: 1,
            time_base_den: 48_000,
            probe: ProbeMetadata {
                format_name: "flac".to_string(),
                format_long_name: "raw FLAC".to_string(),
                file_size: 25_165_824,
                format_bit_rate: 1_086_000,
                total_streams: 2,
                codec_short_name: "flac".to_string(),
                profile: String::new(),
                sample_fmt: "s32".to_string(),
                channel_layout: "stereo".to_string(),
                stream_bit_rate: 0,
                tags: vec![ProbeTag {
                    key: "artist".to_string(),
                    label: "Artist".to_string(),
                    value: "Test".to_string(),
                }],
            },
        };

        let rows = build_technical_rows(&info, 0);
        let find = |k: &str| {
            rows.iter()
                .find(|(rk, _)| *rk == k)
                .map(|(_, v)| v.as_str())
        };
        assert_eq!(find("File"), Some("01 - Track.flac"));
        assert_eq!(find("Format"), Some("raw FLAC (flac)"));
        assert_eq!(find("Codec"), Some("FLAC (Free Lossless Audio Codec)"));
        assert_eq!(find("Sample Rate"), Some("48000 Hz (48 kHz)"));
        assert_eq!(find("Channels"), Some("2 (stereo)"));
        assert_eq!(find("Bit Depth"), Some("24-bit (s32)"));
        assert_eq!(find("Bitrate"), Some("1086 kbps (overall)"));
        assert_eq!(find("Duration"), Some("3:05.25"));
        assert_eq!(find("File Size"), Some("24.00 MiB"));
        assert_eq!(find("Streams"), Some("Audio 1 / 1 (2 total)"));
    }

    #[test]
    fn clamp_info_panel_height_enforces_min_and_max_bounds() {
        // Window height 600, menubar 30, splitter 7, min canvas 160 => max info = 403
        assert_eq!(
            clamp_info_panel_height(20.0, 600.0, 30.0),
            MIN_INFO_PANEL_HEIGHT
        );
        assert_eq!(clamp_info_panel_height(200.0, 600.0, 30.0), 200.0);
        assert_eq!(clamp_info_panel_height(500.0, 600.0, 30.0), 403.0);

        // Very short window still respects MIN_INFO_PANEL_HEIGHT without panicking
        assert_eq!(
            clamp_info_panel_height(200.0, 200.0, 30.0),
            MIN_INFO_PANEL_HEIGHT
        );
    }
}
