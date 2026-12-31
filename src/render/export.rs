use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use ab_glyph::{Font, FontVec, PxScale, ScaleFont, point};
use image::{DynamicImage, ImageBuffer, Rgba, RgbaImage, imageops};

use crate::core::palette::{Palette, build_palette_rgba16, dither_u16_to_u8};
use crate::render::buffer::SpectrogramBuffer;
use crate::render::ruler::{
    BPAD, GAP, LPAD, RPAD, RULER, RulerPosition, SPEC_FONT_LARGE, SPEC_FONT_NORMAL,
    SPEC_FONT_SMALL, TICK_GAP, TICK_LEN, TPAD, density_ruler_spec, freq_ruler_spec,
    time_ruler_spec,
};
use crate::{PACKAGE_NAME, PACKAGE_VERSION};

/// 16-bit-per-channel RGBA image buffer used for high-bit-depth spectrogram rendering and PNG export.
pub type Rgba16Image = ImageBuffer<Rgba<u16>, Vec<u16>>;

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

fn is_variable_font_path(path: &Path) -> bool {
    path.file_name()
        .and_then(|n| n.to_str())
        .is_some_and(|n| n.contains('[') && n.contains(']'))
}

fn load_system_font(bold: bool) -> Option<FontVec> {
    // 1. Prefer static TrueType fonts matching the OS theme via fontconfig.
    // Skip variable font files (e.g. `UbuntuSans[wdth,wght].ttf`) because `ab_glyph`
    // does not evaluate variable weight axes and renders them at default/unhinted weight.
    let mut dynamic_candidates: Vec<PathBuf> = Vec::new();
    if let Some(family) = detect_os_sans_family_for_export() {
        let pattern = if bold {
            format!("{family}:bold")
        } else {
            family
        };
        if let Some(p) = fc_match_font_file(&pattern)
            && !is_variable_font_path(&p)
        {
            dynamic_candidates.push(p);
        }
    }
    let generic = if bold {
        "sans-serif:bold"
    } else {
        "sans-serif"
    };
    if let Some(p) = fc_match_font_file(generic)
        && !is_variable_font_path(&p)
    {
        dynamic_candidates.push(p);
    }

    for path in dynamic_candidates {
        if let Ok(bytes) = fs::read(&path)
            && let Ok(font) = FontVec::try_from_vec(bytes)
        {
            return Some(font);
        }
    }

    // 2. Fallback to standard Linux and macOS static TrueType font paths.
    let candidates: &[&str] = if bold {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/TTF/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans-Bold.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Bold.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Bold.ttf",
            "/usr/share/fonts/truetype/freefont/FreeSansBold.ttf",
            "/System/Library/Fonts/Supplemental/Arial Bold.ttf",
            "/System/Library/Fonts/Supplemental/Verdana Bold.ttf",
            "/System/Library/Fonts/SFNS.ttf",
        ]
    } else {
        &[
            "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/TTF/DejaVuSans.ttf",
            "/usr/share/fonts/dejavu/DejaVuSans.ttf",
            "/usr/share/fonts/truetype/liberation/LiberationSans-Regular.ttf",
            "/usr/share/fonts/truetype/noto/NotoSans-Regular.ttf",
            "/usr/share/fonts/truetype/freefont/FreeSans.ttf",
            "/System/Library/Fonts/Supplemental/Arial.ttf",
            "/System/Library/Fonts/Supplemental/Verdana.ttf",
            "/System/Library/Fonts/SFNS.ttf",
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

/// Convert a CSS/Iced logical em font size into `ab_glyph`'s `PxScale`
/// (which scales `ascent - descent` rather than `units_per_em`).
fn em_to_px_scale(font: &FontVec, em_px: f32) -> PxScale {
    let ratio = font
        .units_per_em()
        .filter(|&upm| upm > 0.0)
        .map(|upm| font.height_unscaled() / upm)
        .unwrap_or(1.0);
    PxScale::from(em_px * ratio)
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

#[inline]
fn srgb_u16_to_linear(v: u16) -> f64 {
    let s = f64::from(v) / 65_535.0;
    if s <= 0.04045 {
        s / 12.92
    } else {
        ((s + 0.055) / 1.055).powf(2.4)
    }
}

#[inline]
fn linear_to_srgb_u16(l: f64) -> u16 {
    let c = l.clamp(0.0, 1.0);
    let s = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 65_535.0).round().clamp(0.0, 65_535.0) as u16
}

/// Render crisp anti-aliased text onto a 16-bit RGBA image using 4x4 supersampled
/// glyph rasterization and gamma-correct linear-light sRGB compositing.
fn draw_text16(img: &mut Rgba16Image, font: &FontVec, scale: PxScale, x: f32, y: f32, text: &str) {
    const SS: i32 = 4;
    const SS_F: f32 = SS as f32;
    const SS_AREA: f64 = (SS * SS) as f64;

    let scaled = font.as_scaled(scale);
    let hi_scale = PxScale {
        x: scale.x * SS_F,
        y: scale.y * SS_F,
    };
    let baseline = y.round() + scaled.ascent();
    let mut cursor_x = x.round();
    let mut prev = None;
    let img_w = img.width() as i32;
    let img_h = img.height() as i32;

    for ch in text.chars() {
        let gid = scaled.glyph_id(ch);
        if let Some(p) = prev {
            cursor_x += scaled.kern(p, gid);
        }
        let hi_glyph =
            gid.with_scale_and_position(hi_scale, point(cursor_x * SS_F, baseline * SS_F));
        if let Some(outlined) = font.outline_glyph(hi_glyph) {
            let bounds = outlined.px_bounds();
            let hi_min_x = bounds.min.x.floor() as i32;
            let hi_min_y = bounds.min.y.floor() as i32;
            let hi_max_x = bounds.max.x.ceil() as i32;
            let hi_max_y = bounds.max.y.ceil() as i32;

            let out_min_x = hi_min_x.div_euclid(SS);
            let out_min_y = hi_min_y.div_euclid(SS);
            let out_max_x = (hi_max_x - 1).div_euclid(SS);
            let out_max_y = (hi_max_y - 1).div_euclid(SS);

            if out_max_x >= out_min_x && out_max_y >= out_min_y {
                let gw = (out_max_x - out_min_x + 1) as usize;
                let gh = (out_max_y - out_min_y + 1) as usize;
                let mut cov_grid = vec![0.0f64; gw * gh];

                outlined.draw(|gx, gy, cov| {
                    let hx = hi_min_x + gx as i32;
                    let hy = hi_min_y + gy as i32;
                    let ox = hx.div_euclid(SS) - out_min_x;
                    let oy = hy.div_euclid(SS) - out_min_y;
                    if ox >= 0 && oy >= 0 && (ox as usize) < gw && (oy as usize) < gh {
                        cov_grid[oy as usize * gw + ox as usize] += f64::from(cov.clamp(0.0, 1.0));
                    }
                });

                for oy in 0..gh {
                    let py = out_min_y + oy as i32;
                    if py < 0 || py >= img_h {
                        continue;
                    }
                    for ox in 0..gw {
                        let px = out_min_x + ox as i32;
                        if px < 0 || px >= img_w {
                            continue;
                        }
                        let alpha = (cov_grid[oy * gw + ox] / SS_AREA).clamp(0.0, 1.0);
                        if alpha <= 0.0 {
                            continue;
                        }
                        let dst = img.get_pixel_mut(px as u32, py as u32);
                        for c in 0..3 {
                            let bg_lin = srgb_u16_to_linear(dst[c]);
                            let out_lin = bg_lin * (1.0 - alpha) + alpha;
                            dst[c] = linear_to_srgb_u16(out_lin);
                        }
                        dst[3] = u16::MAX;
                    }
                }
            }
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

fn draw_hline16(img: &mut Rgba16Image, x0: i32, x1: i32, y: i32, color: Rgba<u16>) {
    if y < 0 || y >= img.height() as i32 {
        return;
    }
    let a = x0.min(x1).max(0);
    let b = x0.max(x1).min(img.width() as i32 - 1);
    for x in a..=b {
        img.put_pixel(x as u32, y as u32, color);
    }
}

fn draw_vline16(img: &mut Rgba16Image, x: i32, y0: i32, y1: i32, color: Rgba<u16>) {
    if x < 0 || x >= img.width() as i32 {
        return;
    }
    let a = y0.min(y1).max(0);
    let b = y0.max(y1).min(img.height() as i32 - 1);
    for y in a..=b {
        img.put_pixel(x as u32, y as u32, color);
    }
}

fn export_threads(pixels: usize, rows: usize) -> usize {
    if pixels < 32_768 || rows < 4 {
        return 1;
    }
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .min(rows)
        .clamp(1, 16)
}

struct AxisTaps {
    start: usize,
    weights: Vec<f32>,
}

/// Precompute normalized triangle-filter (tent) sampling taps for a 1D resize pass.
fn build_triangle_taps(src_len: usize, dst_len: usize) -> Vec<AxisTaps> {
    let ratio = src_len as f64 / dst_len as f64;
    let scale = ratio.max(1.0);
    let support = scale;

    (0..dst_len)
        .map(|dst_i| {
            let center = (dst_i as f64 + 0.5) * ratio - 0.5;
            let left = (center - support).floor().max(0.0) as usize;
            let right = (center + support).ceil().min((src_len - 1) as f64).max(0.0) as usize;

            let mut weights = Vec::with_capacity(right.saturating_sub(left) + 1);
            let mut sum = 0.0f64;
            for src_i in left..=right {
                let d = ((src_i as f64 - center) / scale).abs();
                let w = (1.0 - d).max(0.0);
                weights.push(w as f32);
                sum += w;
            }
            if sum > 0.0 {
                let inv = (1.0 / sum) as f32;
                for w in &mut weights {
                    *w *= inv;
                }
            } else if !weights.is_empty() {
                weights[0] = 1.0;
            }
            AxisTaps {
                start: left,
                weights,
            }
        })
        .collect()
}

/// Multi-core separable triangle-filter resize for 16-bit RGBA spectrogram images.
fn resize_rgba16_parallel(src: &Rgba16Image, dst_w: u32, dst_h: u32) -> Rgba16Image {
    let (src_w, src_h) = src.dimensions();
    if src_w == dst_w && src_h == dst_h {
        return src.clone();
    }
    let sw = src_w as usize;
    let sh = src_h as usize;
    let dw = dst_w as usize;
    let dh = dst_h as usize;
    let src_raw = src.as_raw();

    // Pass 1: Horizontal resize (sw x sh -> dw x sh) in parallel across rows.
    let h_taps = build_triangle_taps(sw, dw);
    let mut mid = vec![0u16; dw * sh * 4];
    let h_threads = export_threads(dw * sh, sh);
    let h_pass = |start_row: usize, chunk: &mut [u16]| {
        let dst_stride = dw * 4;
        for (local_row, dst_row) in chunk.chunks_exact_mut(dst_stride).enumerate() {
            let row = start_row + local_row;
            let src_row = &src_raw[row * sw * 4..(row + 1) * sw * 4];
            for (x, tap) in h_taps.iter().enumerate() {
                let mut acc = [0.0f32; 4];
                for (k, &w) in tap.weights.iter().enumerate() {
                    let s_off = (tap.start + k) * 4;
                    acc[0] += f32::from(src_row[s_off]) * w;
                    acc[1] += f32::from(src_row[s_off + 1]) * w;
                    acc[2] += f32::from(src_row[s_off + 2]) * w;
                    acc[3] += f32::from(src_row[s_off + 3]) * w;
                }
                let d_off = x * 4;
                dst_row[d_off] = acc[0].round().clamp(0.0, 65_535.0) as u16;
                dst_row[d_off + 1] = acc[1].round().clamp(0.0, 65_535.0) as u16;
                dst_row[d_off + 2] = acc[2].round().clamp(0.0, 65_535.0) as u16;
                dst_row[d_off + 3] = acc[3].round().clamp(0.0, 65_535.0) as u16;
            }
        }
    };
    if h_threads <= 1 {
        h_pass(0, &mut mid);
    } else {
        let rows_per_chunk = sh.div_ceil(h_threads);
        let chunk_elems = rows_per_chunk * dw * 4;
        std::thread::scope(|scope| {
            for (idx, chunk) in mid.chunks_mut(chunk_elems).enumerate() {
                let start_row = idx * rows_per_chunk;
                scope.spawn(move || h_pass(start_row, chunk));
            }
        });
    }

    // Pass 2: Vertical resize (dw x sh -> dw x dh) in parallel across destination rows.
    let v_taps = build_triangle_taps(sh, dh);
    let mut dst_raw = vec![0u16; dw * dh * 4];
    let v_threads = export_threads(dw * dh, dh);
    let mid_ref = &mid;
    let v_pass = |start_row: usize, chunk: &mut [u16]| {
        let row_stride = dw * 4;
        for (local_row, dst_row) in chunk.chunks_exact_mut(row_stride).enumerate() {
            let tap = &v_taps[start_row + local_row];
            for x in 0..dw {
                let mut acc = [0.0f32; 4];
                for (k, &w) in tap.weights.iter().enumerate() {
                    let s_off = (tap.start + k) * row_stride + x * 4;
                    acc[0] += f32::from(mid_ref[s_off]) * w;
                    acc[1] += f32::from(mid_ref[s_off + 1]) * w;
                    acc[2] += f32::from(mid_ref[s_off + 2]) * w;
                    acc[3] += f32::from(mid_ref[s_off + 3]) * w;
                }
                let d_off = x * 4;
                dst_row[d_off] = acc[0].round().clamp(0.0, 65_535.0) as u16;
                dst_row[d_off + 1] = acc[1].round().clamp(0.0, 65_535.0) as u16;
                dst_row[d_off + 2] = acc[2].round().clamp(0.0, 65_535.0) as u16;
                dst_row[d_off + 3] = acc[3].round().clamp(0.0, 65_535.0) as u16;
            }
        }
    };
    if v_threads <= 1 {
        v_pass(0, &mut dst_raw);
    } else {
        let rows_per_chunk = dh.div_ceil(v_threads);
        let chunk_elems = rows_per_chunk * dw * 4;
        std::thread::scope(|scope| {
            for (idx, chunk) in dst_raw.chunks_mut(chunk_elems).enumerate() {
                let start_row = idx * rows_per_chunk;
                scope.spawn(move || v_pass(start_row, chunk));
            }
        });
    }

    Rgba16Image::from_raw(dst_w, dst_h, dst_raw).expect("resized buffer matches target dimensions")
}

/// Convert a 16-bit RGBA image to 8-bit RGBA across CPU cores using lightweight 4x4 Bayer ordered dithering.
fn dither_rgba16_to_rgba8(img16: &Rgba16Image) -> RgbaImage {
    let (w, h) = img16.dimensions();
    let width = w as usize;
    let height = h as usize;
    let src_raw = img16.as_raw();
    let mut dst_raw = vec![0u8; width * height * 4];
    if width == 0 || height == 0 {
        return RgbaImage::new(w, h);
    }

    let dither_rows = |start_row: usize, chunk: &mut [u8]| {
        let row_stride = width * 4;
        for (local_row, dst_row) in chunk.chunks_exact_mut(row_stride).enumerate() {
            let yi = start_row + local_row;
            let src_row = &src_raw[yi * row_stride..(yi + 1) * row_stride];
            for xi in 0..width {
                let off = xi * 4;
                dst_row[off] = dither_u16_to_u8(src_row[off], xi, yi);
                dst_row[off + 1] = dither_u16_to_u8(src_row[off + 1], xi, yi);
                dst_row[off + 2] = dither_u16_to_u8(src_row[off + 2], xi, yi);
                dst_row[off + 3] = (u32::from(src_row[off + 3]) * 255 / 65_535) as u8;
            }
        }
    };

    let threads = export_threads(width * height, height);
    if threads <= 1 {
        dither_rows(0, &mut dst_raw);
    } else {
        let rows_per_chunk = height.div_ceil(threads);
        let chunk_elems = rows_per_chunk * width * 4;
        std::thread::scope(|scope| {
            for (idx, chunk) in dst_raw.chunks_mut(chunk_elems).enumerate() {
                let start_row = idx * rows_per_chunk;
                scope.spawn(move || dither_rows(start_row, chunk));
            }
        });
    }

    RgbaImage::from_raw(w, h, dst_raw).expect("dithered buffer matches image dimensions")
}

/// Render the full spectrogram view (axes, rulers, palette, labels, border) into a 16-bit-per-channel `Rgba16Image`.
pub fn render_to_image16(params: &RenderParams<'_>) -> Rgba16Image {
    let w = params.width.max(1);
    let h = params.height.max(1);
    let mut img = Rgba16Image::from_pixel(w, h, Rgba([0, 0, 0, u16::MAX]));
    let white = Rgba([u16::MAX, u16::MAX, u16::MAX, u16::MAX]);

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

    let normal_scale = normal_font
        .as_ref()
        .map(|nf| em_to_px_scale(nf, SPEC_FONT_NORMAL))
        .unwrap_or_else(|| PxScale::from(SPEC_FONT_NORMAL));
    let badge_bold_scale = bold_font
        .map(|bf| em_to_px_scale(bf, SPEC_FONT_NORMAL))
        .unwrap_or_else(|| PxScale::from(SPEC_FONT_NORMAL));
    let large_scale = bold_font
        .map(|bf| em_to_px_scale(bf, SPEC_FONT_LARGE))
        .unwrap_or_else(|| PxScale::from(SPEC_FONT_LARGE));
    let small_scale = normal_font
        .as_ref()
        .map(|nf| em_to_px_scale(nf, SPEC_FONT_SMALL))
        .unwrap_or_else(|| PxScale::from(SPEC_FONT_SMALL));

    let (normal_h, large_h, small_h) = match (normal_font.as_ref(), bold_font) {
        (Some(nf), Some(bf)) => (
            measure_text(nf, normal_scale, "dummy").1,
            measure_text(bf, large_scale, "dummy").1,
            measure_text(nf, small_scale, "dummy").1,
        ),
        _ => (
            SPEC_FONT_NORMAL * 1.25,
            SPEC_FONT_LARGE * 1.25,
            SPEC_FONT_SMALL * 1.25,
        ),
    };

    // Spektherum version badge (stacked so longer brand name fits cleanly in RPAD)
    if let (Some(nf), Some(bf)) = (normal_font.as_ref(), bold_font) {
        let bx = (w as i32 - rpad + gap) as f32;
        let by = tpad as f32 - gap as f32 - small_h - normal_h - 2.0;
        draw_text16(&mut img, bf, badge_bold_scale, bx, by, PACKAGE_NAME);
        draw_text16(
            &mut img,
            nf,
            small_scale,
            bx,
            tpad as f32 - gap as f32 - small_h,
            PACKAGE_VERSION,
        );
    }

    if spec_w > 0 && spec_h > 0 {
        // Render and scale spectrogram directly in 16-bit precision from raw dB values:
        // use GPU compute when a hardware GPU is detected, falling back transparently to the
        // multi-core CPU 16-bit pipeline otherwise.
        if params.buffer.width > 0 && params.buffer.height > 0 && params.buffer.has_data {
            let scaled_opt = crate::render::gpu::render_spectrogram_rgba16_gpu(
                &params.buffer.values,
                params.buffer.width as u32,
                params.buffer.height as u32,
                spec_w as u32,
                spec_h as u32,
                params.palette,
                params.lrange,
                params.urange,
            )
            .and_then(|raw| Rgba16Image::from_raw(spec_w as u32, spec_h as u32, raw))
            .or_else(|| {
                Rgba16Image::from_raw(
                    params.buffer.width as u32,
                    params.buffer.height as u32,
                    params
                        .buffer
                        .to_rgba16(params.palette, params.lrange, params.urange),
                )
                .map(|src| resize_rgba16_parallel(&src, spec_w as u32, spec_h as u32))
            });

            if let Some(scaled) = scaled_opt {
                imageops::replace(&mut img, &scaled, lpad as i64, tpad as i64);
            }
        }

        // Title and description
        if let (Some(nf), Some(bf)) = (normal_font.as_ref(), bold_font) {
            if !params.title.is_empty() {
                let trimmed = trim_text(bf, large_scale, params.title, spec_w as f32, false);
                draw_text16(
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
                draw_text16(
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
                    draw_text16(
                        &mut img,
                        nf,
                        small_scale,
                        tx - lw / 2.0,
                        ty + TICK_GAP,
                        &tick.label,
                    );
                    draw_vline16(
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
                    draw_text16(
                        &mut img,
                        nf,
                        small_scale,
                        tx - lw - TICK_GAP,
                        ty - lh / 2.0,
                        &tick.label,
                    );
                    draw_hline16(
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
        draw_hline16(&mut img, lpad, lpad + spec_w - 1, tpad, white);
        draw_hline16(&mut img, lpad, lpad + spec_w - 1, tpad + spec_h - 1, white);
        draw_vline16(&mut img, lpad, tpad, tpad + spec_h - 1, white);
        draw_vline16(&mut img, lpad + spec_w - 1, tpad, tpad + spec_h - 1, white);

        // 16-bit palette bar
        let pal_h = (spec_h + 1).max(1) as u32;
        let pal_rgba16 = build_palette_rgba16(params.palette, ruler_w as u32, pal_h);
        if let Some(pal_img) = Rgba16Image::from_raw(ruler_w as u32, pal_h, pal_rgba16) {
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
                    draw_text16(
                        &mut img,
                        nf,
                        small_scale,
                        rx + TICK_GAP,
                        ty - lh / 2.0,
                        &tick.label,
                    );
                    draw_hline16(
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

/// Render the full spectrogram view into an 8-bit `RgbaImage` (16-bit pipeline dithered down to 8-bit).
pub fn render_to_image(params: &RenderParams<'_>) -> RgbaImage {
    dither_rgba16_to_rgba8(&render_to_image16(params))
}

pub fn save_png(path: &Path, params: &RenderParams<'_>) -> Result<(), String> {
    save_image(path, params, ExportImageFormat::Png)
}

/// Renders and saves the spectrogram image in the requested raster format.
/// PNG is written at full 16-bit-per-channel RGBA; 8-bit formats (JPEG, WebP, BMP)
/// are converted using lightweight 4x4 Bayer ordered dithering.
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

    let img16 = render_to_image16(params);
    let result = match format {
        ExportImageFormat::Png => img16.save_with_format(path, format.to_image_format()),
        ExportImageFormat::Jpeg => {
            // JPEG is 8-bit RGB without alpha; dither down from 16-bit cleanly.
            let rgb = DynamicImage::ImageRgba8(dither_rgba16_to_rgba8(&img16)).to_rgb8();
            rgb.save_with_format(path, format.to_image_format())
        }
        ExportImageFormat::Webp | ExportImageFormat::Bmp => {
            let img8 = dither_rgba16_to_rgba8(&img16);
            img8.save_with_format(path, format.to_image_format())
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

    #[test]
    fn save_png_writes_16bit_rgba_png_with_fine_gradient() {
        let mut buf = SpectrogramBuffer::new(16, 16);
        let mut bands = [0.0f32; 16];
        for (i, slot) in bands.iter_mut().enumerate() {
            *slot = -60.0 + (i as f32) * 0.1;
        }
        for col in 0..16 {
            buf.set_column(col, &bands, Palette::Mono, -120, 0);
        }
        let params = RenderParams {
            width: 320,
            height: 240,
            buffer: &buf,
            palette: Palette::Mono,
            urange: 0,
            lrange: -120,
            duration: 5.0,
            sample_rate: 48_000,
            title: "16bit.flac",
            description: "FLAC, 48000 Hz, 24 bits",
        };

        let out = std::env::temp_dir().join(format!(
            "spektherum_16bit_png_test_{}.png",
            std::process::id()
        ));
        save_png(&out, &params).expect("16-bit PNG export should succeed");

        let decoded = image::open(&out).expect("16-bit PNG should decode cleanly");
        assert_eq!(decoded.color(), image::ColorType::Rgba16);
        let rgba16 = decoded
            .as_rgba16()
            .expect("decoded PNG should be 16-bit RGBA");
        assert_eq!(rgba16.dimensions(), (320, 240));

        // Verify palette bar uses true 16-bit values (not merely 8-bit values scaled by 257)
        let pal_x = 320 - RPAD as u32 + GAP as u32 + 2;
        let has_non_8bit_step = (TPAD as u32..(240 - BPAD as u32))
            .any(|y| !rgba16.get_pixel(pal_x, y)[0].is_multiple_of(257));
        assert!(
            has_non_8bit_step,
            "expected 16-bit PNG palette gradient to contain sub-8-bit values"
        );

        let _ = fs::remove_file(&out);
    }
}
