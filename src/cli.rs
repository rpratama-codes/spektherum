use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use clap::Parser;

use crate::config::Preferences;
use crate::core::fft::bits_to_bands;
use crate::core::palette::Palette;
use crate::core::pipeline::{
    DEFAULT_FFT_BITS, DEFAULT_LRANGE, DEFAULT_URANGE, PipelineConfig, PipelineEvent,
    WindowFunction, run_pipeline,
};
use crate::render::ruler::{LPAD, RPAD};
use crate::render::{RenderParams, SpectrogramBuffer, save_png};

/// Spektherum - Acoustic Spectrum Analyser
#[derive(Parser, Debug)]
#[command(
    name = "spektherum",
    disable_version_flag = true,
    about = "Spektherum generates a spectrogram for the input audio file."
)]
pub struct Cli {
    /// Display the version and exit
    #[arg(short = 'V', long = "version")]
    pub version: bool,

    /// Audio file to be analyzed
    pub file: Option<PathBuf>,

    /// Write spectrogram to this PNG file then exit
    pub png: Option<PathBuf>,

    /// Initial width of the spectrum in pixels
    pub width: Option<u32>,

    /// Initial height of the spectrum in pixels
    pub height: Option<u32>,
}

impl Cli {
    /// Resolve the requested dimensions, falling back to saved user preferences.
    pub fn dimensions(&self, prefs: &Preferences) -> (u32, u32) {
        match (self.width, self.height) {
            (Some(w), Some(h)) if w > 0 && h > 0 => (w, h),
            _ => (prefs.window_width, prefs.window_height),
        }
    }
}

fn is_png_writable(png_path: &Path) -> bool {
    if png_path.exists() {
        OpenOptions::new().write(true).open(png_path).is_ok()
    } else if let Some(parent) = png_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let probe = parent.join(format!(".spektherum_write_probe_{}", std::process::id()));
        if OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&probe)
            .is_ok()
        {
            let _ = std::fs::remove_file(&probe);
            true
        } else {
            false
        }
    } else {
        true
    }
}

fn paths_same(a: &Path, b: &Path) -> bool {
    if let (Ok(ca), Ok(cb)) = (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        ca == cb
    } else {
        a == b
    }
}

/// Analyze `file` headlessly and write the rendered spectrogram to `png`.
pub fn run_headless_png(
    file: &Path,
    png: &Path,
    width: u32,
    height: u32,
    prefs: &Preferences,
) -> Result<(), String> {
    if paths_same(png, file) {
        return Err(format!(
            "PNG \"{}\" is same as FILE \"{}\"",
            png.display(),
            file.display()
        ));
    }
    if !is_png_writable(png) {
        return Err(format!("PNG \"{}\" is not writable", png.display()));
    }

    let samples = (width as i32 - LPAD as i32 - RPAD as i32).max(1) as usize;
    let fft_bits = DEFAULT_FFT_BITS;
    let bands = bits_to_bands(fft_bits);
    let palette = Palette::default();
    let urange = DEFAULT_URANGE;
    let lrange = DEFAULT_LRANGE;

    let mut buffer = SpectrogramBuffer::new(samples, bands);
    let mut meta = None;

    let config = PipelineConfig {
        path: file.to_path_buf(),
        stream: 0,
        channel: 0,
        window_function: WindowFunction::default(),
        fft_bits,
        samples,
    };

    let cancel = Arc::new(AtomicBool::new(false));
    run_pipeline(&config, &cancel, |ev| match ev {
        PipelineEvent::Metadata(m) => meta = Some(*m),
        PipelineEvent::Columns(cols) => {
            for (col, vals) in cols {
                buffer.set_column(col, &vals, palette, lrange, urange);
            }
        }
        PipelineEvent::Finished => {}
    });

    let title = if prefs.hide_full_path {
        file.file_name()
            .and_then(|n| n.to_str())
            .map(ToString::to_string)
            .unwrap_or_else(|| file.display().to_string())
    } else {
        file.display().to_string()
    };

    let (description, duration, sample_rate) = match &meta {
        Some(m) => (
            m.description(prefs.show_detailed_description),
            m.info.duration,
            m.info.sample_rate,
        ),
        None => (String::new(), 0.0, 0),
    };

    let params = RenderParams {
        width,
        height,
        buffer: &buffer,
        palette,
        urange,
        lrange,
        duration,
        sample_rate,
        title: &title,
        description: &description,
    };

    save_png(png, &params)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_parses_flags_and_positional_args() {
        let v = Cli::try_parse_from(["spektherum", "--version"]).expect("parse --version");
        assert!(v.version);
        assert!(v.file.is_none());

        let short_v = Cli::try_parse_from(["spektherum", "-V"]).expect("parse -V");
        assert!(short_v.version);

        let full = Cli::try_parse_from(["spektherum", "song.flac", "out.png", "1024", "768"])
            .expect("parse full args");
        assert!(!full.version);
        assert_eq!(full.file, Some(PathBuf::from("song.flac")));
        assert_eq!(full.png, Some(PathBuf::from("out.png")));
        assert_eq!(full.width, Some(1024));
        assert_eq!(full.height, Some(768));
    }

    #[test]
    fn cli_dimensions_fallback_to_preferences() {
        let mut prefs = Preferences::default();
        prefs.window_width = 900;
        prefs.window_height = 600;

        let explicit = Cli::try_parse_from(["spektherum", "a.wav", "b.png", "800", "500"]).unwrap();
        assert_eq!(explicit.dimensions(&prefs), (800, 500));

        let omitted = Cli::try_parse_from(["spektherum", "a.wav"]).unwrap();
        assert_eq!(omitted.dimensions(&prefs), (900, 600));

        let zero_dim = Cli::try_parse_from(["spektherum", "a.wav", "b.png", "0", "500"]).unwrap();
        assert_eq!(zero_dim.dimensions(&prefs), (900, 600));
    }

    #[test]
    fn paths_same_and_png_writability_checks() {
        let manifest = Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml");
        let dotted = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join(".")
            .join("Cargo.toml");
        assert!(paths_same(&manifest, &dotted));
        assert!(!paths_same(
            Path::new("/tmp/a.png"),
            Path::new("/tmp/b.png")
        ));

        let writable =
            std::env::temp_dir().join(format!("spektherum_writable_{}.png", std::process::id()));
        assert!(is_png_writable(&writable));

        let unwritable = Path::new("/nonexistent_dir_spektherum_test/out.png");
        assert!(!is_png_writable(unwritable));
    }
}
