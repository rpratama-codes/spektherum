use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use futures::SinkExt;
use iced::keyboard::{self, Key, Modifiers};
use iced::widget::{
    Space, button, canvas, checkbox, column, container, image, opaque, row, rule, stack, text,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Size, Subscription, Task, Theme, event, window};

use crate::fft::bits_to_bands;
use crate::palette::{Palette, build_palette_rgba};
use crate::pipeline::{
    DEFAULT_FFT_BITS, DEFAULT_LRANGE, DEFAULT_URANGE, MAX_FFT_BITS, MAX_RANGE, MIN_FFT_BITS,
    MIN_RANGE, PipelineConfig, PipelineEvent, PipelineMeta, WindowFunction, run_pipeline,
};
use crate::preferences::Preferences;
use crate::render::{PACKAGE_NAME, PACKAGE_VERSION, RenderParams, SpectrogramBuffer, save_png};
use crate::ruler::{LPAD, RPAD, RULER};
use crate::spectrogram_widget::SpectrogramCanvas;

const TOOLBAR_HEIGHT: f32 = 38.0;
const STATUSBAR_HEIGHT: f32 = 24.0;
const ICON_PNG: &[u8] = include_bytes!("../data/icons/48x48/spek.png");

const AUDIO_EXTENSIONS: &[&str] = &[
    "3gp", "aac", "ac3", "aif", "aifc", "aiff", "amr", "awb", "ape", "au", "dts", "flac", "flv",
    "gsm", "m4a", "m4p", "m4r", "mka", "mp3", "mp4", "mp+", "mpc", "mpp", "oga", "ogg", "opus",
    "ra", "ram", "snd", "wav", "wma", "wv",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveModal {
    None,
    Preferences,
    About,
}

#[derive(Debug, Clone)]
pub enum Message {
    OpenFileDialog,
    FileSelected(Option<PathBuf>),
    SaveFileDialog,
    SavePathSelected(Option<PathBuf>),
    OpenPreferences,
    OpenAbout,
    CloseModal,
    OpenHelp,
    OpenWebsite,
    Quit,

    // Preferences toggles
    ToggleHideFullPath(bool),
    ToggleShowDetailedDesc(bool),

    // Analysis parameter controls
    NextChannel,
    PrevChannel,
    NextStream,
    PrevStream,
    NextWindowFn,
    PrevWindowFn,
    NextPalette,
    PrevPalette,
    IncFftBits,
    DecFftBits,
    IncUpperRange,
    DecUpperRange,
    IncLowerRange,
    DecLowerRange,

    // Runtime & pipeline events
    WindowResized(Size),
    ResizeDebounceTick(u64),
    FileDropped(PathBuf),
    KeyPressed {
        key: Key,
        modified_key: Key,
        modifiers: Modifiers,
    },
    PipelineUpdate(u64, PipelineEvent),
}

pub struct LaunchConfig {
    pub initial_file: Option<PathBuf>,
    pub width: u32,
    pub height: u32,
    pub preferences: Preferences,
}

pub struct SpekApp {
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

impl SpekApp {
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
            return format!("Spek - {name}");
        }
        "Spek - Acoustic Spectrum Analyser".to_string()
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
                let url = format!(
                    "https://github.com/MikeWang000000/spek-X/blob/v{PACKAGE_VERSION}/MANUAL.md"
                );
                let _ = Command::new("xdg-open").arg(url).spawn();
            }
            Message::OpenWebsite => {
                let _ = Command::new("xdg-open")
                    .arg("https://github.com/MikeWang000000/spek-X")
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
        let toolbar = self.view_toolbar();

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
            hover_info: None,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let statusbar = self.view_statusbar();

        let main_layout = column![toolbar, spec_canvas, statusbar]
            .width(Length::Fill)
            .height(Length::Fill);

        match self.active_modal {
            ActiveModal::None => main_layout.into(),
            ActiveModal::Preferences => {
                let modal = self.view_preferences_modal();
                stack![main_layout, modal_backdrop(modal)].into()
            }
            ActiveModal::About => {
                let modal = self.view_about_modal();
                stack![main_layout, modal_backdrop(modal)].into()
            }
        }
    }

    fn view_toolbar(&self) -> Element<'_, Message> {
        let mut bar = row![
            toolbar_button("Open", Message::OpenFileDialog),
            toolbar_button("Save PNG", Message::SaveFileDialog),
            toolbar_button("Preferences", Message::OpenPreferences),
        ]
        .spacing(6)
        .align_y(Alignment::Center);

        bar = bar.push(Space::new().width(10));
        bar = bar.push(chip_button(
            format!("Palette: {}", self.palette.name()),
            Message::NextPalette,
        ));
        bar = bar.push(chip_button(
            format!("Window: {}", self.window_function.name()),
            Message::NextWindowFn,
        ));
        bar = bar.push(chip_button(
            format!("FFT: {}", 1usize << self.fft_bits),
            Message::IncFftBits,
        ));

        if self.channels > 1 {
            bar = bar.push(chip_button(
                format!("Ch: {}/{}", self.channel + 1, self.channels),
                Message::NextChannel,
            ));
        }
        if self.streams > 1 {
            bar = bar.push(chip_button(
                format!("Stream: {}/{}", self.stream + 1, self.streams),
                Message::NextStream,
            ));
        }

        bar = bar.push(Space::new().width(Length::Fill));
        bar = bar.push(toolbar_button("Help", Message::OpenHelp));
        bar = bar.push(toolbar_button("About", Message::OpenAbout));

        container(bar)
            .width(Length::Fill)
            .height(Length::Fixed(TOOLBAR_HEIGHT))
            .padding([4, 8])
            .style(|_theme| container::Style {
                background: Some(Background::Color(Color::from_rgb(0.11, 0.12, 0.14))),
                border: Border {
                    color: Color::from_rgb(0.22, 0.23, 0.26),
                    width: 0.0,
                    radius: 0.0.into(),
                },
                ..Default::default()
            })
            .into()
    }

    fn view_statusbar(&self) -> Element<'_, Message> {
        let left_text = if let Some(notice) = &self.status_notice {
            notice.clone()
        } else if self.is_loading {
            "Analyzing audio stream...".to_string()
        } else {
            format!(
                "dB: {}..{}  |  Keys: [p] Palette  [f] Window  [w] FFT  [l/u] dB  [c] Ch  [s] Stream",
                self.lrange, self.urange
            )
        };

        let content = row![
            text(left_text)
                .size(11)
                .color(Color::from_rgb(0.72, 0.74, 0.78)),
            Space::new().width(Length::Fill),
            text(format!("{PACKAGE_NAME} {PACKAGE_VERSION}"))
                .size(11)
                .color(Color::from_rgb(0.55, 0.58, 0.62)),
        ]
        .align_y(Alignment::Center);

        container(content)
            .width(Length::Fill)
            .height(Length::Fixed(STATUSBAR_HEIGHT))
            .padding([3, 10])
            .style(|_theme| container::Style {
                background: Some(Background::Color(Color::from_rgb(0.08, 0.09, 0.11))),
                ..Default::default()
            })
            .into()
    }

    fn view_preferences_modal(&self) -> Element<'_, Message> {
        let content = column![
            text("Preferences").size(18).color(Color::WHITE),
            rule::horizontal(1),
            text("General")
                .size(14)
                .color(Color::from_rgb(0.85, 0.88, 0.92)),
            checkbox(self.prefs.hide_full_path)
                .label("Show filename only")
                .on_toggle(Message::ToggleHideFullPath),
            checkbox(self.prefs.show_detailed_description)
                .label("Show detailed description (FFT size & window function)")
                .on_toggle(Message::ToggleShowDetailedDesc),
            Space::new().height(8),
            row![
                Space::new().width(Length::Fill),
                button(text("OK").size(13))
                    .padding([6, 18])
                    .on_press(Message::CloseModal),
            ],
        ]
        .spacing(12)
        .width(Length::Fixed(380.0));

        modal_card(content.into())
    }

    fn view_about_modal(&self) -> Element<'_, Message> {
        let header = row![
            image(self.icon_handle.clone()).width(48).height(48),
            column![
                text(format!("{PACKAGE_NAME} {PACKAGE_VERSION}"))
                    .size(19)
                    .color(Color::WHITE),
                text("Spek - Acoustic Spectrum Analyser (Rust + Iced)")
                    .size(13)
                    .color(Color::from_rgb(0.78, 0.80, 0.84)),
            ]
            .spacing(3),
        ]
        .spacing(12)
        .align_y(Alignment::Center);

        let shortcuts = "\
Shortcuts:
  Ctrl+O / Ctrl+S  Open audio / Save PNG
  Ctrl+E           Preferences
  F1 / Shift+F1    Online manual / About
  p / P            Cycle palette (Spectrum, SoX, Mono)
  f / F            Cycle window (Hann, Hamming, Blackman-Harris)
  w / W            Increase / decrease FFT window size
  l / L, u / U     Adjust lower / upper dBFS dynamic range
  c / C, s / S     Switch audio channel / audio stream";

        let content = column![
            header,
            rule::horizontal(1),
            text("Copyright (c) 2010-2013 Alexander Kojevnikov and contributors.\nSpek-X by Mike Wang & contributors.")
                .size(12)
                .color(Color::from_rgb(0.76, 0.78, 0.82)),
            container(
                text(shortcuts)
                    .size(11.5)
                    .color(Color::from_rgb(0.82, 0.85, 0.90))
            )
            .padding(10)
            .width(Length::Fill)
            .style(|_theme| container::Style {
                background: Some(Background::Color(Color::from_rgb(0.08, 0.09, 0.11))),
                border: Border {
                    color: Color::from_rgb(0.22, 0.24, 0.28),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }),
            row![
                toolbar_button("Spek-X Website", Message::OpenWebsite),
                Space::new().width(Length::Fill),
                button(text("Close").size(13))
                    .padding([6, 18])
                    .on_press(Message::CloseModal),
            ]
            .align_y(Alignment::Center),
        ]
        .spacing(12)
        .width(Length::Fixed(440.0));

        modal_card(content.into())
    }
}

fn make_palette_handle(palette: Palette, fft_bits: u32) -> image::Handle {
    let h = bits_to_bands(fft_bits) as u32;
    let w = RULER as u32;
    let rgba = build_palette_rgba(palette, w, h);
    image::Handle::from_rgba(w, h, rgba)
}

fn toolbar_button(label: &str, msg: Message) -> Element<'_, Message> {
    button(text(label).size(12.5))
        .padding([5, 10])
        .style(button::secondary)
        .on_press(msg)
        .into()
}

fn chip_button(label: String, msg: Message) -> Element<'static, Message> {
    button(text(label).size(11.5))
        .padding([4, 8])
        .style(|_theme, status| {
            let bg = match status {
                button::Status::Hovered => Color::from_rgb(0.24, 0.26, 0.31),
                button::Status::Pressed => Color::from_rgb(0.18, 0.20, 0.24),
                _ => Color::from_rgb(0.17, 0.19, 0.23),
            };
            button::Style {
                background: Some(Background::Color(bg)),
                text_color: Color::from_rgb(0.90, 0.92, 0.95),
                border: Border {
                    color: Color::from_rgb(0.28, 0.30, 0.36),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                ..Default::default()
            }
        })
        .on_press(msg)
        .into()
}

fn modal_card<'a>(content: Element<'a, Message>) -> Element<'a, Message> {
    container(content)
        .padding(18)
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgb(0.13, 0.14, 0.17))),
            border: Border {
                color: Color::from_rgb(0.32, 0.35, 0.42),
                width: 1.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        })
        .into()
}

fn modal_backdrop<'a>(modal: Element<'a, Message>) -> Element<'a, Message> {
    opaque(
        container(modal)
            .width(Length::Fill)
            .height(Length::Fill)
            .center_x(Length::Fill)
            .center_y(Length::Fill)
            .style(|_theme| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.62))),
                ..Default::default()
            }),
    )
}

fn handle_runtime_event(ev: iced::Event) -> Option<Message> {
    match ev {
        iced::Event::Window(window::Event::Resized(size)) => Some(Message::WindowResized(size)),
        iced::Event::Window(window::Event::FileDropped(path)) => Some(Message::FileDropped(path)),
        iced::Event::Keyboard(keyboard::Event::KeyPressed {
            key,
            modified_key,
            modifiers,
            ..
        }) => Some(Message::KeyPressed {
            key,
            modified_key,
            modifiers,
        }),
        _ => None,
    }
}

fn map_shortcut(
    key: Key,
    modified_key: Key,
    modifiers: Modifiers,
    modal_open: bool,
) -> Option<Message> {
    if key == Key::Named(keyboard::key::Named::Escape) && modal_open {
        return Some(Message::CloseModal);
    }

    if key == Key::Named(keyboard::key::Named::F1) {
        return if modifiers.shift() {
            Some(Message::OpenAbout)
        } else {
            Some(Message::OpenHelp)
        };
    }

    if modifiers.control() && !modifiers.alt() {
        if let Key::Character(c) = key.as_ref() {
            return match c.to_ascii_lowercase().as_str() {
                "o" => Some(Message::OpenFileDialog),
                "s" => Some(Message::SaveFileDialog),
                "e" => Some(Message::OpenPreferences),
                "q" => Some(Message::Quit),
                _ => None,
            };
        }
        return None;
    }

    if modal_open || modifiers.alt() || modifiers.logo() {
        return None;
    }

    if let Key::Character(c) = modified_key.as_ref() {
        return match c {
            "c" => Some(Message::NextChannel),
            "C" => Some(Message::PrevChannel),
            "f" => Some(Message::NextWindowFn),
            "F" => Some(Message::PrevWindowFn),
            "l" => Some(Message::IncLowerRange),
            "L" => Some(Message::DecLowerRange),
            "p" => Some(Message::NextPalette),
            "P" => Some(Message::PrevPalette),
            "s" => Some(Message::NextStream),
            "S" => Some(Message::PrevStream),
            "u" => Some(Message::IncUpperRange),
            "U" => Some(Message::DecUpperRange),
            "w" => Some(Message::IncFftBits),
            "W" => Some(Message::DecFftBits),
            _ => None,
        };
    }

    None
}
