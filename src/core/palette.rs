use std::f64::consts::PI;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Palette {
    #[default]
    Spectrum,
    Sox,
    Mono,
}

impl Palette {
    pub fn next(self) -> Self {
        match self {
            Palette::Spectrum => Palette::Sox,
            Palette::Sox => Palette::Mono,
            Palette::Mono => Palette::Spectrum,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Palette::Spectrum => Palette::Mono,
            Palette::Sox => Palette::Spectrum,
            Palette::Mono => Palette::Sox,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Palette::Spectrum => "Spectrum",
            Palette::Sox => "SoX",
            Palette::Mono => "Mono",
        }
    }
}

/// Modified version of Dan Bruton's algorithm:
/// http://www.physics.sfasu.edu/astro/color/spectra.html
fn spectrum(level: f64) -> [u8; 4] {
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
    cf *= 255.0;

    let rr = (r * cf + 0.5).clamp(0.0, 255.0) as u8;
    let gg = (g * cf + 0.5).clamp(0.0, 255.0) as u8;
    let bb = (b * cf + 0.5).clamp(0.0, 255.0) as u8;
    [rr, gg, bb, 255]
}

/// The default palette used by SoX and written by Rob Sykes.
fn sox(level: f64) -> [u8; 4] {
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

    let rr = (r * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    let gg = (g * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    let bb = (b * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    [rr, gg, bb, 255]
}

fn mono(level: f64) -> [u8; 4] {
    let v = (level * 255.0 + 0.5).clamp(0.0, 255.0) as u8;
    [v, v, v, 255]
}

/// Map a normalized level in `[0.0, 1.0]` to an RGBA pixel.
pub fn palette_rgba(palette: Palette, level: f64) -> [u8; 4] {
    match palette {
        Palette::Spectrum => spectrum(level),
        Palette::Sox => sox(level),
        Palette::Mono => mono(level),
    }
}

/// Generate a vertical palette gradient RGBA buffer of dimensions `(width, height)`,
/// with high levels at the top (`y = 0`) and low levels at the bottom (`y = height - 1`).
pub fn build_palette_rgba(palette: Palette, width: u32, height: u32) -> Vec<u8> {
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    if height == 0 || width == 0 {
        return pixels;
    }
    for y in 0..height {
        let level = y as f64 / height as f64;
        let rgba = palette_rgba(palette, level);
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
        let all = [Palette::Spectrum, Palette::Sox, Palette::Mono];
        for p in all {
            assert_eq!(p.next().prev(), p);
            assert_eq!(p.prev().next(), p);
            assert!(!p.name().is_empty());
        }
        assert_eq!(Palette::Spectrum.next(), Palette::Sox);
        assert_eq!(Palette::Sox.next(), Palette::Mono);
        assert_eq!(Palette::Mono.next(), Palette::Spectrum);
        assert_eq!(Palette::Spectrum.name(), "Spectrum");
        assert_eq!(Palette::Sox.name(), "SoX");
        assert_eq!(Palette::Mono.name(), "Mono");
    }

    #[test]
    fn palette_rgba_bounds_and_monotonic_mono() {
        let levels = [-0.5, 0.0, 0.1, 0.25, 0.4, 0.5, 0.75, 0.9, 1.0, 1.5];
        for p in [Palette::Spectrum, Palette::Sox, Palette::Mono] {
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
}
