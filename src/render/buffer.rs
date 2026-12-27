use crate::core::palette::{Palette, palette_rgba};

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
        for px in rgba.as_chunks_mut::<4>().0 {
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
