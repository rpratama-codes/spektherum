use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::SinkExt;
use iced::widget::{canvas, column, image, stack};
use iced::{Element, Length, Size, Subscription, Task, Theme, event, window};

use crate::ICON_PNG;
use crate::config::Preferences;
use crate::core::fft::bits_to_bands;
use crate::core::palette::{Palette, build_palette_rgba};
use crate::core::pipeline::{
    DEFAULT_FFT_BITS, DEFAULT_LRANGE, DEFAULT_URANGE, MAX_FFT_BITS, MAX_RANGE, MIN_FFT_BITS,
    MIN_RANGE, PipelineConfig, PipelineEvent, PipelineMeta, WindowFunction, run_pipeline,
};
use crate::render::ruler::{LPAD, RPAD, RULER};
use crate::render::{RenderParams, SpectrogramBuffer, save_png};
use crate::ui::canvas::SpectrogramCanvas;
use crate::ui::message::{ActiveModal, LaunchConfig, Message};
use crate::ui::modals::{about_modal, modal_backdrop, preferences_modal};
use crate::ui::shortcuts::{handle_runtime_event, map_shortcut};
use crate::ui::widgets::{STATUSBAR_HEIGHT, TOOLBAR_HEIGHT, ToolbarState, statusbar, toolbar};

const AUDIO_EXTENSIONS: &[&str] = &[
    "3gp", "aac", "ac3", "aif", "aifc", "aiff", "amr", "awb", "ape", "au", "dts", "flac", "flv",
    "gsm", "m4a", "m4p", "m4r", "mka", "mp3", "mp4", "mp+", "mpc", "mpp", "oga", "ogg", "opus",
    "ra", "ram", "snd", "wav", "wma", "wv",
];

/// Launch the Iced GUI application.
pub fn run(config: LaunchConfig) -> iced::Result {
    let width = config.width;
    let height = config.height;
    let icon = window::icon::from_file_data(ICON_PNG, Some(::image::ImageFormat::Png)).ok();

    iced::application(
        move || {
            SpektherumApp::boot(LaunchConfig {
                initial_file: config.initial_file.clone(),
                width,
                height,
                preferences: config.preferences.clone(),
            })
        },
        SpektherumApp::update,
        SpektherumApp::view,
    )
    .title(SpektherumApp::title)
    .theme(SpektherumApp::theme)
    .subscription(SpektherumApp::subscription)
    .window(window::Settings {
        size: Size::new(width as f32, height as f32),
        min_size: Some(Size::new(360.0, 260.0)),
        icon,
        ..window::Settings::default()
    })
    .run()
}

pub struct SpektherumApp {
    prefs: Preferences,
    window_size: Size,
    last_analyzed_width: i32,
    resize_seq: u64,

    path: Option<PathBuf>,
    cur_dir: PathBuf,

    streams: usize,
    stream: usize,
    channels: usize,
    channel: usize,
    window_function: WindowFunction,
    palette: Palette,
    fft_bits: u32,
    urange: i32,
    lrange: i32,

    meta: Option<PipelineMeta>,
    buffer: SpectrogramBuffer,
    spec_handle: Option<image::Handle>,
    palette_handle: image::Handle,
    icon_handle: image::Handle,

    is_loading: bool,
    status_notice: Option<String>,
    active_modal: ActiveModal,

    job_id: u64,
    cancel_flag: Option<Arc<AtomicBool>>,
}

impl SpektherumApp {
    pub fn boot(config: LaunchConfig) -> (Self, Task<Message>) {
        let palette = Palette::default();
        let fft_bits = DEFAULT_FFT_BITS;
        let palette_handle = make_palette_handle(palette, fft_bits);
        let icon_handle = image::Handle::from_bytes(ICON_PNG);
        let cur_dir = dirs::home_dir().unwrap_or_else(|| PathBuf::from("."));

        let mut app = Self {
            prefs: config.preferences,
            window_size: Size::new(config.width as f32, config.height as f32),
            last_analyzed_width: -1,
            resize_seq: 0,
            path: None,
            cur_dir,
            streams: 0,
            stream: 0,
            channels: 0,
            channel: 0,
            window_function: WindowFunction::default(),
            palette,
            fft_bits,
            urange: DEFAULT_URANGE,
            lrange: DEFAULT_LRANGE,
            meta: None,
            buffer: SpectrogramBuffer::empty(),
            spec_handle: None,
            palette_handle,
            icon_handle,
            is_loading: false,
            status_notice: None,
            active_modal: ActiveModal::None,
            job_id: 0,
            cancel_flag: None,
        };

        let task = if let Some(file) = config.initial_file {
            app.open_file(file)
        } else {
            Task::none()
        };

        (app, task)
    }

    pub fn title(&self) -> String {
        if let Some(path) = &self.path
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            return format!("Spektherum - {name}");
        }
        "Spektherum - Acoustic Spectrum Analyser".to_string()
    }

    pub fn theme(&self) -> Theme {
        Theme::Dark
    }

    fn canvas_dimensions(&self) -> (u32, u32) {
        let w = self.window_size.width.round().max(1.0) as u32;
        let h = (self.window_size.height - TOOLBAR_HEIGHT - STATUSBAR_HEIGHT)
            .round()
            .max(1.0) as u32;
        (w, h)
    }

    fn spectrogram_samples(&self) -> usize {
        let (cw, _) = self.canvas_dimensions();
        (cw as i32 - LPAD as i32 - RPAD as i32).max(0) as usize
    }

    fn cancel_running(&mut self) {
        if let Some(flag) = self.cancel_flag.take() {
            flag.store(true, Ordering::Relaxed);
        }
        self.is_loading = false;
    }

    fn open_file(&mut self, path: PathBuf) -> Task<Message> {
        if !path.is_file() {
            self.status_notice = Some(format!("File not found: {}", path.display()));
            return Task::none();
        }
        if let Some(parent) = path.parent() {
            self.cur_dir = parent.to_path_buf();
        }
        self.path = Some(path);
        self.stream = 0;
        self.channel = 0;
        self.status_notice = None;
        self.start_analysis()
    }

    fn start_analysis(&mut self) -> Task<Message> {
        let Some(path) = self.path.clone() else {
            return Task::none();
        };

        self.cancel_running();

        let samples = self.spectrogram_samples();
        let (cw, _) = self.canvas_dimensions();
        self.last_analyzed_width = cw as i32;

        if samples == 0 {
            self.buffer = SpectrogramBuffer::empty();
            self.spec_handle = None;
            return Task::none();
        }

        let bands = bits_to_bands(self.fft_bits);
        self.buffer = SpectrogramBuffer::new(samples, bands);
        self.spec_handle = None;
        self.is_loading = true;

        self.job_id += 1;
        let job_id = self.job_id;
        let cancel = Arc::new(AtomicBool::new(false));
        self.cancel_flag = Some(cancel.clone());

        let config = PipelineConfig {
            path,
            stream: self.stream,
            channel: self.channel,
            window_function: self.window_function,
            fft_bits: self.fft_bits,
            samples,
        };

        let stream = iced::stream::channel(64, async move |mut sender| {
            let (tx, mut rx) = tokio::sync::mpsc::channel::<PipelineEvent>(64);
            let cancel_worker = cancel.clone();

            std::thread::spawn(move || {
                run_pipeline(&config, &cancel_worker, |ev| {
                    let _ = tx.blocking_send(ev);
                });
            });

            while let Some(ev) = rx.recv().await {
                if sender.send((job_id, ev)).await.is_err() {
                    cancel.store(true, Ordering::Relaxed);
                    break;
                }
            }
        });

        Task::run(stream, |(id, ev)| Message::PipelineUpdate(id, ev))
    }

    fn refresh_spec_handle(&mut self) {
        if self.buffer.width > 0 && self.buffer.height > 0 && self.buffer.has_data {
            self.spec_handle = Some(image::Handle::from_rgba(
                self.buffer.width as u32,
                self.buffer.height as u32,
                self.buffer.rgba.clone(),
            ));
        }
    }

    fn recolor_spectrogram(&mut self) {
        self.palette_handle = make_palette_handle(self.palette, self.fft_bits);
        self.buffer.recolor(self.palette, self.lrange, self.urange);
        self.refresh_spec_handle();
    }

    fn display_title(&self) -> String {
        let Some(path) = &self.path else {
            return String::new();
        };
        if self.prefs.hide_full_path {
            path.file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| path.display().to_string())
        } else {
            path.display().to_string()
        }
    }

    fn display_description(&self) -> String {
        self.meta
            .as_ref()
            .map(|m| m.description(self.prefs.show_detailed_description))
            .unwrap_or_default()
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::OpenFileDialog => {
                let dir = self.cur_dir.clone();
                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Open File")
                            .set_directory(dir)
                            .add_filter("Audio files", AUDIO_EXTENSIONS)
                            .add_filter("All files", &["*"])
                            .pick_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::FileSelected,
                );
            }
            Message::FileSelected(Some(path)) => return self.open_file(path),
            Message::FileSelected(None) => {}

            Message::SaveFileDialog => {
                let dir = self.cur_dir.clone();
                let suggested = self
                    .path
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .and_then(|n| n.to_str())
                    .map(|n| format!("{n}.png"))
                    .unwrap_or_else(|| "Untitled.png".to_string());

                return Task::perform(
                    async move {
                        rfd::AsyncFileDialog::new()
                            .set_title("Save Spectrogram")
                            .set_directory(dir)
                            .set_file_name(suggested)
                            .add_filter("PNG images", &["png"])
                            .save_file()
                            .await
                            .map(|h| h.path().to_path_buf())
                    },
                    Message::SavePathSelected,
                );
            }
            Message::SavePathSelected(Some(out_path)) => {
                if let Some(parent) = out_path.parent() {
                    self.cur_dir = parent.to_path_buf();
                }
                let (w, h) = self.canvas_dimensions();
                let title = self.display_title();
                let desc = self.display_description();
                let duration = self.meta.as_ref().map(|m| m.info.duration).unwrap_or(0.0);
                let sample_rate = self.meta.as_ref().map(|m| m.info.sample_rate).unwrap_or(0);

                let params = RenderParams {
                    width: w,
                    height: h,
                    buffer: &self.buffer,
                    palette: self.palette,
                    urange: self.urange,
                    lrange: self.lrange,
                    duration,
                    sample_rate,
                    title: &title,
                    description: &desc,
                };
                match save_png(&out_path, &params) {
                    Ok(()) => {
                        self.status_notice = Some(format!("Saved PNG: {}", out_path.display()));
                    }
                    Err(e) => {
                        self.status_notice = Some(e);
                    }
                }
            }
            Message::SavePathSelected(None) => {}

            Message::OpenPreferences => {
                self.active_modal = if self.active_modal == ActiveModal::Preferences {
                    ActiveModal::None
                } else {
                    ActiveModal::Preferences
                };
            }
            Message::OpenAbout => {
                self.active_modal = if self.active_modal == ActiveModal::About {
                    ActiveModal::None
                } else {
                    ActiveModal::About
                };
            }
            Message::CloseModal => {
                self.active_modal = ActiveModal::None;
            }
            Message::OpenHelp => {
                let _ = Command::new("xdg-open")
                    .arg("https://github.com/rpratama-codes/spektherum/blob/main/MANUAL.md")
                    .spawn();
            }
            Message::OpenWebsite => {
                let _ = Command::new("xdg-open")
                    .arg("https://github.com/rpratama-codes/spektherum")
                    .spawn();
            }
            Message::Quit => {
                self.cancel_running();
                return iced::exit();
            }

            Message::ToggleHideFullPath(val) => {
                self.prefs.hide_full_path = val;
                self.prefs.save();
            }
            Message::ToggleShowDetailedDesc(val) => {
                self.prefs.show_detailed_description = val;
                self.prefs.save();
            }

            Message::NextChannel => {
                if self.channels > 1 {
                    self.channel = (self.channel + 1) % self.channels;
                    return self.start_analysis();
                }
            }
            Message::PrevChannel => {
                if self.channels > 1 {
                    self.channel = (self.channel + self.channels - 1) % self.channels;
                    return self.start_analysis();
                }
            }
            Message::NextStream => {
                if self.streams > 1 {
                    self.stream = (self.stream + 1) % self.streams;
                    self.channel = 0;
                    return self.start_analysis();
                }
            }
            Message::PrevStream => {
                if self.streams > 1 {
                    self.stream = (self.stream + self.streams - 1) % self.streams;
                    self.channel = 0;
                    return self.start_analysis();
                }
            }
            Message::NextWindowFn => {
                self.window_function = self.window_function.next();
                return self.start_analysis();
            }
            Message::PrevWindowFn => {
                self.window_function = self.window_function.prev();
                return self.start_analysis();
            }
            Message::NextPalette => {
                self.palette = self.palette.next();
                self.recolor_spectrogram();
            }
            Message::PrevPalette => {
                self.palette = self.palette.prev();
                self.recolor_spectrogram();
            }
            Message::IncFftBits => {
                let next = (self.fft_bits + 1).min(MAX_FFT_BITS);
                if next != self.fft_bits {
                    self.fft_bits = next;
                    self.palette_handle = make_palette_handle(self.palette, self.fft_bits);
                    return self.start_analysis();
                }
            }
            Message::DecFftBits => {
                let next = self.fft_bits.saturating_sub(1).max(MIN_FFT_BITS);
                if next != self.fft_bits {
                    self.fft_bits = next;
                    self.palette_handle = make_palette_handle(self.palette, self.fft_bits);
                    return self.start_analysis();
                }
            }
            Message::IncUpperRange => {
                let next = (self.urange + 1).min(MAX_RANGE);
                if next != self.urange {
                    self.urange = next;
                    self.recolor_spectrogram();
                }
            }
            Message::DecUpperRange => {
                let next = (self.urange - 1).max(self.lrange + 1);
                if next != self.urange {
                    self.urange = next;
                    self.recolor_spectrogram();
                }
            }
            Message::IncLowerRange => {
                let next = (self.lrange + 1).min(self.urange - 1);
                if next != self.lrange {
                    self.lrange = next;
                    self.recolor_spectrogram();
                }
            }
            Message::DecLowerRange => {
                let next = (self.lrange - 1).max(MIN_RANGE);
                if next != self.lrange {
                    self.lrange = next;
                    self.recolor_spectrogram();
                }
            }

            Message::WindowResized(size) => {
                let width_changed = size.width.round() as i32 != self.last_analyzed_width;
                self.window_size = size;
                if width_changed && self.path.is_some() {
                    self.resize_seq += 1;
                    let seq = self.resize_seq;
                    return Task::perform(
                        async move {
                            tokio::time::sleep(Duration::from_millis(140)).await;
                            seq
                        },
                        Message::ResizeDebounceTick,
                    );
                }
            }
            Message::ResizeDebounceTick(seq) => {
                if seq == self.resize_seq && self.path.is_some() {
                    let (cw, _) = self.canvas_dimensions();
                    if cw as i32 != self.last_analyzed_width {
                        return self.start_analysis();
                    }
                }
            }
            Message::FileDropped(path) => {
                self.active_modal = ActiveModal::None;
                return self.open_file(path);
            }
            Message::KeyPressed {
                key,
                modified_key,
                modifiers,
            } => {
                let modal_open = self.active_modal != ActiveModal::None;
                if let Some(mapped) = map_shortcut(key, modified_key, modifiers, modal_open) {
                    return self.update(mapped);
                }
            }
            Message::PipelineUpdate(job_id, ev) => {
                if job_id != self.job_id {
                    return Task::none();
                }
                match ev {
                    PipelineEvent::Metadata(meta) => {
                        self.streams = meta.info.streams;
                        self.channels = meta.info.channels;
                        self.channel = meta.channel;
                        self.meta = Some(meta);
                    }
                    PipelineEvent::Columns(cols) => {
                        for (col_idx, values) in cols {
                            self.buffer.set_column(
                                col_idx,
                                &values,
                                self.palette,
                                self.lrange,
                                self.urange,
                            );
                        }
                        self.refresh_spec_handle();
                    }
                    PipelineEvent::Finished => {
                        self.is_loading = false;
                        self.cancel_flag = None;
                        self.refresh_spec_handle();
                    }
                }
            }
        }

        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        event::listen().filter_map(handle_runtime_event)
    }

    pub fn view(&self) -> Element<'_, Message> {
        let bar = toolbar(ToolbarState {
            palette: self.palette,
            window_function: self.window_function,
            fft_bits: self.fft_bits,
            channels: self.channels,
            channel: self.channel,
            streams: self.streams,
            stream: self.stream,
        });

        let title = self.display_title();
        let description = self.display_description();
        let duration = self.meta.as_ref().map(|m| m.info.duration).unwrap_or(0.0);
        let sample_rate = self.meta.as_ref().map(|m| m.info.sample_rate).unwrap_or(0);

        let spec_canvas = canvas(SpectrogramCanvas {
            spec_handle: self.spec_handle.as_ref(),
            palette_handle: &self.palette_handle,
            has_file: self.path.is_some(),
            title,
            description,
            duration,
            sample_rate,
            urange: self.urange,
            lrange: self.lrange,
            is_loading: self.is_loading,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let status = statusbar(
            self.status_notice.as_deref(),
            self.is_loading,
            self.lrange,
            self.urange,
        );

        let main_layout = column![bar, spec_canvas, status]
            .width(Length::Fill)
            .height(Length::Fill);

        match self.active_modal {
            ActiveModal::None => main_layout.into(),
            ActiveModal::Preferences => {
                stack![main_layout, modal_backdrop(preferences_modal(&self.prefs))].into()
            }
            ActiveModal::About => {
                stack![main_layout, modal_backdrop(about_modal(&self.icon_handle))].into()
            }
        }
    }
}

fn make_palette_handle(palette: Palette, fft_bits: u32) -> image::Handle {
    let h = bits_to_bands(fft_bits) as u32;
    let w = RULER as u32;
    let rgba = build_palette_rgba(palette, w, h);
    image::Handle::from_rgba(w, h, rgba)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::audio::{AudioError, AudioInfo};

    fn boot_app() -> SpektherumApp {
        let (app, _task) = SpektherumApp::boot(LaunchConfig {
            initial_file: None,
            width: 800,
            height: 600,
            preferences: Preferences::default(),
        });
        app
    }

    #[test]
    fn boot_defaults_and_modal_toggles() {
        let mut app = boot_app();
        assert_eq!(app.title(), "Spektherum - Acoustic Spectrum Analyser");
        assert_eq!(app.theme(), Theme::Dark);
        assert_eq!(app.active_modal, ActiveModal::None);

        let _ = app.update(Message::OpenPreferences);
        assert_eq!(app.active_modal, ActiveModal::Preferences);
        let _ = app.update(Message::OpenPreferences);
        assert_eq!(app.active_modal, ActiveModal::None);

        let _ = app.update(Message::OpenAbout);
        assert_eq!(app.active_modal, ActiveModal::About);
        let _ = app.update(Message::CloseModal);
        assert_eq!(app.active_modal, ActiveModal::None);
    }

    #[test]
    fn palette_and_db_range_clamping() {
        let mut app = boot_app();
        assert_eq!(app.palette, Palette::Spectrum);
        let _ = app.update(Message::NextPalette);
        assert_eq!(app.palette, Palette::Sox);
        let _ = app.update(Message::PrevPalette);
        assert_eq!(app.palette, Palette::Spectrum);

        // Upper range cannot exceed MAX_RANGE (0)
        assert_eq!(app.urange, DEFAULT_URANGE);
        let _ = app.update(Message::IncUpperRange);
        assert_eq!(app.urange, MAX_RANGE);

        // Decreasing upper range works and stops at lrange + 1
        app.urange = -10;
        app.lrange = -11;
        let _ = app.update(Message::DecUpperRange);
        assert_eq!(app.urange, -10);

        // Increasing lower range stops at urange - 1
        let _ = app.update(Message::IncLowerRange);
        assert_eq!(app.lrange, -11);

        // Lower range cannot drop below MIN_RANGE (-140)
        app.lrange = MIN_RANGE;
        let _ = app.update(Message::DecLowerRange);
        assert_eq!(app.lrange, MIN_RANGE);
    }

    #[test]
    fn fft_bits_clamped_to_supported_bounds() {
        let mut app = boot_app();
        app.fft_bits = MAX_FFT_BITS;
        let _ = app.update(Message::IncFftBits);
        assert_eq!(app.fft_bits, MAX_FFT_BITS);

        app.fft_bits = MIN_FFT_BITS;
        let _ = app.update(Message::DecFftBits);
        assert_eq!(app.fft_bits, MIN_FFT_BITS);
    }

    #[test]
    fn missing_file_sets_status_notice_and_pipeline_updates_state() {
        let mut app = boot_app();
        let _ = app.update(Message::FileSelected(Some(PathBuf::from(
            "/nonexistent/spektherum_missing_audio.flac",
        ))));
        assert!(
            app.status_notice
                .as_deref()
                .is_some_and(|s| s.contains("File not found"))
        );

        // Configure active job and verify stale job_id is ignored
        app.job_id = 5;
        app.is_loading = true;
        app.buffer = SpectrogramBuffer::new(4, 3);
        let meta = PipelineMeta {
            info: AudioInfo {
                path: PathBuf::from("/music/demo.flac"),
                error: AudioError::Ok,
                audio_stream_index: 0,
                codec_name: "FLAC".to_string(),
                bit_rate: 0,
                sample_rate: 48_000,
                bits_per_sample: 24,
                streams: 2,
                channels: 2,
                duration: 5.0,
                time_base_num: 1,
                time_base_den: 48_000,
            },
            stream: 0,
            channel: 1,
            fft_size: 2048,
            window_function: WindowFunction::Hann,
        };

        let _ = app.update(Message::PipelineUpdate(
            4,
            PipelineEvent::Metadata(meta.clone()),
        ));
        assert!(app.meta.is_none());

        let _ = app.update(Message::PipelineUpdate(5, PipelineEvent::Metadata(meta)));
        assert_eq!(app.streams, 2);
        assert_eq!(app.channels, 2);
        assert_eq!(app.channel, 1);

        let _ = app.update(Message::PipelineUpdate(
            5,
            PipelineEvent::Columns(vec![(0, vec![-120.0, -60.0, 0.0])]),
        ));
        assert!(app.buffer.has_data);
        assert!(app.spec_handle.is_some());

        let _ = app.update(Message::PipelineUpdate(5, PipelineEvent::Finished));
        assert!(!app.is_loading);

        // Verify display_title respects hide_full_path
        app.path = Some(PathBuf::from("/music/demo.flac"));
        assert_eq!(app.title(), "Spektherum - demo.flac");
        assert_eq!(app.display_title(), "/music/demo.flac");
        app.prefs.hide_full_path = true;
        assert_eq!(app.display_title(), "demo.flac");
    }
}
