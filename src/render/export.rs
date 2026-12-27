use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use image::{DynamicImage, Rgba, RgbaImage, imageops};

use crate::core::palette::{Palette, build_palette_rgba};
use crate::render::buffer::SpectrogramBuffer;
use crate::render::ruler::{
    BPAD, GAP, LPAD, RPAD, RULER, RulerPosition, TICK_GAP, TICK_LEN, TPAD, density_ruler_spec,
    freq_ruler_spec, time_ruler_spec,
};
use crate::{PACKAGE_NAME, PACKAGE_VERSION};

/// Supported raster formats for spectrogram image export.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ExportImageFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
    Bmp,
}

impl ExportImageFormat {
    pub const ALL: [ExportImageFormat; 4] = [
        ExportImageFormat::Png,
        ExportImageFormat::Jpeg,
        ExportImageFormat::Webp,
        ExportImageFormat::Bmp,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ExportImageFormat::Png => "PNG",
            ExportImageFormat::Jpeg => "JPEG",
            ExportImageFormat::Webp => "WebP",
            ExportImageFormat::Bmp => "BMP",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            ExportImageFormat::Png => "png",
            ExportImageFormat::Jpeg => "jpg",
            ExportImageFormat::Webp => "webp",
            ExportImageFormat::Bmp => "bmp",
        }
    }

    pub fn config_value(self) -> &'static str {
        match self {
            ExportImageFormat::Png => "png",
            ExportImageFormat::Jpeg => "jpeg",
            ExportImageFormat::Webp => "webp",
            ExportImageFormat::Bmp => "bmp",
        }
    }

    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "jpg" | "jpeg" => ExportImageFormat::Jpeg,
            "webp" => ExportImageFormat::Webp,
            "bmp" => ExportImageFormat::Bmp,
            _ => ExportImageFormat::Png,
        }
    }

    fn to_image_format(self) -> image::ImageFormat {
        match self {
            ExportImageFormat::Png => image::ImageFormat::Png,
            ExportImageFormat::Jpeg => image::ImageFormat::Jpeg,
            ExportImageFormat::Webp => image::ImageFormat::WebP,
            ExportImageFormat::Bmp => image::ImageFormat::Bmp,
        }
    }
}

/// Parameters required to render a complete spectrogram image (for image export).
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

fn fc_match_font_file(pattern: &str) -> Option<PathBuf> {
    let out = Command::new("fc-match")
        .args([pattern, "--format=%{file}"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if path.is_empty() {
        None
    } else {
        Some(PathBuf::from(path))
    }
}

fn detect_os_sans_family_for_export() -> Option<String> {
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "font-name"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let raw = String::from_utf8_lossy(&out.stdout);
    let trimmed = raw.trim().trim_matches(|c| c == '\'' || c == '"').trim();
    let before_comma = trimmed.split(',').next().unwrap_or(trimmed).trim();
    let mut tokens: Vec<&str> = before_comma.split_whitespace().collect();
    while let Some(last) = tokens.last() {
        let num = last.trim_end_matches("px").trim_end_matches("pt");
        if !num.is_empty() && num.parse::<f32>().is_ok() {
            tokens.pop();
        } else {
            break;
        }
    }
    let family = tokens.join(" ");
    if family.is_empty() {
        None
    } else {
        Some(family)
    }
}

fn load_system_font(bold: bool) -> Option<FontVec> {
    // 1. Prefer the current OS desktop theme font resolved via fontconfig.
    let mut dynamic_candidates: Vec<PathBuf> = Vec::new();
    if let Some(family) = detect_os_sans_family_for_export() {
        let pattern = if bold {
            format!("{family}:bold")
        } else {
            family
        };
        if let Some(p) = fc_match_font_file(&pattern) {
            dynamic_candidates.push(p);
        }
    }
    let generic = if bold {
        "sans-serif:bold"
    } else {
        "sans-serif"
    };
    if let Some(p) = fc_match_font_file(generic) {
        dynamic_candidates.push(p);
    }

    for path in dynamic_candidates {
        if let Ok(bytes) = fs::read(&path)
            && let Ok(font) = FontVec::try_from_vec(bytes)
        {
            return Some(font);
        }
    }

    // 2. Fallback to standard Linux static TrueType font paths.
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

    // Spektherum version badge (stacked so longer brand name fits cleanly in RPAD)
    if let (Some(nf), Some(bf)) = (normal_font.as_ref(), bold_font) {
        let bx = (w as i32 - rpad + gap) as f32;
        let by = tpad as f32 - gap as f32 - small_h - normal_h - 2.0;
        draw_text(&mut img, bf, normal_scale, bx, by, PACKAGE_NAME);
        draw_text(
            &mut img,
            nf,
            small_scale,
            bx,
            tpad as f32 - gap as f32 - small_h,
            PACKAGE_VERSION,
        );
    }

    if spec_w > 0 && spec_h > 0 {
        // Draw scaled spectrogram bitmap
        if params.buffer.width > 0
            && params.buffer.height > 0
            && params.buffer.has_data
            && let Some(src) = RgbaImage::from_raw(
                params.buffer.width as u32,
                params.buffer.height as u32,
                params.buffer.rgba.clone(),
            )
        {
            let scaled = imageops::resize(
                &src,
                spec_w as u32,
                spec_h as u32,
                imageops::FilterType::Triangle,
            );
            imageops::replace(&mut img, &scaled, lpad as i64, tpad as i64);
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
                    draw_text(
                        &mut img,
                        nf,
                        small_scale,
                        tx - lw / 2.0,
                        ty + TICK_GAP,
                        &tick.label,
                    );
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
                    draw_text(
                        &mut img,
                        nf,
                        small_scale,
                        rx + TICK_GAP,
                        ty - lh / 2.0,
                        &tick.label,
                    );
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
    save_image(path, params, ExportImageFormat::Png)
}

/// Renders and saves the spectrogram image in the requested raster format.
/// Automatically creates missing parent directories.
pub fn save_image(
    path: &Path,
    params: &RenderParams<'_>,
    format: ExportImageFormat,
) -> Result<(), String> {
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create folder {}: {e}", parent.display()))?;
    }

    let img = render_to_image(params);
    let result = match format {
        ExportImageFormat::Jpeg => {
            // JPEG does not support alpha; convert RGBA -> RGB cleanly.
            let rgb = DynamicImage::ImageRgba8(img).to_rgb8();
            rgb.save_with_format(path, format.to_image_format())
        }
        ExportImageFormat::Png | ExportImageFormat::Webp | ExportImageFormat::Bmp => {
            img.save_with_format(path, format.to_image_format())
        }
    };

    result.map_err(|e| format!("Failed to save {} {}: {e}", format.name(), path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn render_to_image_draws_border_spectrogram_and_palette() {
        let mut buf = SpectrogramBuffer::new(32, 16);
        for col in 0..32 {
            buf.set_column(col, &[-20.0; 16], Palette::Mono, -120, 0);
        }

        let params = RenderParams {
            width: 320,
            height: 240,
            buffer: &buf,
            palette: Palette::Mono,
            urange: 0,
            lrange: -120,
            duration: 10.0,
            sample_rate: 48_000,
            title: "test.flac",
            description: "FLAC, 48000 Hz, 16 bits",
        };

        let img = render_to_image(&params);
        assert_eq!(img.width(), 320);
        assert_eq!(img.height(), 240);

        // White border corners around spectrogram area
        let white = Rgba([255, 255, 255, 255]);
        assert_eq!(*img.get_pixel(LPAD as u32, TPAD as u32), white);
        assert_eq!(
            *img.get_pixel(320 - RPAD as u32 - 1, 240 - BPAD as u32 - 1),
            white
        );

        // Interior of spectrogram is non-black because buffer has -20 dB data
        let center_px = img.get_pixel(LPAD as u32 + 20, TPAD as u32 + 20);
        assert!(center_px[0] > 150);

        // Top of Mono palette bar is bright
        let pal_x = 320 - RPAD as u32 + GAP as u32 + 2;
        let pal_top = img.get_pixel(pal_x, TPAD as u32);
        assert!(pal_top[0] > 200);
    }

    #[test]
    fn render_to_image_handles_tiny_and_zero_dimensions() {
        let buf = SpectrogramBuffer::empty();
        for (w, h, exp_w, exp_h) in [(0, 0, 1, 1), (40, 30, 40, 30)] {
            let params = RenderParams {
                width: w,
                height: h,
                buffer: &buf,
                palette: Palette::Spectrum,
                urange: 0,
                lrange: -120,
                duration: 0.0,
                sample_rate: 0,
                title: "",
                description: "",
            };
            let img = render_to_image(&params);
            assert_eq!((img.width(), img.height()), (exp_w, exp_h));
        }
    }

    #[test]
    fn trim_text_truncates_start_and_end_when_font_available() {
        let Some(font) = load_system_font(false) else {
            return;
        };
        let scale = PxScale::from(12.0);
        assert_eq!(trim_text(&font, scale, "short", 500.0, true), "short");
        assert_eq!(trim_text(&font, scale, "short", 0.0, true), "");

        let long = "/very/long/path/to/some/audio/file/name/spectrogram.flac";
        let end_trimmed = trim_text(&font, scale, long, 120.0, true);
        assert!(end_trimmed.ends_with("..."));
        assert!(measure_text(&font, scale, &end_trimmed).0 <= 120.0);

        let start_trimmed = trim_text(&font, scale, long, 120.0, false);
        assert!(start_trimmed.starts_with("..."));
        assert!(measure_text(&font, scale, &start_trimmed).0 <= 120.0);
    }

    #[test]
    fn save_image_writes_png_jpeg_webp_and_bmp() {
        let mut buf = SpectrogramBuffer::new(16, 8);
        for col in 0..16 {
            buf.set_column(col, &[-30.0; 8], Palette::Spectrum, -120, 0);
        }
        let params = RenderParams {
            width: 240,
            height: 180,
            buffer: &buf,
            palette: Palette::Spectrum,
            urange: 0,
            lrange: -120,
            duration: 5.0,
            sample_rate: 44_100,
            title: "demo.flac",
            description: "FLAC, 44100 Hz",
        };

        let pid = std::process::id();
        for fmt in ExportImageFormat::ALL {
            let out = std::env::temp_dir().join(format!(
                "spektherum_fmt_test_{pid}_{}.{}",
                fmt.config_value(),
                fmt.extension()
            ));
            save_image(&out, &params, fmt).unwrap_or_else(|e| panic!("save {fmt:?} failed: {e}"));
            let meta = fs::metadata(&out).expect("saved file metadata");
            assert!(meta.len() > 100, "unexpectedly tiny {fmt:?} output");
            let _ = fs::remove_file(&out);
        }
    }
}
