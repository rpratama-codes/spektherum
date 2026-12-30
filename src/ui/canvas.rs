use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Geometry, Path, Stroke, Text};
use iced::widget::image::Handle;
use iced::widget::text::Shaping;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::render::ruler::{
    BPAD, GAP, LPAD, RPAD, RULER, SPEC_FONT_LARGE, SPEC_FONT_NORMAL, SPEC_FONT_SMALL, TICK_GAP,
    TICK_LEN, TPAD, density_ruler_spec, freq_ruler_spec, time_ruler_spec,
};
use crate::ui::typography;
use crate::{PACKAGE_NAME, PACKAGE_VERSION};

pub struct SpectrogramCanvas<'a> {
    pub cache: &'a canvas::Cache,
    pub spec_handle: Option<&'a Handle>,
    pub gpu_active: bool,
    pub palette_handle: &'a Handle,
    pub has_file: bool,
    pub title: String,
    pub description: String,
    pub duration: f64,
    pub sample_rate: u32,
    pub urange: i32,
    pub lrange: i32,
    pub is_loading: bool,
}

const FONT_NORMAL_SIZE: f32 = SPEC_FONT_NORMAL;
const FONT_LARGE_SIZE: f32 = SPEC_FONT_LARGE;
const FONT_SMALL_SIZE: f32 = SPEC_FONT_SMALL;
const FONT_BADGE_SIZE: f32 = SPEC_FONT_SMALL;

#[inline]
fn snap_point(x: f32, y: f32) -> Point {
    Point::new(x.round(), y.round())
}

#[inline]
fn snap_stroke_coord(v: f32) -> f32 {
    v.round() + 0.5
}

/// Approximate character width trim for canvas display text so long paths
/// never collide with the Spektherum version badge.
fn trim_display_text(s: &str, max_width: f32, avg_char_w: f32, trim_end: bool) -> String {
    if max_width <= 0.0 || s.is_empty() {
        return String::new();
    }
    let max_chars = (max_width / avg_char_w).floor().max(0.0) as usize;
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars {
        return s.to_string();
    }
    if max_chars <= 3 {
        return "...".to_string();
    }
    let keep = max_chars - 3;
    if trim_end {
        format!("{}...", chars[..keep].iter().collect::<String>())
    } else {
        format!(
            "...{}",
            chars[chars.len() - keep..].iter().collect::<String>()
        )
    }
}

impl<'a, Message> canvas::Program<Message> for SpectrogramCanvas<'a> {
    type State = ();

    fn draw(
        &self,
        _state: &Self::State,
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        cursor: mouse::Cursor,
    ) -> Vec<Geometry> {
        let w = bounds.width;
        let h = bounds.height;
        let spec_w = w - LPAD - RPAD;
        let spec_h = h - TPAD - BPAD;

        let static_layer = self.cache.draw(renderer, bounds.size(), |frame| {
            // Pure black background; when the GPU shader layer sits beneath this canvas,
            // leave the spectrogram plot interior transparent so the GPU output shows through.
            if self.gpu_active && spec_w > 1.0 && spec_h > 1.0 {
                frame.fill_rectangle(Point::ORIGIN, Size::new(w, TPAD), Color::BLACK);
                frame.fill_rectangle(
                    Point::new(0.0, TPAD + spec_h),
                    Size::new(w, (h - (TPAD + spec_h)).max(0.0)),
                    Color::BLACK,
                );
                frame.fill_rectangle(Point::new(0.0, TPAD), Size::new(LPAD, spec_h), Color::BLACK);
                frame.fill_rectangle(
                    Point::new(LPAD + spec_w, TPAD),
                    Size::new((w - (LPAD + spec_w)).max(0.0), spec_h),
                    Color::BLACK,
                );
            } else {
                frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::BLACK);
            }

            let normal_h = FONT_NORMAL_SIZE * 1.25;
            let large_h = FONT_LARGE_SIZE * 1.25;
            let small_h = FONT_SMALL_SIZE * 1.25;

            let ui_regular = typography::font_regular();
            let ui_bold = typography::font_bold();

            // Top-right Spektherum version badge (stacked so name and version never overlap)
            let badge_x = w - RPAD + GAP;
            frame.fill_text(Text {
                content: PACKAGE_NAME.to_string(),
                position: snap_point(badge_x, TPAD - GAP - small_h - normal_h - 2.0),
                color: typography::COLOR_TITLE,
                size: FONT_NORMAL_SIZE.into(),
                font: ui_bold,
                shaping: Shaping::Advanced,
                ..Text::default()
            });
            frame.fill_text(Text {
                content: PACKAGE_VERSION.to_string(),
                position: snap_point(badge_x, TPAD - GAP - small_h),
                color: typography::COLOR_PARAGRAPH,
                size: FONT_SMALL_SIZE.into(),
                font: ui_regular,
                shaping: Shaping::Advanced,
                ..Text::default()
            });

            let white_stroke = Stroke::default()
                .with_color(typography::COLOR_PRIMARY)
                .with_width(1.0);

            if spec_w > 1.0 && spec_h > 1.0 {
                let spec_rect = Rectangle::new(Point::new(LPAD, TPAD), Size::new(spec_w, spec_h));

                // Draw spectrogram image (CPU path; GPU path renders underneath via GpuSpectrogram)
                if !self.gpu_active
                    && let Some(handle) = self.spec_handle
                {
                    frame.draw_image(spec_rect, handle);
                } else if !self.has_file {
                    frame.fill_text(Text {
                        content: "Drop an audio file here, double-click, or press Ctrl+O to open"
                            .to_string(),
                        position: snap_point(LPAD + spec_w / 2.0, TPAD + spec_h / 2.0),
                        color: typography::COLOR_MUTED,
                        size: FONT_LARGE_SIZE.into(),
                        font: ui_regular,
                        align_x: iced::widget::text::Alignment::Center,
                        align_y: alignment::Vertical::Center,
                        shaping: Shaping::Advanced,
                        ..Text::default()
                    });
                }

                // Title (filename or full path)
                if !self.title.is_empty() {
                    let trimmed = trim_display_text(&self.title, spec_w, 9.8, false);
                    frame.fill_text(Text {
                        content: trimmed,
                        position: snap_point(LPAD, TPAD - 2.0 * GAP - normal_h - large_h),
                        color: typography::COLOR_TITLE,
                        size: FONT_LARGE_SIZE.into(),
                        font: ui_bold,
                        shaping: Shaping::Advanced,
                        ..Text::default()
                    });
                }

                // Stream properties description
                if !self.description.is_empty() {
                    let desc_text = if self.is_loading {
                        format!("{} ...", self.description)
                    } else {
                        self.description.to_string()
                    };
                    let trimmed = trim_display_text(&desc_text, spec_w, 7.8, true);
                    frame.fill_text(Text {
                        content: trimmed,
                        position: snap_point(LPAD, TPAD - GAP - normal_h),
                        color: typography::COLOR_PRIMARY,
                        size: FONT_NORMAL_SIZE.into(),
                        font: ui_regular,
                        shaping: Shaping::Advanced,
                        ..Text::default()
                    });
                }

                // Time ruler (bottom)
                if self.duration > 0.0 {
                    let spec = time_ruler_spec(spec_w as f64, self.duration);
                    let sample_w = 42.0;
                    let y = h - BPAD;
                    let y_line = snap_stroke_coord(y);
                    for tick in spec.ticks(sample_w) {
                        let x = LPAD + tick.pos;
                        let x_line = snap_stroke_coord(x);
                        frame.fill_text(Text {
                            content: tick.label,
                            position: snap_point(x, y + TICK_GAP),
                            color: typography::COLOR_PRIMARY,
                            size: FONT_SMALL_SIZE.into(),
                            font: ui_regular,
                            align_x: iced::widget::text::Alignment::Center,
                            align_y: alignment::Vertical::Top,
                            shaping: Shaping::Advanced,
                            ..Text::default()
                        });
                        let line = Path::line(
                            Point::new(x_line, y_line),
                            Point::new(x_line, y_line + TICK_LEN),
                        );
                        frame.stroke(&line, white_stroke);
                    }
                }

                // Frequency ruler (left)
                if self.sample_rate > 0 {
                    let spec = freq_ruler_spec(spec_h as f64, self.sample_rate);
                    let sample_h = small_h as f64;
                    let x_line = snap_stroke_coord(LPAD);
                    for tick in spec.ticks(sample_h) {
                        let y = TPAD + tick.pos;
                        let y_line = snap_stroke_coord(y);
                        frame.fill_text(Text {
                            content: tick.label,
                            position: snap_point(LPAD - TICK_GAP, y),
                            color: typography::COLOR_PRIMARY,
                            size: FONT_SMALL_SIZE.into(),
                            font: ui_regular,
                            align_x: iced::widget::text::Alignment::Right,
                            align_y: alignment::Vertical::Center,
                            shaping: Shaping::Advanced,
                            ..Text::default()
                        });
                        let line = Path::line(
                            Point::new(x_line, y_line),
                            Point::new(x_line - TICK_LEN, y_line),
                        );
                        frame.stroke(&line, white_stroke);
                    }
                }

                // White border around spectrogram
                let border = Path::rectangle(
                    Point::new(snap_stroke_coord(LPAD), snap_stroke_coord(TPAD)),
                    Size::new(spec_w.round(), spec_h.round()),
                );
                frame.stroke(&border, white_stroke);

                // Palette bar
                let pal_rect = Rectangle::new(
                    Point::new(w - RPAD + GAP, TPAD),
                    Size::new(RULER, spec_h + 1.0),
                );
                frame.draw_image(pal_rect, self.palette_handle);

                // Spectral density ruler (right)
                let spec = density_ruler_spec(spec_h as f64, self.urange, self.lrange);
                let sample_h = small_h as f64;
                let rx = w - RPAD + GAP + RULER;
                let rx_line = snap_stroke_coord(rx);
                for tick in spec.ticks(sample_h) {
                    let y = TPAD + tick.pos;
                    let y_line = snap_stroke_coord(y);
                    frame.fill_text(Text {
                        content: tick.label,
                        position: snap_point(rx + TICK_GAP, y),
                        color: typography::COLOR_PRIMARY,
                        size: FONT_SMALL_SIZE.into(),
                        font: ui_regular,
                        align_x: iced::widget::text::Alignment::Left,
                        align_y: alignment::Vertical::Center,
                        shaping: Shaping::Advanced,
                        ..Text::default()
                    });
                    let line = Path::line(
                        Point::new(rx_line, y_line),
                        Point::new(rx_line + TICK_LEN, y_line),
                    );
                    frame.stroke(&line, white_stroke);
                }
            }
        });

        // Lightweight dynamic hover crosshair overlay (drawn without rebuilding static spectrogram geometry)
        if spec_w > 1.0
            && spec_h > 1.0
            && self.has_file
            && self.duration > 0.0
            && self.sample_rate > 0
        {
            let spec_rect = Rectangle::new(Point::new(LPAD, TPAD), Size::new(spec_w, spec_h));
            if let Some(pos) = cursor.position_in(bounds)
                && spec_rect.contains(pos)
            {
                let mut overlay = canvas::Frame::new(renderer, bounds.size());
                let rel_x = ((pos.x - LPAD) / spec_w).clamp(0.0, 1.0);
                let rel_y = ((pos.y - TPAD) / spec_h).clamp(0.0, 1.0);
                let time_sec = rel_x as f64 * self.duration;
                let freq_hz = (1.0 - rel_y as f64) * (self.sample_rate as f64 / 2.0);
                let mins = (time_sec as u64) / 60;
                let secs = time_sec - (mins as f64 * 60.0);
                let readout = format!("{mins}:{secs:04.1}  |  {:.2} kHz", freq_hz / 1000.0);

                let cross_stroke = Stroke::default()
                    .with_color(Color::from_rgba(1.0, 1.0, 1.0, 0.25))
                    .with_width(1.0);
                overlay.stroke(
                    &Path::line(Point::new(pos.x, TPAD), Point::new(pos.x, TPAD + spec_h)),
                    cross_stroke,
                );
                overlay.stroke(
                    &Path::line(Point::new(LPAD, pos.y), Point::new(LPAD + spec_w, pos.y)),
                    cross_stroke,
                );

                let box_w = 176.0;
                let box_h = 24.0;
                let bx = LPAD + spec_w - box_w - 6.0;
                let by = TPAD + 6.0;
                overlay.fill_rectangle(
                    Point::new(bx, by),
                    Size::new(box_w, box_h),
                    Color::from_rgba(0.0, 0.0, 0.0, 0.72),
                );
                overlay.fill_text(Text {
                    content: readout,
                    position: snap_point(bx + box_w / 2.0, by + box_h / 2.0),
                    color: typography::COLOR_PRIMARY,
                    size: FONT_BADGE_SIZE.into(),
                    font: typography::font_mono(),
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: alignment::Vertical::Center,
                    shaping: Shaping::Advanced,
                    ..Text::default()
                });

                return vec![static_layer, overlay.into_geometry()];
            }
        }

        vec![static_layer]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_display_text_handles_widths_and_utf8() {
        assert_eq!(trim_display_text("", 100.0, 7.0, true), "");
        assert_eq!(trim_display_text("hello", 0.0, 7.0, true), "");
        assert_eq!(trim_display_text("hello", 100.0, 7.0, true), "hello");

        // Width allowing <= 3 characters returns "..."
        assert_eq!(trim_display_text("abcdef", 21.0, 7.0, true), "...");

        // End trim and start trim
        assert_eq!(trim_display_text("abcdefghij", 49.0, 7.0, true), "abcd...");
        assert_eq!(trim_display_text("abcdefghij", 49.0, 7.0, false), "...ghij");

        // Multi-byte UTF-8 characters do not panic on char boundaries
        assert_eq!(
            trim_display_text("音楽ファイル.flac", 49.0, 7.0, true),
            "音楽ファ..."
        );
        assert_eq!(
            trim_display_text("音楽ファイル.flac", 49.0, 7.0, false),
            "...flac"
        );
    }
}
