mod app;
mod audio;
mod fft;
mod palette;
mod pipeline;
mod preferences;
mod render;
mod ruler;
mod spectrogram_widget;
mod utils;

use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use clap::Parser;
use iced::{Size, window};

use crate::app::{LaunchConfig, SpekApp};
use crate::fft::bits_to_bands;
use crate::palette::Palette;
use crate::pipeline::{
    DEFAULT_FFT_BITS, DEFAULT_LRANGE, DEFAULT_URANGE, PipelineConfig, PipelineEvent,
    WindowFunction, run_pipeline,
};
use crate::preferences::Preferences;
use crate::render::{PACKAGE_VERSION, RenderParams, SpectrogramBuffer, save_png};
use crate::ruler::{LPAD, RPAD};

const ICON_PNG: &[u8] = include_bytes!("../data/icons/48x48/spek.png");

/// Spek-X - Acoustic Spectrum Analyser
#[derive(Parser, Debug)]
#[command(
    name = "spek",
    disable_version_flag = true,
    about = "Spek-X generates a spectrogram for the input audio file."
)]
struct Cli {
    /// Display the version and exit
    #[arg(short = 'V', long = "version")]
    version: bool,

    /// Audio file to be analyzed
    file: Option<PathBuf>,

    /// Write spectrogram to this PNG file then exit
    png: Option<PathBuf>,

    /// Initial width of the spectrum in pixels
    width: Option<u32>,

    /// Initial height of the spectrum in pixels
    height: Option<u32>,
}

fn is_png_writable(png_path: &Path) -> bool {
    if png_path.exists() {
        OpenOptions::new().write(true).open(png_path).is_ok()
    } else if let Some(parent) = png_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        let probe = parent.join(format!(".spek_write_probe_{}", std::process::id()));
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

fn run_headless_png(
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
        PipelineEvent::Metadata(m) => meta = Some(m),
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

fn main() -> ExitCode {
    let cli = Cli::parse();

    if cli.version {
        println!("Spek version {PACKAGE_VERSION}");
        return ExitCode::SUCCESS;
    }

    let prefs = Preferences::load();
    let (width, height) = match (cli.width, cli.height) {
        (Some(w), Some(h)) if w > 0 && h > 0 => (w, h),
        _ => (prefs.window_width, prefs.window_height),
    };

    // Headless CLI export mode: `spek FILE PNG [WIDTH HEIGHT]`
    if let (Some(file), Some(png)) = (&cli.file, &cli.png) {
        return match run_headless_png(file, png, width, height, &prefs) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("{err}");
                ExitCode::FAILURE
            }
        };
    }

    let icon = window::icon::from_file_data(ICON_PNG, Some(image::ImageFormat::Png)).ok();
    let launch_file = cli.file;

    let result = iced::application(
        move || {
            SpekApp::boot(LaunchConfig {
                initial_file: launch_file.clone(),
                width,
                height,
                preferences: prefs.clone(),
            })
        },
        SpekApp::update,
        SpekApp::view,
    )
    .title(SpekApp::title)
    .theme(SpekApp::theme)
    .subscription(SpekApp::subscription)
    .window(window::Settings {
        size: Size::new(width as f32, height as f32),
        min_size: Some(Size::new(360.0, 260.0)),
        icon,
        ..window::Settings::default()
    })
    .run();

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Failed to run Spek GUI: {err}");
            ExitCode::FAILURE
        }
    }
}
