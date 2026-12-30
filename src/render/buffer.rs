use crate::core::palette::{Palette, palette_rgba_dithered, palette_rgba16};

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
            let row = self.height - y - 1;
            let color = palette_rgba_dithered(palette, level, col, row);
            let idx = (row * self.width + col) * 4;
            self.rgba[idx..idx + 4].copy_from_slice(&color);
        }
        self.has_data = true;
    }

    /// Re-render 8-bit dithered RGBA pixels from cached dB values (instant palette / dB range change).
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
                let row = self.height - y - 1;
                let color = if val.is_infinite() && val.is_sign_negative() {
                    [0, 0, 0, 255]
                } else {
                    let clamped = (val as f64).clamp(lr, ur);
                    let level = (clamped - lr) / range;
                    palette_rgba_dithered(palette, level, col, row)
                };
                let idx = (row * self.width + col) * 4;
                self.rgba[idx..idx + 4].copy_from_slice(&color);
            }
        }
    }

    /// Render the cached dB spectrogram directly into a 16-bit-per-channel RGBA buffer
    /// (`width * height * 4`, row-major top-down) for high-precision PNG export.
    pub fn to_rgba16(&self, palette: Palette, lrange: i32, urange: i32) -> Vec<u16> {
        let len = self.width * self.height;
        let mut rgba = vec![0u16; len * 4];
        if len == 0 {
            return rgba;
        }

        let range = (urange - lrange).max(1) as f64;
        let ur = urange as f64;
        let lr = lrange as f64;

        for col in 0..self.width {
            let col_offset = col * self.height;
            for y in 0..self.height {
                let val = self.values[col_offset + y];
                let color = if val.is_infinite() && val.is_sign_negative() {
                    [0, 0, 0, u16::MAX]
                } else {
                    let clamped = (val as f64).clamp(lr, ur);
                    let level = (clamped - lr) / range;
                    palette_rgba16(palette, level)
                };
                let row = self.height - y - 1;
                let idx = (row * self.width + col) * 4;
                rgba[idx..idx + 4].copy_from_slice(&color);
            }
        }
        rgba
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_and_new_buffer_initialization() {
        let empty = SpectrogramBuffer::empty();
        assert_eq!(empty.width, 0);
        assert_eq!(empty.height, 0);
        assert!(!empty.has_data);
        assert!(empty.values.is_empty());
        assert!(empty.rgba.is_empty());

        let buf = SpectrogramBuffer::new(4, 3);
        assert_eq!(buf.width, 4);
        assert_eq!(buf.height, 3);
        assert!(!buf.has_data);
        assert_eq!(buf.values.len(), 12);
        assert!(
            buf.values
                .iter()
                .all(|v| v.is_infinite() && v.is_sign_negative())
        );
        assert_eq!(buf.rgba.len(), 48);
        assert!(
            buf.rgba
                .as_chunks::<4>()
                .0
                .iter()
                .all(|&px| px == [0, 0, 0, 255])
        );
    }

    #[test]
    fn set_column_maps_frequency_bottom_to_top_and_ignores_invalid() {
        let mut buf = SpectrogramBuffer::new(2, 3);

        // Out-of-bounds column and wrong band length are safe no-ops
        buf.set_column(2, &[0.0, 0.0, 0.0], Palette::Mono, -120, 0);
        buf.set_column(0, &[0.0, 0.0], Palette::Mono, -120, 0);
        assert!(!buf.has_data);

        // band 0 (DC) = -120 dB (black -> bottom row=2),
        // band 1 = -60 dB (mid gray -> middle row=1),
        // band 2 (Nyquist) = 0 dB (white -> top row=0)
        buf.set_column(1, &[-120.0, -60.0, 0.0], Palette::Mono, -120, 0);
        assert!(buf.has_data);

        let px = |row: usize, col: usize| -> [u8; 4] {
            let idx = (row * buf.width + col) * 4;
            buf.rgba[idx..idx + 4].try_into().unwrap()
        };

        assert_eq!(px(0, 1), [255, 255, 255, 255]);
        assert_eq!(px(1, 1), [128, 128, 128, 255]);
        assert_eq!(px(2, 1), [0, 0, 0, 255]);
        // Unpopulated column 0 stays black
        assert_eq!(px(0, 0), [0, 0, 0, 255]);
    }

    #[test]
    fn recolor_updates_pixels_from_cached_values_and_preserves_unpopulated() {
        let mut buf = SpectrogramBuffer::new(2, 2);
        buf.set_column(0, &[-60.0, -30.0], Palette::Spectrum, -120, 0);

        // Recolor with Mono and tighter dB range [-60, -30] -> band 0 = 0.0 (black), band 1 = 1.0 (white)
        buf.recolor(Palette::Mono, -60, -30);

        let top_col0 = &buf.rgba[0..4];
        let bot_col0 = &buf.rgba[(buf.width * 4)..(buf.width * 4 + 4)];
        let top_col1 = &buf.rgba[4..8];

        assert_eq!(top_col0, &[255, 255, 255, 255]);
        assert_eq!(bot_col0, &[0, 0, 0, 255]);
        // Unpopulated -inf column stays black
        assert_eq!(top_col1, &[0, 0, 0, 255]);
    }

    #[test]
    fn to_rgba16_preserves_high_bit_depth_and_unpopulated_pixels() {
        let mut buf = SpectrogramBuffer::new(2, 2);
        // Two closely spaced dB levels that would quantize to the same 8-bit value
        buf.set_column(0, &[-60.0, -59.9], Palette::Mono, -120, 0);

        let rgba16 = buf.to_rgba16(Palette::Mono, -120, 0);
        assert_eq!(rgba16.len(), 2 * 2 * 4);

        let px = |row: usize, col: usize| -> [u16; 4] {
            let idx = (row * buf.width + col) * 4;
            rgba16[idx..idx + 4].try_into().unwrap()
        };

        // Top row (band 1 = -59.9 dB) is strictly brighter than bottom row (band 0 = -60.0 dB) in 16-bit
        assert!(px(0, 0)[0] > px(1, 0)[0]);
        assert_eq!(px(0, 0)[3], u16::MAX);
        // Unpopulated column 1 stays opaque 16-bit black
        assert_eq!(px(0, 1), [0, 0, 0, u16::MAX]);
        assert_eq!(px(1, 1), [0, 0, 0, u16::MAX]);
    }
}
