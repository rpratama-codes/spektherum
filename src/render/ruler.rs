/// Layout constants matching Spektherum's spectrogram geometry.
pub const LPAD: f32 = 74.0;
pub const TPAD: f32 = 76.0;
pub const RPAD: f32 = 116.0;
pub const BPAD: f32 = 48.0;
pub const GAP: f32 = 10.0;
pub const RULER: f32 = 10.0;
pub const TICK_GAP: f32 = 10.0;
pub const TICK_LEN: f32 = 4.0;

/// Shared spectrogram typography sizes (in logical/em pixels) used by both
/// the realtime Iced canvas and the offscreen image exporter.
pub const SPEC_FONT_LARGE: f32 = 18.0;
pub const SPEC_FONT_NORMAL: f32 = 14.0;
pub const SPEC_FONT_SMALL: f32 = 13.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RulerPosition {
    Right,
    Bottom,
    Left,
}

#[derive(Debug, Clone)]
pub struct RulerTick {
    pub label: String,
    /// Coordinate along the ruler axis relative to ruler origin (`x` or `y`).
    pub pos: f32,
}

pub struct RulerSpec<'a> {
    pub pos: RulerPosition,
    pub factors: &'a [i32],
    pub min_units: i32,
    pub max_units: i32,
    pub spacing: f64,
    pub scale: f64,
    pub offset: f64,
    pub formatter: fn(i32) -> String,
}

impl<'a> RulerSpec<'a> {
    /// Compute all ticks to draw given the measured extent (`width` for Bottom,
    /// `height` for Left/Right) of the sample label.
    pub fn ticks(&self, sample_label_extent: f64) -> Vec<RulerTick> {
        let mut factor = 0;
        for &f in self.factors {
            if (self.scale * f as f64).abs() >= self.spacing * sample_label_extent {
                factor = f;
                break;
            }
        }

        let mut out = Vec::new();
        out.push(self.make_tick(self.min_units));
        if self.max_units != self.min_units {
            out.push(self.make_tick(self.max_units));
        }

        if factor > 0 {
            let mut tick = self.min_units + factor;
            while tick < self.max_units {
                if (self.scale * (self.max_units - tick) as f64).abs() < sample_label_extent * 1.2 {
                    break;
                }
                out.push(self.make_tick(tick));
                tick += factor;
            }
        }

        out
    }

    fn make_tick(&self, tick: i32) -> RulerTick {
        let label = (self.formatter)(tick);
        let value = match self.pos {
            RulerPosition::Bottom => tick,
            RulerPosition::Left | RulerPosition::Right => self.max_units + self.min_units - tick,
        };
        let pos = (self.offset + self.scale * (value - self.min_units) as f64) as f32;
        RulerTick { label, pos }
    }
}

pub const TIME_FACTORS: &[i32] = &[
    1,
    2,
    5,
    10,
    20,
    30,
    60,
    2 * 60,
    5 * 60,
    10 * 60,
    20 * 60,
    30 * 60,
];

pub const FREQ_FACTORS: &[i32] = &[1000, 2000, 5000, 10000, 20000];
pub const DENSITY_FACTORS: &[i32] = &[1, 2, 5, 10, 20, 50];

pub fn format_time(unit: i32) -> String {
    format!("{}:{:02}", unit / 60, unit % 60)
}

pub fn format_freq(unit: i32) -> String {
    format!("{} kHz", unit / 1000)
}

pub fn format_density(unit: i32) -> String {
    format!("{} dB", -unit)
}

pub fn time_ruler_spec(spec_width: f64, duration: f64) -> RulerSpec<'static> {
    RulerSpec {
        pos: RulerPosition::Bottom,
        factors: TIME_FACTORS,
        min_units: 0,
        max_units: duration as i32,
        spacing: 1.5,
        scale: if duration > 0.0 {
            spec_width / duration
        } else {
            0.0
        },
        offset: 0.0,
        formatter: format_time,
    }
}

pub fn freq_ruler_spec(spec_height: f64, sample_rate: u32) -> RulerSpec<'static> {
    let freq = (sample_rate / 2) as i32;
    RulerSpec {
        pos: RulerPosition::Left,
        factors: FREQ_FACTORS,
        min_units: 0,
        max_units: freq,
        spacing: 3.0,
        scale: if freq > 0 {
            spec_height / freq as f64
        } else {
            0.0
        },
        offset: 0.0,
        formatter: format_freq,
    }
}

pub fn density_ruler_spec(spec_height: f64, urange: i32, lrange: i32) -> RulerSpec<'static> {
    RulerSpec {
        pos: RulerPosition::Right,
        factors: DENSITY_FACTORS,
        min_units: -urange,
        max_units: -lrange,
        spacing: 3.0,
        scale: spec_height / (lrange - urange) as f64,
        offset: spec_height,
        formatter: format_density,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formatters_match_expected_labels() {
        assert_eq!(format_time(0), "0:00");
        assert_eq!(format_time(125), "2:05");
        assert_eq!(format_freq(24_000), "24 kHz");
        assert_eq!(format_density(120), "-120 dB");
    }

    #[test]
    fn ruler_generates_endpoints_and_intermediate_ticks() {
        let spec = freq_ruler_spec(400.0, 48_000);
        let ticks = spec.ticks(12.0);
        let zero = ticks.iter().find(|t| t.label == "0 kHz").unwrap();
        let nyq = ticks.iter().find(|t| t.label == "24 kHz").unwrap();
        assert!((zero.pos - 400.0).abs() < 1e-3);
        assert!((nyq.pos - 0.0).abs() < 1e-3);
        assert!(ticks.len() > 2);
    }

    #[test]
    fn time_and_density_ruler_tick_positions() {
        // Zero duration produces only the 0:00 origin tick
        let zero_time = time_ruler_spec(500.0, 0.0);
        let zt_ticks = zero_time.ticks(34.0);
        assert_eq!(zt_ticks.len(), 1);
        assert_eq!(zt_ticks[0].label, "0:00");
        assert_eq!(zt_ticks[0].pos, 0.0);

        // Positive duration spans 0.0 .. spec_width
        let time = time_ruler_spec(600.0, 120.0);
        let t_ticks = time.ticks(34.0);
        assert!(t_ticks.iter().any(|t| t.label == "0:00" && t.pos == 0.0));
        assert!(
            t_ticks
                .iter()
                .any(|t| t.label == "2:00" && (t.pos - 600.0).abs() < 1e-3)
        );
        assert!(t_ticks.len() > 2);

        // Density ruler spans 0 dB (top = 0.0) to -120 dB (bottom = spec_height)
        let density = density_ruler_spec(300.0, 0, -120);
        let d_ticks = density.ticks(12.0);
        let top = d_ticks.iter().find(|t| t.label == "0 dB").unwrap();
        let bot = d_ticks.iter().find(|t| t.label == "-120 dB").unwrap();
        assert!((top.pos - 0.0).abs() < 1e-3);
        assert!((bot.pos - 300.0).abs() < 1e-3);
        assert!(d_ticks.iter().all(|t| (0.0..=300.0).contains(&t.pos)));
    }
}
