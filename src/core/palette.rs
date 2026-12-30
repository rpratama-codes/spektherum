use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Palette {
    #[default]
    Spektherum,
    Spectrum,
    Sox,
    Mono,
}

impl Palette {
    pub fn next(self) -> Self {
        match self {
            Palette::Spektherum => Palette::Spectrum,
            Palette::Spectrum => Palette::Sox,
            Palette::Sox => Palette::Mono,
            Palette::Mono => Palette::Spektherum,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Palette::Spektherum => Palette::Mono,
            Palette::Spectrum => Palette::Spektherum,
            Palette::Sox => Palette::Spectrum,
            Palette::Mono => Palette::Sox,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Palette::Spektherum => "Spektherum",
            Palette::Spectrum => "Spectrum",
            Palette::Sox => "SoX",
            Palette::Mono => "Mono",
        }
    }
}

/// 4x4 ordered Bayer matrix (complement form) providing zero-bias dispersed-dot
/// thresholds in `(0, 1)` while preserving exact `0.0 -> 0`, `1.0 -> 255`, and
/// exact 8-bit integer levels without adding speckle noise.
const BAYER_4X4: [[u8; 4]; 4] = [[15, 7, 13, 5], [3, 11, 1, 9], [12, 4, 14, 6], [0, 8, 2, 10]];

#[inline]
fn bayer_threshold(x: usize, y: usize) -> f64 {
    (f64::from(BAYER_4X4[y & 3][x & 3]) + 0.5) / 16.0
}

#[inline]
fn quantize_u8(v: f64) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

#[inline]
fn quantize_u8_dithered(v: f64, x: usize, y: usize) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + bayer_threshold(x, y))
        .floor()
        .clamp(0.0, 255.0) as u8
}

#[inline]
fn quantize_u16(v: f64) -> u16 {
    (v.clamp(0.0, 1.0) * 65_535.0 + 0.5).clamp(0.0, 65_535.0) as u16
}

/// Convert a 16-bit channel value to 8-bit using lightweight 4x4 Bayer ordered dithering.
#[inline]
pub fn dither_u16_to_u8(value: u16, x: usize, y: usize) -> u8 {
    quantize_u8_dithered(f64::from(value) / 65_535.0, x, y)
}

/// Spektherum signature palette derived from the application icon:
/// pure black floor -> midnight indigo -> electric violet -> azure blue ->
/// luminous cyan -> mint green -> chartreuse -> golden yellow -> amber orange ->
/// coral red -> hot magenta-pink peak.
const SPEKTHERUM_STOPS: &[(f64, [f64; 3])] = &[
    (0.00, [0.0, 0.0, 0.0]),                               // #000000
    (0.07, [10.0 / 255.0, 14.0 / 255.0, 38.0 / 255.0]),    // #0a0e26
    (0.18, [69.0 / 255.0, 61.0 / 255.0, 179.0 / 255.0]),   // #453db3
    (0.28, [104.0 / 255.0, 82.0 / 255.0, 242.0 / 255.0]),  // #6852f2
    (0.39, [76.0 / 255.0, 168.0 / 255.0, 253.0 / 255.0]),  // #4ca8fd
    (0.50, [66.0 / 255.0, 234.0 / 255.0, 1.0]),            // #42eaff
    (0.61, [104.0 / 255.0, 243.0 / 255.0, 167.0 / 255.0]), // #68f3a7
    (0.71, [231.0 / 255.0, 248.0 / 255.0, 117.0 / 255.0]), // #e7f875
    (0.80, [1.0, 206.0 / 255.0, 59.0 / 255.0]),            // #ffce3b
    (0.88, [1.0, 150.0 / 255.0, 56.0 / 255.0]),            // #ff9638
    (0.94, [254.0 / 255.0, 88.0 / 255.0, 81.0 / 255.0]),   // #fe5851
    (1.00, [243.0 / 255.0, 64.0 / 255.0, 137.0 / 255.0]),  // #f34089
];

fn spektherum_rgb(level: f64) -> [f64; 3] {
    let t = level.clamp(0.0, 1.0);
    for window in SPEKTHERUM_STOPS.windows(2) {
        let (t0, c0) = window[0];
        let (t1, c1) = window[1];
        if t <= t1 {
            let u = if t1 > t0 { (t - t0) / (t1 - t0) } else { 0.0 };
            return [
                c0[0] + (c1[0] - c0[0]) * u,
                c0[1] + (c1[1] - c0[1]) * u,
                c0[2] + (c1[2] - c0[2]) * u,
            ];
        }
    }
    SPEKTHERUM_STOPS[SPEKTHERUM_STOPS.len() - 1].1
}

/// Modified version of Dan Bruton's algorithm:
/// http://www.physics.sfasu.edu/astro/color/spectra.html
fn spectrum_rgb(level: f64) -> [f64; 3] {
    let level = level * 0.6625;
    let (r, g, b) = if (0.0..0.15).contains(&level) {
        ((0.15 - level) / (0.15 + 0.075), 0.0, 1.0)
    } else if (0.15..0.275).contains(&level) {
        (0.0, (level - 0.15) / (0.275 - 0.15), 1.0)
    } else if (0.275..0.325).contains(&level) {
        (0.0, 1.0, (0.325 - level) / (0.325 - 0.275))
    } else if (0.325..0.5).contains(&level) {
        ((level - 0.325) / (0.5 - 0.325), 1.0, 0.0)
    } else if (0.5..0.6625).contains(&level) {
        (1.0, (0.6625 - level) / (0.6625 - 0.5_f32 as f64), 0.0)
    } else {
        (0.0, 0.0, 0.0)
    };

    // Intensity correction.
    let mut cf = 1.0;
    if (0.0..0.1).contains(&level) {
        cf = level / 0.1;
    }

    [r * cf, g * cf, b * cf]
}

/// The default palette used by SoX and written by Rob Sykes.
fn sox_rgb(level: f64) -> [f64; 3] {
    let r = if (0.13..0.73).contains(&level) {
        ((level - 0.13) / 0.60 * PI / 2.0).sin()
    } else if level >= 0.73 {
        1.0
    } else {
        0.0
    };

    let g = if (0.6..0.91).contains(&level) {
        ((level - 0.6) / 0.31 * PI / 2.0).sin()
    } else if level >= 0.91 {
        1.0
    } else {
        0.0
    };

    let b = if level < 0.60 {
        0.5 * (level / 0.6 * PI).sin()
    } else if level >= 0.78 {
        (level - 0.78) / 0.22
    } else {
        0.0
    };

    [r, g, b]
}

fn mono_rgb(level: f64) -> [f64; 3] {
    let v = level.clamp(0.0, 1.0);
    [v, v, v]
}

/// Map a normalized level in `[0.0, 1.0]` to continuous RGB channels in `[0.0, 1.0]`.
fn palette_rgb(palette: Palette, level: f64) -> [f64; 3] {
    match palette {
        Palette::Spektherum => spektherum_rgb(level),
        Palette::Spectrum => spectrum_rgb(level),
        Palette::Sox => sox_rgb(level),
        Palette::Mono => mono_rgb(level),
    }
}

/// Map a normalized level in `[0.0, 1.0]` to an 8-bit RGBA pixel.
pub fn palette_rgba(palette: Palette, level: f64) -> [u8; 4] {
    let [r, g, b] = palette_rgb(palette, level);
    [quantize_u8(r), quantize_u8(g), quantize_u8(b), 255]
}

/// Map a normalized level in `[0.0, 1.0]` to an 8-bit RGBA pixel with lightweight
/// 4x4 Bayer ordered dithering at pixel coordinates `(x, y)`.
pub fn palette_rgba_dithered(palette: Palette, level: f64, x: usize, y: usize) -> [u8; 4] {
    let [r, g, b] = palette_rgb(palette, level);
    [
        quantize_u8_dithered(r, x, y),
        quantize_u8_dithered(g, x, y),
        quantize_u8_dithered(b, x, y),
        255,
    ]
}

/// Map a normalized level in `[0.0, 1.0]` to a 16-bit-per-channel RGBA pixel.
pub fn palette_rgba16(palette: Palette, level: f64) -> [u16; 4] {
    let [r, g, b] = palette_rgb(palette, level);
    [quantize_u16(r), quantize_u16(g), quantize_u16(b), u16::MAX]
}

/// Generate a vertical 8-bit palette gradient RGBA buffer of dimensions `(width, height)`,
/// with high levels at the top (`y = 0`) and low levels at the bottom (`y = height - 1`).
/// Uses vertical ordered dithering so gradients stay smooth while rows remain uniform.
pub fn build_palette_rgba(palette: Palette, width: u32, height: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    if height == 0 || width == 0 {
        return pixels;
    }
    for y in 0..height {
        let level = y as f64 / height as f64;
        let row = (height - y - 1) as usize;
        let rgba = palette_rgba_dithered(palette, level, 0, row);
        for x in 0..width as usize {
            let idx = (row * width as usize + x) * 4;
            pixels[idx..idx + 4].copy_from_slice(&rgba);
        }
    }
    pixels
}

/// Generate a vertical 16-bit-per-channel palette gradient RGBA buffer of dimensions
/// `(width, height)`, with high levels at the top (`y = 0`) and low levels at the bottom.
pub fn build_palette_rgba16(palette: Palette, width: u32, height: u32) -> Vec<u16> {
    let mut pixels = vec![0u16; (width * height * 4) as usize];
    if height == 0 || width == 0 {
        return pixels;
    }
    for y in 0..height {
        let level = y as f64 / height as f64;
        let rgba = palette_rgba16(palette, level);
        let row = (height - y - 1) as usize;
        for x in 0..width as usize {
            let idx = (row * width as usize + x) * 4;
            pixels[idx..idx + 4].copy_from_slice(&rgba);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_cycling_and_names() {
        assert_eq!(Palette::default(), Palette::Spektherum);

        let all = [
            Palette::Spektherum,
            Palette::Spectrum,
            Palette::Sox,
            Palette::Mono,
        ];
        for p in all {
            assert_eq!(p.next().prev(), p);
            assert_eq!(p.prev().next(), p);
            assert!(!p.name().is_empty());
        }
        assert_eq!(Palette::Spektherum.next(), Palette::Spectrum);
        assert_eq!(Palette::Spectrum.next(), Palette::Sox);
        assert_eq!(Palette::Sox.next(), Palette::Mono);
        assert_eq!(Palette::Mono.next(), Palette::Spektherum);
        assert_eq!(Palette::Spektherum.name(), "Spektherum");
        assert_eq!(Palette::Spectrum.name(), "Spectrum");
        assert_eq!(Palette::Sox.name(), "SoX");
        assert_eq!(Palette::Mono.name(), "Mono");
    }

    #[test]
    fn palette_rgba_bounds_and_monotonic_mono() {
        let levels = [-0.5, 0.0, 0.1, 0.25, 0.4, 0.5, 0.75, 0.9, 1.0, 1.5];
        for p in [
            Palette::Spektherum,
            Palette::Spectrum,
            Palette::Sox,
            Palette::Mono,
        ] {
            for &lvl in &levels {
                let px = palette_rgba(p, lvl);
                assert_eq!(px[3], 255, "alpha must be opaque for {p:?} at {lvl}");
            }
        }

        // Mono palette endpoints and monotonicity
        assert_eq!(palette_rgba(Palette::Mono, 0.0), [0, 0, 0, 255]);
        assert_eq!(palette_rgba(Palette::Mono, 0.5), [128, 128, 128, 255]);
        assert_eq!(palette_rgba(Palette::Mono, 1.0), [255, 255, 255, 255]);
        let mut prev = 0u8;
        for i in 0..=100 {
            let px = palette_rgba(Palette::Mono, i as f64 / 100.0);
            assert_eq!(px[0], px[1]);
            assert_eq!(px[1], px[2]);
            assert!(px[0] >= prev);
            prev = px[0];
        }

        // Spektherum icon palette endpoints and signature stops
        assert_eq!(palette_rgba(Palette::Spektherum, 0.0), [0, 0, 0, 255]);
        assert_eq!(palette_rgba(Palette::Spektherum, 0.50), [66, 234, 255, 255]);
        assert_eq!(palette_rgba(Palette::Spektherum, 0.80), [255, 206, 59, 255]);
        assert_eq!(palette_rgba(Palette::Spektherum, 1.0), [243, 64, 137, 255]);

        // Spectrum and SoX endpoints
        assert_eq!(palette_rgba(Palette::Spectrum, 0.0), [0, 0, 0, 255]);
        assert_eq!(palette_rgba(Palette::Sox, 0.0), [0, 0, 0, 255]);
        assert_eq!(palette_rgba(Palette::Sox, 1.0), [255, 255, 255, 255]);
    }

    #[test]
    fn build_palette_rgba_layout_and_edge_cases() {
        assert!(build_palette_rgba(Palette::Spectrum, 0, 10).is_empty());
        assert!(build_palette_rgba(Palette::Spectrum, 10, 0).is_empty());

        let w = 4u32;
        let h = 16u32;
        let buf = build_palette_rgba(Palette::Mono, w, h);
        assert_eq!(buf.len(), (w * h * 4) as usize);

        // Bottom row (row = h - 1) is level 0.0 -> black
        let bottom_row = ((h - 1) * w * 4) as usize;
        assert_eq!(&buf[bottom_row..bottom_row + 4], &[0, 0, 0, 255]);

        // Top row (row = 0) is highest level -> brighter than bottom row
        assert!(buf[0] > buf[bottom_row]);

        // All columns within a row are identical
        for x in 1..w as usize {
            assert_eq!(&buf[x * 4..x * 4 + 4], &buf[0..4]);
        }
    }

    #[test]
    fn palette_rgba16_preserves_high_bit_depth_and_endpoints() {
        assert_eq!(palette_rgba16(Palette::Mono, 0.0), [0, 0, 0, u16::MAX]);
        assert_eq!(
            palette_rgba16(Palette::Mono, 1.0),
            [u16::MAX, u16::MAX, u16::MAX, u16::MAX]
        );
        assert_eq!(palette_rgba16(Palette::Sox, 0.0), [0, 0, 0, u16::MAX]);
        assert_eq!(
            palette_rgba16(Palette::Sox, 1.0),
            [u16::MAX, u16::MAX, u16::MAX, u16::MAX]
        );

        // Two levels within a single 8-bit step (1/255) remain distinct in 16-bit
        let a = palette_rgba16(Palette::Mono, 0.5)[0];
        let b = palette_rgba16(Palette::Mono, 0.5 + 0.001)[0];
        assert!(b > a, "expected 16-bit palette to resolve sub-8-bit step");
        assert_ne!(a % 257, 0, "16-bit output should not be 8-bit replicated");

        let buf16 = build_palette_rgba16(Palette::Sox, 4, 32);
        assert_eq!(buf16.len(), 4 * 32 * 4);
        assert_eq!(buf16[3], u16::MAX);
        let bottom_row = 31 * 4 * 4;
        assert_eq!(&buf16[bottom_row..bottom_row + 4], &[0, 0, 0, u16::MAX]);
    }

    #[test]
    fn ordered_dithering_preserves_exact_levels_and_averages_fractional_tones() {
        // Pure black and pure white must never pick up dither speckle
        for y in 0..4 {
            for x in 0..4 {
                assert_eq!(
                    palette_rgba_dithered(Palette::Mono, 0.0, x, y),
                    [0, 0, 0, 255]
                );
                assert_eq!(
                    palette_rgba_dithered(Palette::Mono, 1.0, x, y),
                    [255, 255, 255, 255]
                );
                assert_eq!(dither_u16_to_u8(0, x, y), 0);
                assert_eq!(dither_u16_to_u8(u16::MAX, x, y), 255);
            }
        }

        // Halfway level (0.5 -> 127.5) averages cleanly across a 4x4 Bayer tile
        let mut sum = 0u32;
        for y in 0..4 {
            for x in 0..4 {
                let v = palette_rgba_dithered(Palette::Mono, 0.5, x, y)[0];
                assert!(v == 127 || v == 128);
                sum += u32::from(v);
            }
        }
        assert_eq!(sum, 8 * 127 + 8 * 128);
    }
}
