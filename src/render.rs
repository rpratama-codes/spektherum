use std::fs;
use std::path::Path;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use image::{Rgba, RgbaImage, imageops};

use crate::palette::{Palette, build_palette_rgba, palette_rgba};
use crate::ruler::{
    BPAD, GAP, LPAD, RPAD, RULER, RulerPosition, TICK_GAP, TICK_LEN, TPAD, density_ruler_spec,
    freq_ruler_spec, time_ruler_spec,
};

pub const PACKAGE_NAME: &str = "Spek-X";
pub const PACKAGE_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Holds the raw dB spectrogram matrix and its RGBA pixel representation.
#[derive(Debug, Clone)]
pub struct SpectrogramBuffer {
    pub width: usize,
    pub height: usize,
    /// Column-major raw dBFS values: `values[col * height + band]`.
    pub values: Vec<f32>,
    /// Row-major RGBA pixels (`width * height * 4`), top-down (high freq at y=0).
    pub rgba: Vec<u8>,
    pub has_data: bool,
}

impl SpectrogramBuffer {
    pub fn empty() -> Self {
        Self {
            width: 0,
            height: 0,
            values: Vec::new(),
            rgba: Vec::new(),
            has_data: false,
        }
    }

    pub fn new(width: usize, height: usize) -> Self {
        let len = width * height;
        let mut rgba = vec![0u8; len * 4];
        for px in rgba.chunks_exact_mut(4) {
            px[3] = 255;
        }
        Self {
            width,
            height,
            values: vec![f32::NEG_INFINITY; len],
            rgba,
            has_data: false,
        }
    }

    pub fn set_column(
        &mut self,
        col: usize,
        bands: &[f32],
        palette: Palette,
        lrange: i32,
        urange: i32,
    ) {
        if col >= self.width || bands.len() != self.height {
            return;
        }
        let col_offset = col * self.height;
        self.values[col_offset..col_offset + self.height].copy_from_slice(bands);

        let range = (urange - lrange).max(1) as f64;
        let ur = urange as f64;
        let lr = lrange as f64;

        for (y, &val) in bands.iter().enumerate() {
            let clamped = (val as f64).clamp(lr, ur);
            let level = (clamped - lr) / range;
            let color = palette_rgba(palette, level);
            let row = self.height - y - 1;
            let idx = (row * self.width + col) * 4;
            self.rgba[idx..idx + 4].copy_from_slice(&color);
        }
        self.has_data = true;
    }

    /// Re-render RGBA pixels from cached dB values (instant palette / dB range change).
    pub fn recolor(&mut self, palette: Palette, lrange: i32, urange: i32) {
        if self.width == 0 || self.height == 0 {
            return;
        }
        let range = (urange - lrange).max(1) as f64;
        let ur = urange as f64;
        let lr = lrange as f64;

        for col in 0..self.width {
            let col_offset = col * self.height;
            for y in 0..self.height {
                let val = self.values[col_offset + y];
                let color = if val.is_infinite() && val.is_sign_negative() {
                    [0, 0, 0, 255]
                } else {
                    let clamped = (val as f64).clamp(lr, ur);
                    let level = (clamped - lr) / range;
                    palette_rgba(palette, level)
                };
                let row = self.height - y - 1;
                let idx = (row * self.width + col) * 4;
                self.rgba[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }
}

/// Parameters required to render a complete spectrogram image (for PNG export).
pub struct RenderParams<'a> {
    pub width: u32,
    pub height: u32,
    pub buffer: &'a SpectrogramBuffer,
    pub palette: Palette,
    pub urange: i32,
    pub lrange: i32,
    pub duration: f64,
    pub sample_rate: u32,
    pub title: &'a str,
    pub description: &'a str,
}

fn load_system_font(bold: bool) -> Option<FontVec> {
    let candidates: &[&str] = if bold {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/freefont/FreeSansBold.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/freefont/FreeSans.ttf",
        ]
    };

    for path in candidates {
        if let Ok(bytes) = fs::read(path)
            && let Ok(font) = FontVec::try_from_vec(bytes)
        {
            return Some(font);
        }
    }
    None
}

fn measure_text(font: &FontVec, scale: PxScale, text: &str) -> (f32, f32) {
    let scaled = font.as_scaled(scale);
    let mut width = 0.0f32;
    let mut prev = None;
    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            width += scaled.kern(p, gid);
        }
        width += scaled.h_advance(gid);
        prev = Some(gid);
    }
    let height = scaled.ascent() - scaled.descent();
    (width, height)
}

fn draw_text(img: &mut RgbaImage, font: &FontVec, scale: PxScale, x: f32, y: f32, text: &str) {
    let scaled = font.as_scaled(scale);
    let baseline = y + scaled.ascent();
    let mut cursor_x = x;
    let mut prev = None;
    let img_w = img.width() as i32;
    let img_h = img.height() as i32;

    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            cursor_x += scaled.kern(p, gid);
        }
        let glyph = gid.with_scale_and_position(scale, point(cursor_x, baseline));
        if let Some(outlined) = font.outline_glyph(glyph) {
            let bounds = outlined.px_bounds();
            outlined.draw(|gx, gy, cov| {
                let px = bounds.min.x as i32 + gx as i32;
                let py = bounds.min.y as i32 + gy as i32;
                if px >= 0 && py >= 0 && px < img_w && py < img_h {
                    let alpha = cov.clamp(0.0, 1.0);
                    let dst = img.get_pixel_mut(px as u32, py as u32);
                    for c in 0..3 {
                        let blended = dst[c] as f32 * (1.0 - alpha) + 255.0 * alpha;
                        dst[c] = blended.round().clamp(0.0, 255.0) as u8;
                    }
                    dst[3] = 255;
                }
            });
        }
        cursor_x += scaled.h_advance(gid);
        prev = Some(gid);
    }
}

fn trim_text(font: &FontVec, scale: PxScale, s: &str, max_width: f32, trim_end: bool) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    if measure_text(font, scale, s).0 <= max_width {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let fix = "...";
    let mut lo = 0usize;
    let mut hi = chars.len();
    while hi - lo > 1 {
        let mid = (lo + hi) / 2;
        let candidate = if trim_end {
            format!("{}{fix}", chars[..mid].iter().collect::<String>())
        } else {
            format!("{fix}{}", chars[mid..].iter().collect::<String>())
        };
        let too_wide = measure_text(font, scale, &candidate).0 > max_width;
        if trim_end != too_wide {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    if trim_end {
        format!("{}{fix}", chars[..lo].iter().collect::<String>())
    } else {
        format!("{fix}{}", chars[hi..].iter().collect::<String>())
    }
}

fn draw_hline(img: &mut RgbaImage, x0: i32, x1: i32, y: i32, color: Rgba<u8>) {
    if y < 0 || y >= img.height() as i32 {
        return;
    }
    let a = x0.min(x1).max(0);
    let b = x0.max(x1).min(img.width() as i32 - 1);
    for x in a..=b {
        img.put_pixel(x as u32, y as u32, color);
    }
}

fn draw_vline(img: &mut RgbaImage, x: i32, y0: i32, y1: i32, color: Rgba<u8>) {
    if x < 0 || x >= img.width() as i32 {
        return;
    }
    let a = y0.min(y1).max(0);
    let b = y0.max(y1).min(img.height() as i32 - 1);
    for y in a..=b {
        img.put_pixel(x as u32, y as u32, color);
    }
}

/// Render the full spectrogram view (axes, rulers, palette, labels, border) into an `RgbaImage`.
pub fn render_to_image(params: &RenderParams<'_>) -> RgbaImage {
    let w = params.width.max(1);
    let h = params.height.max(1);
    let mut img = RgbaImage::from_pixel(w, h, Rgba([0, 0, 0, 255]));
    let white = Rgba([255, 255, 255, 255]);

    let lpad = LPAD as i32;
    let tpad = TPAD as i32;
    let rpad = RPAD as i32;
    let bpad = BPAD as i32;
    let gap = GAP as i32;
    let ruler_w = RULER as i32;

    let spec_w = w as i32 - lpad - rpad;
    let spec_h = h as i32 - tpad - bpad;

    let normal_font = load_system_font(false);
    let bold_font_owned = load_system_font(true);
    let bold_font = bold_font_owned.as_ref().or(normal_font.as_ref());

    let normal_scale = PxScale::from(12.0);
    let large_scale = PxScale::from(13.5);
    let small_scale = PxScale::from(10.8);

    let (normal_h, large_h, small_h) = match (normal_font.as_ref(), bold_font) {
        (Some(nf), Some(bf)) => (
            measure_text(nf, normal_scale, "dummy").1,
            measure_text(bf, large_scale, "dummy").1,
            measure_text(nf, small_scale, "dummy").1,
        ),
        _ => (14.0, 16.0, 12.0),
    };

    // Spek-X version badge
    if let (Some(nf), Some(bf)) = (normal_font.as_ref(), bold_font) {
        let bx = (w as i32 - rpad + gap) as f32;
        let by = tpad as f32 - 2.0 * gap as f32 - 2.0 * normal_h;
        draw_text(&mut img, bf, normal_scale, bx, by, PACKAGE_NAME);
        let name_w = measure_text(bf, normal_scale, &format!("{PACKAGE_NAME} ")).0;
        draw_text(
            &mut img,
            nf,
            small_scale,
            bx + name_w,
            tpad as f32 - 2.0 * gap as f32 - normal_h - small_h,
            PACKAGE_VERSION,
        );
    }

    if spec_w > 0 && spec_h > 0 {
        // Draw scaled spectrogram bitmap
        if params.buffer.width > 0 && params.buffer.height > 0 && params.buffer.has_data {
            if let Some(src) = RgbaImage::from_raw(
                params.buffer.width as u32,
                params.buffer.height as u32,
                params.buffer.rgba.clone(),
            ) {
                let scaled = imageops::resize(
                    &src,
                    spec_w as u32,
                    spec_h as u32,
                    imageops::FilterType::Triangle,
                );
                imageops::replace(&mut img, &scaled, lpad as i64, tpad as i64);
            }
        }

        // Title and description
        if let (Some(nf), Some(bf)) = (normal_font.as_ref(), bold_font) {
            if !params.title.is_empty() {
                let trimmed = trim_text(bf, large_scale, params.title, spec_w as f32, false);
                draw_text(
                    &mut img,
                    bf,
                    large_scale,
                    lpad as f32,
                    tpad as f32 - 2.0 * gap as f32 - normal_h - large_h,
                    &trimmed,
                );
            }
            if !params.description.is_empty() {
                let trimmed = trim_text(nf, normal_scale, params.description, spec_w as f32, true);
                draw_text(
                    &mut img,
                    nf,
                    normal_scale,
                    lpad as f32,
                    tpad as f32 - gap as f32 - normal_h,
                    &trimmed,
                );
            }

            // Time ruler (bottom)
            if params.duration > 0.0 {
                let spec = time_ruler_spec(spec_w as f64, params.duration);
                let sample_w = measure_text(nf, small_scale, "00:00").0 as f64;
                for tick in spec.ticks(sample_w) {
                    let tx = lpad as f32 + tick.pos;
                    let ty = (h as i32 - bpad) as f32;
                    let (lw, _) = measure_text(nf, small_scale, &tick.label);
                    draw_text(&mut img, nf, small_scale, tx - lw / 2.0, ty + TICK_GAP, &tick.label);
                    draw_vline(
                        &mut img,
                        tx.round() as i32,
                        ty.round() as i32,
                        (ty + TICK_LEN).round() as i32,
                        white,
                    );
                }
            }

            // Frequency ruler (left)
            if params.sample_rate > 0 {
                let spec = freq_ruler_spec(spec_h as f64, params.sample_rate);
                let sample_h = measure_text(nf, small_scale, "00 kHz").1 as f64;
                for tick in spec.ticks(sample_h) {
                    let tx = lpad as f32;
                    let ty = tpad as f32 + tick.pos;
                    let (lw, lh) = measure_text(nf, small_scale, &tick.label);
                    draw_text(
                        &mut img,
                        nf,
                        small_scale,
                        tx - lw - TICK_GAP,
                        ty - lh / 2.0,
                        &tick.label,
                    );
                    draw_hline(
                        &mut img,
                        tx.round() as i32,
                        (tx - TICK_LEN).round() as i32,
                        ty.round() as i32,
                        white,
                    );
                }
            }
        }

        // Border around spectrogram
        draw_hline(&mut img, lpad, lpad + spec_w - 1, tpad, white);
        draw_hline(&mut img, lpad, lpad + spec_w - 1, tpad + spec_h - 1, white);
        draw_vline(&mut img, lpad, tpad, tpad + spec_h - 1, white);
        draw_vline(&mut img, lpad + spec_w - 1, tpad, tpad + spec_h - 1, white);

        // Palette bar
        let pal_h = (spec_h + 1).max(1) as u32;
        let pal_rgba = build_palette_rgba(params.palette, ruler_w as u32, pal_h);
        if let Some(pal_img) = RgbaImage::from_raw(ruler_w as u32, pal_h, pal_rgba) {
            imageops::replace(
                &mut img,
                &pal_img,
                (w as i32 - rpad + gap) as i64,
                tpad as i64,
            );
        }

        // Density ruler (right)
        if let Some(nf) = &normal_font {
            let spec = density_ruler_spec(spec_h as f64, params.urange, params.lrange);
            let sample_h = measure_text(nf, small_scale, "-00 dB").1 as f64;
            let rx = (w as i32 - rpad + gap + ruler_w) as f32;
            for tick in spec.ticks(sample_h) {
                let ty = tpad as f32 + tick.pos;
                let (_, lh) = measure_text(nf, small_scale, &tick.label);
                if spec.pos == RulerPosition::Right {
                    draw_text(&mut img, nf, small_scale, rx + TICK_GAP, ty - lh / 2.0, &tick.label);
                    draw_hline(
                        &mut img,
                        rx.round() as i32,
                        (rx + TICK_LEN).round() as i32,
                        ty.round() as i32,
                        white,
                    );
                }
            }
        }
    }

    img
}

pub fn save_png(path: &Path, params: &RenderParams<'_>) -> Result<(), String> {
    let img = render_to_image(params);
    img.save(path)
        .map_err(|e| format!("Failed to save PNG {}: {e}", path.display()))
}
