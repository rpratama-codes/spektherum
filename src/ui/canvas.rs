use iced::alignment;
use iced::mouse;
use iced::widget::canvas::{self, Geometry, Path, Stroke, Text};
use iced::widget::image::Handle;
use iced::{Color, Point, Rectangle, Renderer, Size, Theme};

use crate::render::ruler::{
    BPAD, GAP, LPAD, RPAD, RULER, TICK_GAP, TICK_LEN, TPAD, density_ruler_spec, freq_ruler_spec,
    time_ruler_spec,
};
use crate::ui::typography;
use crate::{PACKAGE_NAME, PACKAGE_VERSION};

pub struct SpectrogramCanvas<'a> {
    pub spec_handle: Option<&'a Handle>,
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

const FONT_NORMAL_SIZE: f32 = typography::SIZE_MENU;
const FONT_LARGE_SIZE: f32 = typography::SIZE_HEADING;
const FONT_SMALL_SIZE: f32 = typography::SIZE_CAPTION;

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
        let mut frame = canvas::Frame::new(renderer, bounds.size());
        let w = bounds.width;
        let h = bounds.height;

        // Pure black background
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), Color::BLACK);

        let spec_w = w - LPAD - RPAD;
        let spec_h = h - TPAD - BPAD;

        let normal_h = FONT_NORMAL_SIZE * 1.25;
        let large_h = FONT_LARGE_SIZE * 1.25;
        let small_h = FONT_SMALL_SIZE * 1.25;

        let ui_regular = typography::font_regular();
        let ui_bold = typography::font_bold();
        let ui_mono = typography::font_mono();

        // Top-right Spektherum version badge (stacked so name and version never overlap)
        let badge_x = w - RPAD + GAP;
        frame.fill_text(Text {
            content: PACKAGE_NAME.to_string(),
            position: Point::new(badge_x, TPAD - GAP - small_h - normal_h - 2.0),
            color: Color::WHITE,
            size: FONT_NORMAL_SIZE.into(),
            font: ui_bold,
            ..Text::default()
        });
        frame.fill_text(Text {
            content: PACKAGE_VERSION.to_string(),
            position: Point::new(badge_x, TPAD - GAP - small_h),
            color: Color::from_rgb(0.85, 0.85, 0.85),
            size: FONT_SMALL_SIZE.into(),
            font: ui_regular,
            ..Text::default()
        });

        let white_stroke = Stroke::default().with_color(Color::WHITE).with_width(1.0);

        if spec_w > 1.0 && spec_h > 1.0 {
            let spec_rect = Rectangle::new(Point::new(LPAD, TPAD), Size::new(spec_w, spec_h));

            // Draw spectrogram image
            if let Some(handle) = self.spec_handle {
                frame.draw_image(spec_rect, handle);
            } else if !self.has_file {
                frame.fill_text(Text {
                    content: "Drop an audio file here, double-click, or press Ctrl+O to open"
                        .to_string(),
                    position: Point::new(LPAD + spec_w / 2.0, TPAD + spec_h / 2.0),
                    color: typography::COLOR_MUTED,
                    size: typography::SIZE_HEADING.into(),
                    font: ui_regular,
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: alignment::Vertical::Center,
                    ..Text::default()
                });
            }

            // Title (filename or full path)
            if !self.title.is_empty() {
                let trimmed = trim_display_text(&self.title, spec_w, 7.6, false);
                frame.fill_text(Text {
                    content: trimmed,
                    position: Point::new(LPAD, TPAD - 2.0 * GAP - normal_h - large_h),
                    color: Color::WHITE,
                    size: FONT_LARGE_SIZE.into(),
                    font: ui_bold,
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
                let trimmed = trim_display_text(&desc_text, spec_w, 6.8, true);
                frame.fill_text(Text {
                    content: trimmed,
                    position: Point::new(LPAD, TPAD - GAP - normal_h),
                    color: Color::WHITE,
                    size: FONT_NORMAL_SIZE.into(),
                    font: ui_regular,
                    ..Text::default()
                });
            }

            // Time ruler (bottom)
            if self.duration > 0.0 {
                let spec = time_ruler_spec(spec_w as f64, self.duration);
                let sample_w = 34.0;
                let y = h - BPAD;
                for tick in spec.ticks(sample_w) {
                    let x = LPAD + tick.pos;
                    frame.fill_text(Text {
                        content: tick.label,
                        position: Point::new(x, y + TICK_GAP),
                        color: Color::WHITE,
                        size: FONT_SMALL_SIZE.into(),
                        font: ui_regular,
                        align_x: iced::widget::text::Alignment::Center,
                        align_y: alignment::Vertical::Top,
                        ..Text::default()
                    });
                    let line = Path::line(Point::new(x, y), Point::new(x, y + TICK_LEN));
                    frame.stroke(&line, white_stroke);
                }
            }

            // Frequency ruler (left)
            if self.sample_rate > 0 {
                let spec = freq_ruler_spec(spec_h as f64, self.sample_rate);
                let sample_h = small_h as f64;
                for tick in spec.ticks(sample_h) {
                    let y = TPAD + tick.pos;
                    frame.fill_text(Text {
                        content: tick.label,
                        position: Point::new(LPAD - TICK_GAP, y),
                        color: Color::WHITE,
                        size: FONT_SMALL_SIZE.into(),
                        font: ui_regular,
                        align_x: iced::widget::text::Alignment::Right,
                        align_y: alignment::Vertical::Center,
                        ..Text::default()
                    });
                    let line = Path::line(Point::new(LPAD, y), Point::new(LPAD - TICK_LEN, y));
                    frame.stroke(&line, white_stroke);
                }
            }

            // Hover crosshair readout inside spectrogram
            if self.has_file
                && self.duration > 0.0
                && self.sample_rate > 0
                && let Some(pos) = cursor.position_in(bounds)
                && spec_rect.contains(pos)
            {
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
                frame.stroke(
                    &Path::line(Point::new(pos.x, TPAD), Point::new(pos.x, TPAD + spec_h)),
                    cross_stroke,
                );
                frame.stroke(
                    &Path::line(Point::new(LPAD, pos.y), Point::new(LPAD + spec_w, pos.y)),
                    cross_stroke,
                );

                let box_w = 148.0;
                let box_h = 20.0;
                let bx = LPAD + spec_w - box_w - 6.0;
                let by = TPAD + 6.0;
                frame.fill_rectangle(
                    Point::new(bx, by),
                    Size::new(box_w, box_h),
                    Color::from_rgba(0.0, 0.0, 0.0, 0.72),
                );
                frame.fill_text(Text {
                    content: readout,
                    position: Point::new(bx + box_w / 2.0, by + box_h / 2.0),
                    color: typography::COLOR_PRIMARY,
                    size: typography::SIZE_BADGE.into(),
                    font: ui_mono,
                    align_x: iced::widget::text::Alignment::Center,
                    align_y: alignment::Vertical::Center,
                    ..Text::default()
                });
            }

            // White border around spectrogram
            let border = Path::rectangle(
                Point::new(LPAD + 0.5, TPAD + 0.5),
                Size::new(spec_w, spec_h),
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
            for tick in spec.ticks(sample_h) {
                let y = TPAD + tick.pos;
                frame.fill_text(Text {
                    content: tick.label,
                    position: Point::new(rx + TICK_GAP, y),
                    color: Color::WHITE,
                    size: FONT_SMALL_SIZE.into(),
                    font: ui_regular,
                    align_x: iced::widget::text::Alignment::Left,
                    align_y: alignment::Vertical::Center,
                    ..Text::default()
                });
                let line = Path::line(Point::new(rx, y), Point::new(rx + TICK_LEN, y));
                frame.stroke(&line, white_stroke);
            }
        }

        vec![frame.into_geometry()]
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
