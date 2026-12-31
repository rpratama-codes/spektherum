use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use futures::SinkExt;
use iced::keyboard::{self, Key};
use iced::widget::{Space, canvas, column, container, image, mouse_area, operation, shader, stack};
use iced::{
    Background, Border, Color, Element, Length, Size, Subscription, Task, Theme, clipboard, event,
    window,
};

use crate::ICON_PNG;
use crate::config::{
    ExportNameContext, Preferences, ensure_export_extension, expand_tilde_path,
    format_export_filename,
};
use crate::core::audio::{AudioInfo, probe_audio, write_audio_metadata};
use crate::core::fft::bits_to_bands;
use crate::core::palette::{Palette, build_palette_rgba};
use crate::core::pipeline::{
    DEFAULT_FFT_BITS, DEFAULT_LRANGE, DEFAULT_URANGE, MAX_FFT_BITS, MAX_RANGE, MIN_FFT_BITS,
    MIN_RANGE, PipelineConfig, PipelineEvent, PipelineMeta, WindowFunction, run_pipeline,
};
use crate::render::gpu;
use crate::render::ruler::{LPAD, RPAD, RULER};
use crate::render::{ExportImageFormat, RenderParams, SpectrogramBuffer, save_image};
use crate::ui::canvas::SpectrogramCanvas;
use crate::ui::context_menu::{ContextMenuState, TextContextTarget, context_menu_overlay};
use crate::ui::dialogs::{
    ExportDialogState, MAX_EXPORT_DIMENSION, MIN_EXPORT_DIMENSION, about_dialog,
    confirm_save_metadata_dialog, dialog_window_spec, preferences_dialog, save_spectrogram_dialog,
};
use crate::ui::gpu_spectrogram::GpuSpectrogram;
use crate::ui::info_panel::{
    DEFAULT_INFO_PANEL_HEIGHT, EditableTag, SPLITTER_HEIGHT, clamp_info_panel_height,
    file_info_panel, format_all_file_info, resize_splitter,
};
use crate::ui::input::{
    handle_runtime_event_with_status, handle_splitter_drag_event, last_cursor_position,
    last_cursor_window, map_shortcut,
};
#[cfg(target_os = "macos")]
use crate::ui::macos_menu::{self, NativeMenuSnapshot};
use crate::ui::menubar::{MENUBAR_HEIGHT, MenubarState, menu_dropdown_overlay, menubar};
use crate::ui::message::{ActiveDialog, ActiveMenu, LaunchConfig, Message};
use crate::ui::text_editing::{
    EditableField, TextCursorSnapshot, TextUndoHistory, apply_paste_at_cursor,
    extract_selection_or_all, remove_char_range, sanitize_single_line_paste,
};
use crate::ui::typography;
#[cfg(target_os = "linux")]
use crate::ui::wayland_dnd::{WaylandDndEvent, extract_wayland_display, run_wayland_dnd_loop};

const AUDIO_EXTENSIONS: &[&str] = &[
    "3gp", "aac", "ac3", "aif", "aifc", "aiff", "amr", "awb", "ape", "au", "dts", "flac", "flv",
    "gsm", "m4a", "m4p", "m4r", "mka", "mp3", "mp4", "mp+", "mpc", "mpp", "oga", "ogg", "opus",
    "ra", "ram", "snd", "wav", "wma", "wv",
];

fn load_app_icon() -> Option<window::Icon> {
    window::icon::from_file_data(ICON_PNG, Some(::image::ImageFormat::Png)).ok()
}

fn open_external_url(url: &str) {
    #[cfg(target_os = "macos")]
    let _ = Command::new("open").arg(url).spawn();

    #[cfg(target_os = "windows")]
    let _ = Command::new("cmd").args(["/C", "start", "", url]).spawn();

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    let _ = Command::new("xdg-open").arg(url).spawn();
}

#[cfg(target_os = "linux")]
fn platform_window_settings() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific {
        application_id: "spektherum".to_string(),
        ..Default::default()
    }
}

#[cfg(not(target_os = "linux"))]
fn platform_window_settings() -> window::settings::PlatformSpecific {
    window::settings::PlatformSpecific::default()
}

/// Launch the multi-window Iced GUI application.
pub fn run(config: LaunchConfig) -> iced::Result {
    let width = config.width;
    let height = config.height;

    iced::daemon(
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
    .default_font(typography::font_regular())
    .antialiasing(true)
    .subscription(SpektherumApp::subscription)
    .run()
}

/// Minimum interval between progressive spectrogram texture uploads while streaming.
/// Prevents cloning multi-megabyte RGBA buffers on every column batch when maximized.
const SPEC_REFRESH_INTERVAL: Duration = Duration::from_millis(50);

pub struct SpektherumApp {
    prefs: Preferences,
    main_window: window::Id,
    dialog_window: Option<window::Id>,
    window_size: Size,
    dialog_size: Size,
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
    original_tags: Vec<EditableTag>,
    editable_tags: Vec<EditableTag>,
    is_saving_metadata: bool,
    export_dialog: ExportDialogState,
    is_exporting_image: bool,
    buffer: SpectrogramBuffer,
    use_gpu_realtime: bool,
    gpu_values: Arc<Vec<f32>>,
    gpu_values_rev: u64,
    spec_handle: Option<image::Handle>,
    last_spec_refresh: Option<Instant>,
    canvas_cache: canvas::Cache,
    palette_handle: image::Handle,
    icon_handle: image::Handle,

    is_loading: bool,
    status_notice: Option<String>,
    active_menu: ActiveMenu,
    active_dialog: ActiveDialog,
    context_menu: Option<ContextMenuState>,
    text_undo: TextUndoHistory,
    show_file_info: bool,
    info_panel_height: f32,
    is_dragging_splitter: bool,
    is_hovering_splitter: bool,
    is_file_hovered: bool,
    #[cfg(target_os = "linux")]
    wayland_dnd_probing: bool,
    #[cfg(target_os = "linux")]
    wayland_dnd_started: bool,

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

        let export_dir = config.preferences.resolved_export_dir();
        let export_format = config.preferences.export_format;
        let export_dialog = ExportDialogState {
            format: export_format,
            width_input: config.width.to_string(),
            height_input: config.height.to_string(),
            directory: export_dir.display().to_string(),
            filename: format!("Untitled.{}", export_format.extension()),
            filename_manually_edited: false,
            use_custom_resolution: false,
        };

        let (main_window, open_main_task) = window::open(window::Settings {
            size: Size::new(config.width as f32, config.height as f32),
            min_size: Some(Size::new(440.0, 320.0)),
            icon: load_app_icon(),
            exit_on_close_request: false,
            platform_specific: platform_window_settings(),
            ..window::Settings::default()
        });

        let mut app = Self {
            prefs: config.preferences,
            main_window,
            dialog_window: None,
            window_size: Size::new(config.width as f32, config.height as f32),
            dialog_size: Size::new(500.0, 400.0),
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
            original_tags: Vec::new(),
            editable_tags: Vec::new(),
            is_saving_metadata: false,
            export_dialog,
            is_exporting_image: false,
            buffer: SpectrogramBuffer::empty(),
            use_gpu_realtime: gpu::is_hardware_gpu_available(),
            gpu_values: Arc::new(Vec::new()),
            gpu_values_rev: 0,
            spec_handle: None,
            last_spec_refresh: None,
            canvas_cache: canvas::Cache::new(),
            palette_handle,
            icon_handle,
            is_loading: false,
            status_notice: None,
            active_menu: ActiveMenu::None,
            active_dialog: ActiveDialog::None,
            context_menu: None,
            text_undo: TextUndoHistory::default(),
            show_file_info: true,
            info_panel_height: DEFAULT_INFO_PANEL_HEIGHT,
            is_dragging_splitter: false,
            is_hovering_splitter: false,
            is_file_hovered: false,
            #[cfg(target_os = "linux")]
            wayland_dnd_probing: false,
            #[cfg(target_os = "linux")]
            wayland_dnd_started: false,
            job_id: 0,
            cancel_flag: None,
        };

        let open_task = if let Some(file) = config.initial_file {
            app.open_file(file)
        } else {
            Task::none()
        };

        (
            app,
            Task::batch([open_main_task.map(Message::WindowOpened), open_task]),
        )
    }

    pub fn title(&self, window_id: window::Id) -> String {
        if self.dialog_window == Some(window_id) {
            return dialog_window_spec(self.active_dialog).0.to_string();
        }
        if let Some(path) = &self.path
            && let Some(name) = path.file_name().and_then(|n| n.to_str())
        {
            return format!("Spektherum - {name}");
        }
        "Spektherum - Acoustic Spectrum Analyser".to_string()
    }

    pub fn theme(&self, _window_id: window::Id) -> Theme {
        Theme::Dark
    }

    fn open_dialog(&mut self, kind: ActiveDialog) -> Task<Message> {
        let mut tasks = Vec::new();
        if let Some(prev_id) = self.dialog_window.take() {
            if self
                .context_menu
                .as_ref()
                .is_some_and(|c| c.window_id == prev_id)
            {
                self.context_menu = None;
            }
            tasks.push(window::close(prev_id));
        }

        let (_title, size, min_size, resizable) = dialog_window_spec(kind);
        let (id, open_task) = window::open(window::Settings {
            size,
            min_size,
            resizable,
            decorations: true,
            position: window::Position::Centered,
            icon: load_app_icon(),
            exit_on_close_request: false,
            platform_specific: platform_window_settings(),
            ..window::Settings::default()
        });

        self.dialog_window = Some(id);
        self.dialog_size = size;
        self.active_dialog = kind;
        tasks.push(open_task.discard());
        Task::batch(tasks)
    }

    fn close_dialog(&mut self) -> Task<Message> {
        self.active_dialog = ActiveDialog::None;
        if let Some(id) = self.dialog_window.take() {
            if self
                .context_menu
                .as_ref()
                .is_some_and(|c| c.window_id == id)
            {
                self.context_menu = None;
            }
            return window::close(id);
        }
        Task::none()
    }

    fn effective_info_panel_height(&self) -> f32 {
        clamp_info_panel_height(
            self.info_panel_height,
            self.window_size.height,
            MENUBAR_HEIGHT,
        )
    }

    fn canvas_dimensions(&self) -> (u32, u32) {
        let bottom_h = if self.show_file_info {
            SPLITTER_HEIGHT + self.effective_info_panel_height()
        } else {
            0.0
        };
        let w = self.window_size.width.round().max(1.0) as u32;
        let h = (self.window_size.height - MENUBAR_HEIGHT - bottom_h)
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

    fn has_valid_file(&self) -> bool {
        self.path.is_some() && self.meta.as_ref().is_some_and(|m| m.info.error.is_ok())
    }

    fn can_save_spectrogram(&self) -> bool {
        self.has_valid_file()
            && self.buffer.has_data
            && (self.use_gpu_realtime || self.spec_handle.is_some())
    }

    fn metadata_dirty(&self) -> bool {
        self.editable_tags != self.original_tags
    }

    fn can_save_metadata(&self) -> bool {
        self.has_valid_file() && self.metadata_dirty() && !self.is_saving_metadata
    }

    fn sync_tags_from_info(&mut self, info: &AudioInfo) {
        self.original_tags = info.probe.tags.iter().map(EditableTag::from).collect();
        self.editable_tags = self.original_tags.clone();
    }

    fn tag_value(&self, key: &str) -> Option<&str> {
        self.editable_tags
            .iter()
            .find(|t| t.key.eq_ignore_ascii_case(key))
            .map(|t| t.value.trim())
            .filter(|v| !v.is_empty())
    }

    fn export_filename_for(&self, width: u32, height: u32, format: ExportImageFormat) -> String {
        let ctx = ExportNameContext {
            source_path: self.path.as_deref(),
            title_tag: self.tag_value("title"),
            artist_tag: self.tag_value("artist"),
            album_tag: self.tag_value("album"),
            palette: self.palette.name(),
            width,
            height,
            fft_size: 1usize << self.fft_bits,
        };
        format_export_filename(&self.prefs.export_name_template, &ctx, format)
    }

    fn prepare_export_dialog(&mut self) {
        let (cw, ch) = self.canvas_dimensions();
        let w = cw.clamp(MIN_EXPORT_DIMENSION, MAX_EXPORT_DIMENSION);
        let h = ch.clamp(MIN_EXPORT_DIMENSION, MAX_EXPORT_DIMENSION);
        let format = self.prefs.export_format;
        self.text_undo.clear_export();
        self.export_dialog = ExportDialogState {
            format,
            width_input: w.to_string(),
            height_input: h.to_string(),
            directory: self.prefs.resolved_export_dir().display().to_string(),
            filename: self.export_filename_for(w, h, format),
            filename_manually_edited: false,
            use_custom_resolution: false,
        };
    }

    fn is_field_visible(&self, field: EditableField) -> bool {
        match field {
            EditableField::MetadataKey(_) | EditableField::MetadataValue(_) => {
                self.show_file_info && !self.is_saving_metadata
            }
            EditableField::ExportDirectory
            | EditableField::ExportFilename
            | EditableField::ExportWidth
            | EditableField::ExportHeight => {
                self.active_dialog == ActiveDialog::SaveSpectrogram && !self.is_exporting_image
            }
            EditableField::PrefExportDirectory | EditableField::PrefExportNameTemplate => {
                self.active_dialog == ActiveDialog::Preferences
            }
        }
    }

    fn set_editable_field_recorded(&mut self, field: EditableField, new_value: String) {
        let Some(slot) = self.editable_field_mut(field) else {
            return;
        };
        let prev = std::mem::replace(slot, new_value);
        let next = slot.clone();
        self.text_undo.record_change(field, prev, &next);
        self.on_editable_field_mutated(field);
    }

    fn apply_undo_or_redo(&mut self, field: EditableField, redo: bool) -> Task<Message> {
        if !self.is_field_visible(field) {
            return Task::none();
        }
        let Some(current) = self.editable_field_mut(field).cloned() else {
            return Task::none();
        };
        let restored = if redo {
            self.text_undo.redo(field, current)
        } else {
            self.text_undo.undo(field, current)
        };
        if let Some(val) = restored
            && let Some(slot) = self.editable_field_mut(field)
        {
            *slot = val;
            self.on_editable_field_mutated(field);
            return Task::batch([
                operation::focus(field.widget_id()),
                operation::move_cursor_to_end(field.widget_id()),
            ]);
        }
        Task::none()
    }

    fn editable_field_mut(&mut self, field: EditableField) -> Option<&mut String> {
        match field {
            EditableField::MetadataKey(idx) => {
                if self.is_saving_metadata {
                    None
                } else {
                    self.editable_tags.get_mut(idx).map(|t| &mut t.key)
                }
            }
            EditableField::MetadataValue(idx) => {
                if self.is_saving_metadata {
                    None
                } else {
                    self.editable_tags.get_mut(idx).map(|t| &mut t.value)
                }
            }
            EditableField::ExportDirectory => Some(&mut self.export_dialog.directory),
            EditableField::ExportFilename => Some(&mut self.export_dialog.filename),
            EditableField::ExportWidth => Some(&mut self.export_dialog.width_input),
            EditableField::ExportHeight => Some(&mut self.export_dialog.height_input),
            EditableField::PrefExportDirectory => Some(&mut self.prefs.export_dir),
            EditableField::PrefExportNameTemplate => Some(&mut self.prefs.export_name_template),
        }
    }

    fn on_editable_field_mutated(&mut self, field: EditableField) {
        match field {
            EditableField::ExportFilename => {
                self.export_dialog.filename_manually_edited = true;
            }
            EditableField::ExportWidth | EditableField::ExportHeight => {
                self.export_dialog.use_custom_resolution = false;
                if !self.export_dialog.filename_manually_edited
                    && let Ok((w, h)) = self.export_dialog.validated_dimensions()
                {
                    self.export_dialog.filename =
                        self.export_filename_for(w, h, self.export_dialog.format);
                }
            }
            EditableField::PrefExportDirectory | EditableField::PrefExportNameTemplate => {
                self.prefs.save();
            }
            _ => {}
        }
    }

    fn open_file(&mut self, path: PathBuf) -> Task<Message> {
        if path.is_dir() {
            self.status_notice = Some(format!("Cannot analyze a folder: {}", path.display()));
            return Task::none();
        }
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
        self.original_tags.clear();
        self.editable_tags.clear();
        self.text_undo.clear_metadata();
        self.is_saving_metadata = false;
        self.status_notice = None;
        let close_export_task = if self.active_dialog == ActiveDialog::SaveSpectrogram {
            self.close_dialog()
        } else {
            Task::none()
        };
        Task::batch([close_export_task, self.start_analysis()])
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
            self.gpu_values = Arc::new(Vec::new());
            self.gpu_values_rev = self.gpu_values_rev.wrapping_add(1);
            self.spec_handle = None;
            self.last_spec_refresh = None;
            self.canvas_cache.clear();
            return Task::none();
        }

        let bands = bits_to_bands(self.fft_bits);
        self.buffer = if self.use_gpu_realtime {
            SpectrogramBuffer::new_values_only(samples, bands)
        } else {
            SpectrogramBuffer::new(samples, bands)
        };
        self.gpu_values = Arc::new(Vec::new());
        self.gpu_values_rev = self.gpu_values_rev.wrapping_add(1);
        self.spec_handle = None;
        self.last_spec_refresh = None;
        self.canvas_cache.clear();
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
            if self.use_gpu_realtime {
                self.gpu_values = Arc::new(self.buffer.values.clone());
                self.gpu_values_rev = self.gpu_values_rev.wrapping_add(1);
                self.last_spec_refresh = Some(Instant::now());
            } else {
                self.spec_handle = Some(image::Handle::from_rgba(
                    self.buffer.width as u32,
                    self.buffer.height as u32,
                    self.buffer.rgba.clone(),
                ));
                self.last_spec_refresh = Some(Instant::now());
                self.canvas_cache.clear();
            }
        }
    }

    fn recolor_spectrogram(&mut self) {
        self.palette_handle = make_palette_handle(self.palette, self.fft_bits);
        self.canvas_cache.clear();
        if !self.use_gpu_realtime {
            self.buffer.recolor(self.palette, self.lrange, self.urange);
            self.refresh_spec_handle();
        }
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

    #[cfg(target_os = "macos")]
    fn native_menu_snapshot(&self) -> NativeMenuSnapshot {
        NativeMenuSnapshot {
            palette: self.palette,
            window_function: self.window_function,
            fft_bits: self.fft_bits,
            lrange: self.lrange,
            urange: self.urange,
            channels: self.channels,
            channel: self.channel,
            streams: self.streams,
            stream: self.stream,
            show_file_info: self.show_file_info,
            can_save_spectrogram: self.can_save_spectrogram(),
            can_save_metadata: self.can_save_metadata(),
            metadata_dirty: self.metadata_dirty(),
        }
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        let task = self.update_inner(message);
        #[cfg(target_os = "macos")]
        macos_menu::sync(self.native_menu_snapshot());
        task
    }

    fn update_inner(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::ToggleMenu(menu) => {
                self.context_menu = None;
                self.active_menu = if self.active_menu == menu {
                    ActiveMenu::None
                } else {
                    menu
                };
            }
            Message::HoverMenu(menu) => {
                if self.active_menu != ActiveMenu::None && self.active_menu != menu {
                    self.active_menu = menu;
                }
            }
            Message::CloseMenu => {
                self.active_menu = ActiveMenu::None;
            }

            Message::CanvasDoubleClicked => {
                if self.path.is_none()
                    && self.active_menu == ActiveMenu::None
                    && self.context_menu.is_none()
                {
                    return self.update(Message::OpenFileDialog);
                }
            }
            Message::OpenFileDialog => {
                self.active_menu = ActiveMenu::None;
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
                self.active_menu = ActiveMenu::None;
                self.context_menu = None;
                if self.active_dialog == ActiveDialog::SaveSpectrogram {
                    return self.close_dialog();
                }
                if !self.can_save_spectrogram() {
                    return Task::none();
                }
                self.prepare_export_dialog();
                return self.open_dialog(ActiveDialog::SaveSpectrogram);
            }
            Message::ExportFormatChanged(fmt) => {
                self.export_dialog.format = fmt;
                let next_name = ensure_export_extension(&self.export_dialog.filename, fmt);
                let prev = std::mem::replace(&mut self.export_dialog.filename, next_name.clone());
                self.text_undo
                    .record_change(EditableField::ExportFilename, prev, &next_name);
            }
            Message::ExportResolutionPreset(w, h) => {
                self.export_dialog.use_custom_resolution = false;
                let prev_w = std::mem::replace(&mut self.export_dialog.width_input, w.to_string());
                self.text_undo.record_change(
                    EditableField::ExportWidth,
                    prev_w,
                    &self.export_dialog.width_input,
                );
                let prev_h = std::mem::replace(&mut self.export_dialog.height_input, h.to_string());
                self.text_undo.record_change(
                    EditableField::ExportHeight,
                    prev_h,
                    &self.export_dialog.height_input,
                );
                if !self.export_dialog.filename_manually_edited {
                    let next_name = self.export_filename_for(w, h, self.export_dialog.format);
                    let prev_name =
                        std::mem::replace(&mut self.export_dialog.filename, next_name.clone());
                    self.text_undo.record_change(
                        EditableField::ExportFilename,
                        prev_name,
                        &next_name,
                    );
                }
            }
            Message::ExportResolutionCustom => {
                self.export_dialog.use_custom_resolution = true;
                self.text_undo.set_active(EditableField::ExportWidth);
                return Task::batch([
                    operation::focus(EditableField::ExportWidth.widget_id()),
                    operation::select_all(EditableField::ExportWidth.widget_id()),
                ]);
            }
            Message::ExportWidthChanged(val) => {
                self.set_editable_field_recorded(EditableField::ExportWidth, val);
            }
            Message::ExportHeightChanged(val) => {
                self.set_editable_field_recorded(EditableField::ExportHeight, val);
            }
            Message::ExportDirectoryChanged(val) => {
                self.set_editable_field_recorded(EditableField::ExportDirectory, val);
            }
            Message::ExportBrowseDirectory => {
                let start_dir = if self.export_dialog.directory.trim().is_empty() {
                    self.prefs.resolved_export_dir()
                } else {
                    expand_tilde_path(&self.export_dialog.directory)
                };
                return Task::perform(
                    async move {
                        let mut dlg =
                            rfd::AsyncFileDialog::new().set_title("Choose Spectrogram Save Folder");
                        if start_dir.is_dir() {
                            dlg = dlg.set_directory(start_dir);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Message::ExportDirectorySelected,
                );
            }
            Message::ExportDirectorySelected(Some(dir)) => {
                self.set_editable_field_recorded(
                    EditableField::ExportDirectory,
                    dir.display().to_string(),
                );
            }
            Message::ExportDirectorySelected(None) => {}
            Message::ExportFilenameChanged(val) => {
                self.set_editable_field_recorded(EditableField::ExportFilename, val);
            }
            Message::ConfirmExportImage => {
                if self.is_exporting_image || !self.can_save_spectrogram() {
                    return Task::none();
                }
                let Ok((width, height)) = self.export_dialog.validated_dimensions() else {
                    return Task::none();
                };
                let out_path = self.export_dialog.output_path();
                let format = self.export_dialog.format;
                let title = self.display_title();
                let desc = self.display_description();
                let duration = self.meta.as_ref().map(|m| m.info.duration).unwrap_or(0.0);
                let sample_rate = self.meta.as_ref().map(|m| m.info.sample_rate).unwrap_or(0);
                let palette = self.palette;
                let urange = self.urange;
                let lrange = self.lrange;

                let target_samples = (width as i32 - LPAD as i32 - RPAD as i32).max(1) as usize;
                let reanalyze_path = if self.has_valid_file() && target_samples != self.buffer.width
                {
                    self.path.clone()
                } else {
                    None
                };
                let existing_buffer = self.buffer.clone();
                let stream = self.stream;
                let channel = self.channel;
                let window_function = self.window_function;
                let fft_bits = self.fft_bits;

                let close_task = self.close_dialog();
                self.is_exporting_image = true;
                self.status_notice =
                    Some(format!("Exporting {} ({width}×{height})...", format.name()));

                let export_task = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            let buffer = if let Some(src_path) = reanalyze_path {
                                let bands = bits_to_bands(fft_bits);
                                let mut hi_buf = SpectrogramBuffer::new(target_samples, bands);
                                let cfg = PipelineConfig {
                                    path: src_path,
                                    stream,
                                    channel,
                                    window_function,
                                    fft_bits,
                                    samples: target_samples,
                                };
                                let cancel = Arc::new(AtomicBool::new(false));
                                run_pipeline(&cfg, &cancel, |ev| {
                                    if let PipelineEvent::Columns(cols) = ev {
                                        for (col_idx, vals) in cols {
                                            hi_buf.set_column(
                                                col_idx, &vals, palette, lrange, urange,
                                            );
                                        }
                                    }
                                });
                                hi_buf
                            } else {
                                existing_buffer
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
                                description: &desc,
                            };
                            save_image(&out_path, &params, format)?;
                            Ok(out_path)
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("Image export task failed: {e}")))
                    },
                    Message::ExportImageFinished,
                );
                return Task::batch([close_task, export_task]);
            }
            Message::ExportImageFinished(Ok(saved_path)) => {
                self.is_exporting_image = false;
                self.status_notice = Some(format!("Saved image: {}", saved_path.display()));
            }
            Message::ExportImageFinished(Err(err)) => {
                self.is_exporting_image = false;
                self.status_notice = Some(err);
            }

            Message::OpenPreferences => {
                self.active_menu = ActiveMenu::None;
                if self.active_dialog == ActiveDialog::Preferences {
                    return self.close_dialog();
                }
                return self.open_dialog(ActiveDialog::Preferences);
            }
            Message::OpenAbout => {
                self.active_menu = ActiveMenu::None;
                if self.active_dialog == ActiveDialog::About {
                    return self.close_dialog();
                }
                return self.open_dialog(ActiveDialog::About);
            }
            Message::CloseDialog => {
                return self.close_dialog();
            }
            Message::OpenHelp => {
                self.active_menu = ActiveMenu::None;
                open_external_url(
                    "https://github.com/rpratama-codes/spektherum/blob/main/MANUAL.md",
                );
            }
            Message::OpenWebsite => {
                self.active_menu = ActiveMenu::None;
                open_external_url("https://github.com/rpratama-codes/spektherum");
            }
            Message::Quit => {
                self.active_menu = ActiveMenu::None;
                self.cancel_running();
                return iced::exit();
            }

            Message::ToggleHideFullPath(val) => {
                self.prefs.hide_full_path = val;
                self.prefs.save();
                self.canvas_cache.clear();
            }
            Message::ToggleShowDetailedDesc(val) => {
                self.prefs.show_detailed_description = val;
                self.prefs.save();
                self.canvas_cache.clear();
            }
            Message::PrefExportDirChanged(val) => {
                self.set_editable_field_recorded(EditableField::PrefExportDirectory, val);
            }
            Message::PrefBrowseExportDir => {
                let start_dir = self.prefs.resolved_export_dir();
                return Task::perform(
                    async move {
                        let mut dlg = rfd::AsyncFileDialog::new()
                            .set_title("Choose Default Spectrogram Folder");
                        if start_dir.is_dir() {
                            dlg = dlg.set_directory(start_dir);
                        }
                        dlg.pick_folder().await.map(|h| h.path().to_path_buf())
                    },
                    Message::PrefExportDirSelected,
                );
            }
            Message::PrefExportDirSelected(Some(dir)) => {
                self.set_editable_field_recorded(
                    EditableField::PrefExportDirectory,
                    dir.display().to_string(),
                );
            }
            Message::PrefExportDirSelected(None) => {}
            Message::PrefResetExportDir => {
                self.set_editable_field_recorded(EditableField::PrefExportDirectory, String::new());
            }
            Message::PrefExportNameTemplateChanged(val) => {
                self.set_editable_field_recorded(EditableField::PrefExportNameTemplate, val);
            }
            Message::PrefExportFormatChanged(fmt) => {
                self.prefs.export_format = fmt;
                self.prefs.save();
            }
            Message::ToggleFileInfoPanel => {
                self.active_menu = ActiveMenu::None;
                self.show_file_info = !self.show_file_info;
                if !self.show_file_info {
                    self.is_dragging_splitter = false;
                    self.is_hovering_splitter = false;
                }
            }
            Message::StartSplitterDrag => {
                self.active_menu = ActiveMenu::None;
                if self.show_file_info {
                    self.is_dragging_splitter = true;
                }
            }
            Message::SplitterMoved(cursor_y) => {
                if self.is_dragging_splitter {
                    let desired = self.window_size.height - cursor_y - SPLITTER_HEIGHT / 2.0;
                    self.info_panel_height =
                        clamp_info_panel_height(desired, self.window_size.height, MENUBAR_HEIGHT);
                }
            }
            Message::EndSplitterDrag => {
                self.is_dragging_splitter = false;
            }
            Message::SplitterHovered(hovered) => {
                self.is_hovering_splitter = hovered;
            }
            Message::ResetInfoPanelHeight => {
                self.info_panel_height = DEFAULT_INFO_PANEL_HEIGHT;
                self.is_dragging_splitter = false;
            }

            Message::MetadataTagKeyChanged(idx, key) => {
                self.set_editable_field_recorded(EditableField::MetadataKey(idx), key);
            }
            Message::MetadataTagValueChanged(idx, value) => {
                self.set_editable_field_recorded(EditableField::MetadataValue(idx), value);
            }
            Message::AddMetadataTag => {
                if self.has_valid_file() && !self.is_saving_metadata {
                    self.editable_tags.push(EditableTag {
                        key: String::new(),
                        value: String::new(),
                    });
                }
            }
            Message::AddCommonMetadataTags => {
                if self.has_valid_file() && !self.is_saving_metadata {
                    for key in ["title", "artist", "album", "date", "genre"] {
                        let exists = self
                            .editable_tags
                            .iter()
                            .any(|t| t.key.eq_ignore_ascii_case(key));
                        if !exists {
                            self.editable_tags.push(EditableTag {
                                key: key.to_string(),
                                value: String::new(),
                            });
                        }
                    }
                }
            }
            Message::RemoveMetadataTag(idx) => {
                if !self.is_saving_metadata && idx < self.editable_tags.len() {
                    self.editable_tags.remove(idx);
                    self.text_undo.remove_metadata_row(idx);
                }
            }
            Message::RevertMetadataEdits => {
                if !self.is_saving_metadata {
                    self.editable_tags = self.original_tags.clone();
                    self.text_undo.clear_metadata();
                }
            }
            Message::RequestSaveMetadata => {
                self.active_menu = ActiveMenu::None;
                if self.can_save_metadata() {
                    return self.open_dialog(ActiveDialog::ConfirmSaveMetadata);
                }
            }
            Message::ConfirmSaveMetadata => {
                let close_task = self.close_dialog();
                if !self.can_save_metadata() {
                    return close_task;
                }
                let Some(path) = self.path.clone() else {
                    return close_task;
                };
                let stream = self.stream;
                let tags: Vec<(String, String)> = self
                    .editable_tags
                    .iter()
                    .map(|t| (t.key.clone(), t.value.clone()))
                    .collect();

                self.is_saving_metadata = true;
                self.status_notice = Some("Saving metadata...".to_string());

                let save_task = Task::perform(
                    async move {
                        tokio::task::spawn_blocking(move || {
                            write_audio_metadata(&path, &tags)?;
                            Ok(Box::new(probe_audio(&path, stream)))
                        })
                        .await
                        .unwrap_or_else(|e| Err(format!("Metadata save task failed: {e}")))
                    },
                    Message::MetadataSaved,
                );
                return Task::batch([close_task, save_task]);
            }
            Message::MetadataSaved(result) => {
                self.is_saving_metadata = false;
                match result {
                    Ok(updated_info) => {
                        let filename = updated_info
                            .path
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(ToString::to_string)
                            .unwrap_or_else(|| updated_info.path.display().to_string());
                        self.sync_tags_from_info(&updated_info);
                        self.text_undo.clear_metadata();
                        if let Some(meta) = self.meta.as_mut() {
                            meta.info = *updated_info;
                        }
                        self.status_notice = Some(format!("Saved metadata: {filename}"));
                    }
                    Err(err) => {
                        self.status_notice = Some(format!("Failed to save metadata: {err}"));
                    }
                }
            }

            Message::OpenTextContextMenu(target) => {
                self.active_menu = ActiveMenu::None;
                if let TextContextTarget::EditableInput { field, .. } = &target {
                    self.text_undo.set_active(*field);
                }
                let target_window = last_cursor_window()
                    .filter(|&wid| wid == self.main_window || self.dialog_window == Some(wid))
                    .unwrap_or(self.main_window);
                self.context_menu = Some(ContextMenuState {
                    window_id: target_window,
                    position: last_cursor_position(),
                    target,
                });
            }
            Message::CloseContextMenu => {
                self.context_menu = None;
            }
            Message::CopyToClipboard(text) => {
                self.context_menu = None;
                if !text.is_empty() {
                    self.status_notice = Some("Copied to clipboard".to_string());
                    return clipboard::write(text);
                }
            }
            Message::ContextCopy(field) => {
                let cursor = self
                    .context_menu
                    .take()
                    .and_then(|c| match c.target {
                        TextContextTarget::EditableInput { cursor, .. } => Some(cursor),
                        _ => None,
                    })
                    .unwrap_or(TextCursorSnapshot::Unfocused);
                if let Some(current) = self.editable_field_mut(field).cloned() {
                    let (copied, _, _) = extract_selection_or_all(&current, cursor);
                    if !copied.is_empty() {
                        self.status_notice = Some("Copied to clipboard".to_string());
                        return clipboard::write(copied);
                    }
                }
            }
            Message::CopyAllFileInfo => {
                self.context_menu = None;
                if let Some(meta) = &self.meta {
                    let summary =
                        format_all_file_info(&meta.info, meta.stream, &self.editable_tags);
                    self.status_notice = Some("Copied file info to clipboard".to_string());
                    return clipboard::write(summary);
                }
            }
            Message::ContextUndo(field) => {
                self.context_menu = None;
                return self.apply_undo_or_redo(field, false);
            }
            Message::ContextRedo(field) => {
                self.context_menu = None;
                return self.apply_undo_or_redo(field, true);
            }
            Message::UndoRedoActiveField { redo } => {
                self.context_menu = None;
                if let Some(field) = self.text_undo.active_field() {
                    return self.apply_undo_or_redo(field, redo);
                }
            }
            Message::ContextCut(field) => {
                let cursor = self
                    .context_menu
                    .take()
                    .and_then(|c| match c.target {
                        TextContextTarget::EditableInput { cursor, .. } => Some(cursor),
                        _ => None,
                    })
                    .unwrap_or(TextCursorSnapshot::Unfocused);
                if let Some(slot) = self.editable_field_mut(field) {
                    let prev = slot.clone();
                    let (cut, start, end) = extract_selection_or_all(&prev, cursor);
                    if !cut.is_empty() {
                        let next = remove_char_range(&prev, start, end);
                        *slot = next.clone();
                        self.text_undo.record_change(field, prev, &next);
                        self.on_editable_field_mutated(field);
                        self.status_notice = Some("Cut to clipboard".to_string());
                        return Task::batch([
                            clipboard::write(cut),
                            operation::focus(field.widget_id()),
                            operation::move_cursor_to(field.widget_id(), start),
                        ]);
                    }
                }
            }
            Message::ContextRequestPaste(field) => {
                let cursor = self
                    .context_menu
                    .take()
                    .and_then(|c| match c.target {
                        TextContextTarget::EditableInput { cursor, .. } => Some(cursor),
                        _ => None,
                    })
                    .unwrap_or(TextCursorSnapshot::Unfocused);
                self.text_undo.set_active(field);
                return clipboard::read().map(move |contents| Message::ContextPasteLoaded {
                    field,
                    cursor,
                    contents,
                });
            }
            Message::ContextPasteLoaded {
                field,
                cursor,
                contents,
            } => {
                if let Some(raw) = contents {
                    let clean = sanitize_single_line_paste(&raw);
                    if !clean.is_empty()
                        && let Some(slot) = self.editable_field_mut(field)
                    {
                        let prev = slot.clone();
                        let (next, new_caret) = apply_paste_at_cursor(&prev, &clean, cursor);
                        *slot = next.clone();
                        self.text_undo.record_change(field, prev, &next);
                        self.on_editable_field_mutated(field);
                        return Task::batch([
                            operation::focus(field.widget_id()),
                            operation::move_cursor_to(field.widget_id(), new_caret),
                        ]);
                    }
                }
            }
            Message::ContextClear(field) => {
                self.context_menu = None;
                if let Some(slot) = self.editable_field_mut(field) {
                    let prev = std::mem::take(slot);
                    if !prev.is_empty() {
                        self.text_undo.record_change(field, prev, "");
                        self.on_editable_field_mutated(field);
                    }
                    return operation::focus(field.widget_id());
                }
            }
            Message::ContextSelectAll(field) => {
                self.context_menu = None;
                self.text_undo.set_active(field);
                return Task::batch([
                    operation::focus(field.widget_id()),
                    operation::select_all(field.widget_id()),
                ]);
            }

            Message::NextChannel => {
                self.active_menu = ActiveMenu::None;
                if self.channels > 1 {
                    self.channel = (self.channel + 1) % self.channels;
                    return self.start_analysis();
                }
            }
            Message::PrevChannel => {
                self.active_menu = ActiveMenu::None;
                if self.channels > 1 {
                    self.channel = (self.channel + self.channels - 1) % self.channels;
                    return self.start_analysis();
                }
            }
            Message::NextStream => {
                self.active_menu = ActiveMenu::None;
                if self.streams > 1 {
                    self.stream = (self.stream + 1) % self.streams;
                    self.channel = 0;
                    return self.start_analysis();
                }
            }
            Message::PrevStream => {
                self.active_menu = ActiveMenu::None;
                if self.streams > 1 {
                    self.stream = (self.stream + self.streams - 1) % self.streams;
                    self.channel = 0;
                    return self.start_analysis();
                }
            }
            Message::SetWindowFn(wf) => {
                self.active_menu = ActiveMenu::None;
                if self.window_function != wf {
                    self.window_function = wf;
                    return self.start_analysis();
                }
            }
            Message::NextWindowFn => {
                self.active_menu = ActiveMenu::None;
                self.window_function = self.window_function.next();
                return self.start_analysis();
            }
            Message::PrevWindowFn => {
                self.active_menu = ActiveMenu::None;
                self.window_function = self.window_function.prev();
                return self.start_analysis();
            }
            Message::SetPalette(palette) => {
                self.active_menu = ActiveMenu::None;
                if self.palette != palette {
                    self.palette = palette;
                    self.recolor_spectrogram();
                }
            }
            Message::NextPalette => {
                self.active_menu = ActiveMenu::None;
                self.palette = self.palette.next();
                self.recolor_spectrogram();
            }
            Message::PrevPalette => {
                self.active_menu = ActiveMenu::None;
                self.palette = self.palette.prev();
                self.recolor_spectrogram();
            }
            Message::IncFftBits => {
                self.active_menu = ActiveMenu::None;
                let next = (self.fft_bits + 1).min(MAX_FFT_BITS);
                if next != self.fft_bits {
                    self.fft_bits = next;
                    self.palette_handle = make_palette_handle(self.palette, self.fft_bits);
                    self.canvas_cache.clear();
                    return self.start_analysis();
                }
            }
            Message::DecFftBits => {
                self.active_menu = ActiveMenu::None;
                let next = self.fft_bits.saturating_sub(1).max(MIN_FFT_BITS);
                if next != self.fft_bits {
                    self.fft_bits = next;
                    self.palette_handle = make_palette_handle(self.palette, self.fft_bits);
                    self.canvas_cache.clear();
                    return self.start_analysis();
                }
            }
            Message::IncUpperRange => {
                self.active_menu = ActiveMenu::None;
                let next = (self.urange + 1).min(MAX_RANGE);
                if next != self.urange {
                    self.urange = next;
                    self.recolor_spectrogram();
                }
            }
            Message::DecUpperRange => {
                self.active_menu = ActiveMenu::None;
                let next = (self.urange - 1).max(self.lrange + 1);
                if next != self.urange {
                    self.urange = next;
                    self.recolor_spectrogram();
                }
            }
            Message::IncLowerRange => {
                self.active_menu = ActiveMenu::None;
                let next = (self.lrange + 1).min(self.urange - 1);
                if next != self.lrange {
                    self.lrange = next;
                    self.recolor_spectrogram();
                }
            }
            Message::DecLowerRange => {
                self.active_menu = ActiveMenu::None;
                let next = (self.lrange - 1).max(MIN_RANGE);
                if next != self.lrange {
                    self.lrange = next;
                    self.recolor_spectrogram();
                }
            }

            Message::WindowOpened(id) => {
                #[cfg(target_os = "linux")]
                if id == self.main_window && !self.wayland_dnd_started && !self.wayland_dnd_probing
                {
                    self.wayland_dnd_probing = true;
                    return window::run(id, extract_wayland_display)
                        .map(Message::WaylandDisplayReady);
                }
                #[cfg(target_os = "macos")]
                if id == self.main_window {
                    let snapshot = self.native_menu_snapshot();
                    return window::run(id, move |_| {
                        macos_menu::install(snapshot);
                    })
                    .discard();
                }
                #[cfg(not(any(target_os = "linux", target_os = "macos")))]
                let _ = id;
            }
            Message::WindowCloseRequested(id) => {
                if id == self.main_window {
                    self.cancel_running();
                    return iced::exit();
                }
                if self.dialog_window == Some(id) {
                    return self.close_dialog();
                }
                return window::close(id);
            }
            Message::WindowClosed(id) => {
                if id == self.main_window {
                    self.cancel_running();
                    return iced::exit();
                }
                if self.dialog_window == Some(id) {
                    self.dialog_window = None;
                    self.active_dialog = ActiveDialog::None;
                    if self
                        .context_menu
                        .as_ref()
                        .is_some_and(|c| c.window_id == id)
                    {
                        self.context_menu = None;
                    }
                }
            }
            #[cfg(target_os = "linux")]
            Message::WaylandDisplayReady(Some(display_ptr)) => {
                self.wayland_dnd_probing = false;
                if !self.wayland_dnd_started {
                    self.wayland_dnd_started = true;
                    let stream = iced::stream::channel(16, async move |mut sender| {
                        let (tx, mut rx) =
                            tokio::sync::mpsc::unbounded_channel::<WaylandDndEvent>();
                        std::thread::Builder::new()
                            .name("spektherum-wayland-dnd".to_string())
                            .spawn(move || {
                                run_wayland_dnd_loop(display_ptr, move |ev| {
                                    let _ = tx.send(ev);
                                });
                            })
                            .ok();

                        while let Some(ev) = rx.recv().await {
                            if sender.send(ev).await.is_err() {
                                break;
                            }
                        }
                    });
                    return Task::run(stream, Message::WaylandDnd);
                }
            }
            #[cfg(target_os = "linux")]
            Message::WaylandDisplayReady(None) => {
                // Running on X11 / XWayland — winit handles Xdnd natively.
                self.wayland_dnd_probing = false;
                self.wayland_dnd_started = true;
            }
            #[cfg(target_os = "linux")]
            Message::WaylandDnd(ev) => match ev {
                WaylandDndEvent::FileHovered => {
                    self.is_file_hovered = true;
                }
                WaylandDndEvent::FilesHoveredLeft => {
                    self.is_file_hovered = false;
                }
                WaylandDndEvent::FileDropped(path) => {
                    self.is_file_hovered = false;
                    self.active_menu = ActiveMenu::None;
                    self.context_menu = None;
                    return self.open_file(path);
                }
            },

            Message::WindowResized(id, size) => {
                if self.dialog_window == Some(id) {
                    self.dialog_size = size;
                } else if id == self.main_window {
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
            }
            Message::ResizeDebounceTick(seq) => {
                if seq == self.resize_seq && self.path.is_some() {
                    let (cw, _) = self.canvas_dimensions();
                    if cw as i32 != self.last_analyzed_width {
                        return self.start_analysis();
                    }
                }
            }
            Message::FileHovered => {
                self.is_file_hovered = true;
            }
            Message::FilesHoveredLeft => {
                self.is_file_hovered = false;
            }
            Message::FileDropped(path) => {
                self.is_file_hovered = false;
                self.active_menu = ActiveMenu::None;
                self.context_menu = None;
                return self.open_file(path);
            }
            Message::KeyPressed {
                window_id,
                key,
                modified_key,
                modifiers,
            } => {
                if self.is_file_hovered && key == Key::Named(keyboard::key::Named::Escape) {
                    self.is_file_hovered = false;
                    return Task::none();
                }
                if self.context_menu.is_some() && key == Key::Named(keyboard::key::Named::Escape) {
                    self.context_menu = None;
                    return Task::none();
                }
                let in_dialog = self.dialog_window == Some(window_id);
                if in_dialog && key == Key::Named(keyboard::key::Named::Escape) {
                    return self.close_dialog();
                }
                if !in_dialog
                    && self.active_menu != ActiveMenu::None
                    && key == Key::Named(keyboard::key::Named::Escape)
                {
                    self.active_menu = ActiveMenu::None;
                    return Task::none();
                }
                if let Some(mapped) = map_shortcut(key, modified_key, modifiers, in_dialog) {
                    self.context_menu = None;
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
                        let same_file = self
                            .meta
                            .as_ref()
                            .is_some_and(|prev| prev.info.path == meta.info.path);
                        if !same_file || !self.metadata_dirty() {
                            self.sync_tags_from_info(&meta.info);
                        }
                        self.meta = Some(*meta);
                        self.canvas_cache.clear();
                    }
                    PipelineEvent::Columns(cols) => {
                        if self.use_gpu_realtime {
                            for (col_idx, values) in cols {
                                self.buffer.set_column_values(col_idx, &values);
                            }
                        } else {
                            for (col_idx, values) in cols {
                                self.buffer.set_column(
                                    col_idx,
                                    &values,
                                    self.palette,
                                    self.lrange,
                                    self.urange,
                                );
                            }
                        }
                        let should_refresh = self
                            .last_spec_refresh
                            .is_none_or(|t| t.elapsed() >= SPEC_REFRESH_INTERVAL)
                            || (!self.use_gpu_realtime && self.spec_handle.is_none());
                        if should_refresh {
                            self.refresh_spec_handle();
                        }
                    }
                    PipelineEvent::Finished => {
                        self.is_loading = false;
                        self.cancel_flag = None;
                        self.canvas_cache.clear();
                        self.refresh_spec_handle();
                    }
                }
            }
        }

        Task::none()
    }

    pub fn subscription(&self) -> Subscription<Message> {
        let mut subs = vec![
            event::listen_with(handle_runtime_event_with_status),
            window::close_requests().map(Message::WindowCloseRequested),
            window::close_events().map(Message::WindowClosed),
        ];
        #[cfg(target_os = "macos")]
        subs.push(macos_menu::subscription());
        if self.is_dragging_splitter {
            subs.push(event::listen().filter_map(handle_splitter_drag_event));
        }
        Subscription::batch(subs)
    }

    pub fn view(&self, window_id: window::Id) -> Element<'_, Message> {
        if self.dialog_window == Some(window_id) {
            return self.view_dialog_window(window_id);
        }
        if window_id != self.main_window {
            return Space::new().into();
        }
        self.view_main_window()
    }

    fn view_dialog_window(&self, window_id: window::Id) -> Element<'_, Message> {
        let dialog_view: Element<'_, Message> = match self.active_dialog {
            ActiveDialog::Preferences => {
                let (cw, ch) = self.canvas_dimensions();
                let preview = self.export_filename_for(cw, ch, self.prefs.export_format);
                preferences_dialog(&self.prefs, preview)
            }
            ActiveDialog::About => about_dialog(&self.icon_handle),
            ActiveDialog::ConfirmSaveMetadata => {
                confirm_save_metadata_dialog(self.path.as_deref(), &self.editable_tags)
            }
            ActiveDialog::SaveSpectrogram => save_spectrogram_dialog(
                &self.export_dialog,
                self.canvas_dimensions(),
                self.can_save_spectrogram(),
                self.is_exporting_image,
            ),
            ActiveDialog::None => Space::new().into(),
        };

        if let Some(ctx_menu) = &self.context_menu
            && ctx_menu.window_id == window_id
        {
            stack![
                dialog_view,
                context_menu_overlay(ctx_menu, self.dialog_size, &self.text_undo)
            ]
            .into()
        } else {
            dialog_view
        }
    }

    fn view_main_window(&self) -> Element<'_, Message> {
        let menu_state = MenubarState {
            active_menu: self.active_menu,
            palette: self.palette,
            window_function: self.window_function,
            fft_bits: self.fft_bits,
            lrange: self.lrange,
            urange: self.urange,
            channels: self.channels,
            channel: self.channel,
            streams: self.streams,
            stream: self.stream,
            show_file_info: self.show_file_info,
            can_save_spectrogram: self.can_save_spectrogram(),
            can_save_metadata: self.can_save_metadata(),
            metadata_dirty: self.metadata_dirty(),
            is_loading: self.is_loading,
            status_notice: self.status_notice.as_deref(),
        };

        let top_bar = menubar(&menu_state);

        let title = self.display_title();
        let description = self.display_description();
        let duration = self.meta.as_ref().map(|m| m.info.duration).unwrap_or(0.0);
        let sample_rate = self.meta.as_ref().map(|m| m.info.sample_rate).unwrap_or(0);

        let spec_canvas_raw = canvas(SpectrogramCanvas {
            cache: &self.canvas_cache,
            spec_handle: self.spec_handle.as_ref(),
            gpu_active: self.use_gpu_realtime,
            palette_handle: &self.palette_handle,
            has_file: self.path.is_some(),
            title: title.clone(),
            description: description.clone(),
            duration,
            sample_rate,
            urange: self.urange,
            lrange: self.lrange,
            is_loading: self.is_loading,
        })
        .width(Length::Fill)
        .height(Length::Fill);

        let spec_layer: Element<'_, Message> = if self.use_gpu_realtime {
            let gpu_layer = shader(GpuSpectrogram {
                values: Arc::clone(&self.gpu_values),
                values_rev: self.gpu_values_rev,
                src_w: self.buffer.width as u32,
                src_h: self.buffer.height as u32,
                has_data: self.buffer.has_data,
                palette: self.palette,
                lrange: self.lrange,
                urange: self.urange,
            })
            .width(Length::Fill)
            .height(Length::Fill);
            stack![gpu_layer, spec_canvas_raw]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        } else {
            spec_canvas_raw.into()
        };

        let spec_canvas: Element<'_, Message> = if let Some(path) = &self.path {
            let file_path = path.display().to_string();
            let file_name = path
                .file_name()
                .and_then(|n| n.to_str())
                .map(ToString::to_string)
                .unwrap_or_else(|| file_path.clone());
            mouse_area(spec_layer)
                .on_right_press(Message::OpenTextContextMenu(TextContextTarget::Canvas {
                    file_path,
                    file_name,
                    stream_info: description,
                }))
                .into()
        } else {
            mouse_area(spec_layer)
                .on_double_click(Message::CanvasDoubleClicked)
                .into()
        };

        let mut main_layout = column![top_bar, spec_canvas]
            .width(Length::Fill)
            .height(Length::Fill);

        if self.show_file_info {
            main_layout = main_layout
                .push(resize_splitter(
                    self.is_hovering_splitter,
                    self.is_dragging_splitter,
                ))
                .push(file_info_panel(
                    self.path.as_deref(),
                    self.meta.as_ref(),
                    &self.editable_tags,
                    self.metadata_dirty(),
                    self.is_saving_metadata,
                    self.is_loading,
                    self.effective_info_panel_height(),
                ));
        }

        let base_view: Element<'_, Message> =
            if let Some(menu_overlay) = menu_dropdown_overlay(&menu_state) {
                stack![main_layout, menu_overlay].into()
            } else {
                main_layout.into()
            };

        let with_context: Element<'_, Message> = if let Some(ctx_menu) = &self.context_menu
            && ctx_menu.window_id == self.main_window
        {
            stack![
                base_view,
                context_menu_overlay(ctx_menu, self.window_size, &self.text_undo)
            ]
            .into()
        } else {
            base_view
        };

        if self.is_file_hovered {
            stack![with_context, drop_target_overlay()].into()
        } else {
            with_context
        }
    }
}

fn drop_target_overlay<'a>() -> Element<'a, Message> {
    let badge = container(typography::dialog_title("Drop audio file to analyze"))
        .padding([14, 26])
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.10, 0.14, 0.22, 0.92))),
            border: Border {
                color: Color::from_rgb(0.42, 0.68, 0.98),
                width: 2.0,
                radius: 8.0.into(),
            },
            ..Default::default()
        });

    container(badge)
        .width(Length::Fill)
        .height(Length::Fill)
        .center_x(Length::Fill)
        .center_y(Length::Fill)
        .style(|_theme| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.05, 0.08, 0.14, 0.45))),
            border: Border {
                color: Color::from_rgb(0.38, 0.65, 0.96),
                width: 2.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        })
        .into()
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
    use crate::core::audio::{AudioError, AudioInfo, ProbeMetadata};
    use iced::keyboard::Modifiers;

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
        let main_id = app.main_window;
        assert_eq!(
            app.title(main_id),
            "Spektherum - Acoustic Spectrum Analyser"
        );
        assert_eq!(app.theme(main_id), Theme::Dark);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.dialog_window.is_none());

        // Opening Preferences spawns a dedicated popup window with its own title bar
        let _ = app.update(Message::OpenPreferences);
        assert_eq!(app.active_dialog, ActiveDialog::Preferences);
        let pref_id = app.dialog_window.expect("preferences popup window");
        assert_ne!(pref_id, main_id);
        assert_eq!(app.title(pref_id), "Preferences - Spektherum");

        // Closing via popup window titlebar X closes only the popup window
        let _ = app.update(Message::WindowCloseRequested(pref_id));
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.dialog_window.is_none());

        // Opening About opens a dedicated popup window; CloseDialog closes it
        let _ = app.update(Message::OpenAbout);
        assert_eq!(app.active_dialog, ActiveDialog::About);
        let about_id = app.dialog_window.expect("about popup window");
        assert_eq!(app.title(about_id), "About Spektherum");
        let _ = app.update(Message::CloseDialog);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.dialog_window.is_none());
    }

    #[test]
    fn palette_and_db_range_clamping() {
        let mut app = boot_app();
        assert_eq!(app.palette, Palette::Spektherum);
        let _ = app.update(Message::NextPalette);
        assert_eq!(app.palette, Palette::Spectrum);
        let _ = app.update(Message::PrevPalette);
        assert_eq!(app.palette, Palette::Spektherum);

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
                probe: ProbeMetadata::default(),
            },
            stream: 0,
            channel: 1,
            fft_size: 2048,
            window_function: WindowFunction::Hann,
        };

        let _ = app.update(Message::PipelineUpdate(
            4,
            PipelineEvent::Metadata(Box::new(meta.clone())),
        ));
        assert!(app.meta.is_none());

        let _ = app.update(Message::PipelineUpdate(
            5,
            PipelineEvent::Metadata(Box::new(meta)),
        ));
        assert_eq!(app.streams, 2);
        assert_eq!(app.channels, 2);
        assert_eq!(app.channel, 1);

        let _ = app.update(Message::PipelineUpdate(
            5,
            PipelineEvent::Columns(vec![(0, vec![-120.0, -60.0, 0.0])]),
        ));
        assert!(app.buffer.has_data);
        if app.use_gpu_realtime {
            assert!(app.gpu_values_rev > 0);
            assert_eq!(app.gpu_values.len(), 12);
        } else {
            assert!(app.spec_handle.is_some());
        }

        // Verify CPU fallback path populates `spec_handle` cleanly when GPU is unavailable
        app.use_gpu_realtime = false;
        app.recolor_spectrogram();
        assert!(app.spec_handle.is_some());

        let _ = app.update(Message::PipelineUpdate(5, PipelineEvent::Finished));
        assert!(!app.is_loading);

        // Verify display_title respects hide_full_path (defaults to filename only)
        app.path = Some(PathBuf::from("/music/demo.flac"));
        assert_eq!(app.title(app.main_window), "Spektherum - demo.flac");
        assert_eq!(app.display_title(), "demo.flac");
        app.prefs.hide_full_path = false;
        assert_eq!(app.display_title(), "/music/demo.flac");
    }

    #[test]
    fn menubar_interactions_and_file_info_panel_toggle() {
        let mut app = boot_app();
        assert_eq!(app.active_menu, ActiveMenu::None);
        assert!(app.show_file_info);

        // Hovering does nothing while no menu is open
        let _ = app.update(Message::HoverMenu(ActiveMenu::View));
        assert_eq!(app.active_menu, ActiveMenu::None);

        // Toggle opens File menu, hover switches to View, Esc closes
        let _ = app.update(Message::ToggleMenu(ActiveMenu::File));
        assert_eq!(app.active_menu, ActiveMenu::File);
        let _ = app.update(Message::HoverMenu(ActiveMenu::View));
        assert_eq!(app.active_menu, ActiveMenu::View);

        let esc = Key::Named(keyboard::key::Named::Escape);
        let _ = app.update(Message::KeyPressed {
            window_id: app.main_window,
            key: esc.clone(),
            modified_key: esc,
            modifiers: Modifiers::empty(),
        });
        assert_eq!(app.active_menu, ActiveMenu::None);

        // Selecting palette / window directly via menu closes the menu
        let _ = app.update(Message::ToggleMenu(ActiveMenu::View));
        let _ = app.update(Message::SetPalette(Palette::Mono));
        assert_eq!(app.palette, Palette::Mono);
        assert_eq!(app.active_menu, ActiveMenu::None);

        let _ = app.update(Message::ToggleMenu(ActiveMenu::Analysis));
        let _ = app.update(Message::SetWindowFn(WindowFunction::BlackmanHarris));
        assert_eq!(app.window_function, WindowFunction::BlackmanHarris);
        assert_eq!(app.active_menu, ActiveMenu::None);

        // Toggling file info panel updates canvas height calculation
        let (_, h_with_panel) = app.canvas_dimensions();
        let _ = app.update(Message::ToggleFileInfoPanel);
        assert!(!app.show_file_info);
        let (_, h_without_panel) = app.canvas_dimensions();
        assert_eq!(
            h_without_panel - h_with_panel,
            (SPLITTER_HEIGHT + DEFAULT_INFO_PANEL_HEIGHT) as u32
        );
    }

    #[test]
    fn splitter_drag_resizes_clamps_and_resets_info_panel() {
        let mut app = boot_app();
        // Window is 800x600; dragging without StartSplitterDrag is ignored
        let _ = app.update(Message::SplitterMoved(300.0));
        assert_eq!(app.info_panel_height, DEFAULT_INFO_PANEL_HEIGHT);

        // Start drag and move cursor to y=350 => desired height = 600 - 350 - 3.5 = 246.5
        let _ = app.update(Message::StartSplitterDrag);
        assert!(app.is_dragging_splitter);
        let _ = app.update(Message::SplitterMoved(350.0));
        assert!((app.info_panel_height - 246.5).abs() < 0.01);

        // Canvas height adjusts accordingly
        let (_, canvas_h) = app.canvas_dimensions();
        assert_eq!(
            canvas_h,
            (600.0 - MENUBAR_HEIGHT - SPLITTER_HEIGHT - 246.5).round() as u32
        );

        // Dragging past bottom clamps to minimum info panel height
        let _ = app.update(Message::SplitterMoved(595.0));
        assert_eq!(
            app.info_panel_height,
            crate::ui::info_panel::MIN_INFO_PANEL_HEIGHT
        );

        // End drag stops reacting to further moves
        let _ = app.update(Message::EndSplitterDrag);
        assert!(!app.is_dragging_splitter);
        let _ = app.update(Message::SplitterMoved(250.0));
        assert_eq!(
            app.info_panel_height,
            crate::ui::info_panel::MIN_INFO_PANEL_HEIGHT
        );

        // Double-click reset restores default height
        let _ = app.update(Message::ResetInfoPanelHeight);
        assert_eq!(app.info_panel_height, DEFAULT_INFO_PANEL_HEIGHT);
    }

    #[test]
    fn file_hover_and_drop_update_state_on_x11_and_wayland() {
        let mut app = boot_app();
        assert!(!app.is_file_hovered);

        // X11-style hover/leave events
        let _ = app.update(Message::FileHovered);
        assert!(app.is_file_hovered);
        let _ = app.update(Message::FilesHoveredLeft);
        assert!(!app.is_file_hovered);

        // Wayland-style hover + drop clears hover state and reports missing file
        #[cfg(target_os = "linux")]
        {
            let _ = app.update(Message::WaylandDnd(WaylandDndEvent::FileHovered));
            assert!(app.is_file_hovered);
            let _ = app.update(Message::WaylandDnd(WaylandDndEvent::FileDropped(
                PathBuf::from("/nonexistent/wayland_drop.flac"),
            )));
            assert!(!app.is_file_hovered);
            assert!(
                app.status_notice
                    .as_deref()
                    .is_some_and(|s| s.contains("File not found"))
            );
        }
    }

    #[test]
    fn metadata_editing_confirmation_modal_and_save_results() {
        use crate::core::audio::ProbeTag;

        let mut app = boot_app();
        // Cannot open save warning dialog before loading a file
        let _ = app.update(Message::RequestSaveMetadata);
        assert_eq!(app.active_dialog, ActiveDialog::None);

        app.path = Some(PathBuf::from("/music/song.flac"));
        app.job_id = 1;
        let info = AudioInfo {
            path: PathBuf::from("/music/song.flac"),
            error: AudioError::Ok,
            audio_stream_index: 0,
            codec_name: "FLAC".to_string(),
            bit_rate: 0,
            sample_rate: 48_000,
            bits_per_sample: 24,
            streams: 1,
            channels: 2,
            duration: 12.0,
            time_base_num: 1,
            time_base_den: 48_000,
            probe: ProbeMetadata {
                tags: vec![ProbeTag {
                    key: "title".to_string(),
                    label: "Title".to_string(),
                    value: "Old Title".to_string(),
                }],
                ..ProbeMetadata::default()
            },
        };
        let meta = PipelineMeta {
            info: info.clone(),
            stream: 0,
            channel: 0,
            fft_size: 2048,
            window_function: WindowFunction::Hann,
        };

        let _ = app.update(Message::PipelineUpdate(
            1,
            PipelineEvent::Metadata(Box::new(meta)),
        ));
        assert!(!app.metadata_dirty());
        assert_eq!(app.editable_tags.len(), 1);

        // Edit existing value + add a new tag
        let _ = app.update(Message::MetadataTagValueChanged(0, "New Title".to_string()));
        let _ = app.update(Message::AddMetadataTag);
        let _ = app.update(Message::MetadataTagKeyChanged(1, "artist".to_string()));
        let _ = app.update(Message::MetadataTagValueChanged(1, "Band".to_string()));
        assert!(app.metadata_dirty());
        assert!(app.can_save_metadata());

        // RequestSaveMetadata opens the irreversible-action warning dialog
        let _ = app.update(Message::RequestSaveMetadata);
        assert_eq!(app.active_dialog, ActiveDialog::ConfirmSaveMetadata);

        // Cancel closes dialog without losing edits
        let _ = app.update(Message::CloseDialog);
        assert_eq!(app.active_dialog, ActiveDialog::None);
        assert!(app.metadata_dirty());

        // Failed save preserves edits and reports error
        app.is_saving_metadata = true;
        let _ = app.update(Message::MetadataSaved(Err("permission denied".to_string())));
        assert!(!app.is_saving_metadata);
        assert!(app.metadata_dirty());
        assert!(
            app.status_notice
                .as_deref()
                .is_some_and(|s| s.contains("permission denied"))
        );

        // Successful save clears dirty state and refreshes tags from re-probed AudioInfo
        let mut updated = info;
        updated.probe.tags = vec![
            ProbeTag {
                key: "title".to_string(),
                label: "Title".to_string(),
                value: "New Title".to_string(),
            },
            ProbeTag {
                key: "artist".to_string(),
                label: "Artist".to_string(),
                value: "Band".to_string(),
            },
        ];
        app.is_saving_metadata = true;
        let _ = app.update(Message::MetadataSaved(Ok(Box::new(updated))));
        assert!(!app.is_saving_metadata);
        assert!(!app.metadata_dirty());
        assert_eq!(app.editable_tags.len(), 2);
        assert!(
            app.status_notice
                .as_deref()
                .is_some_and(|s| s.contains("Saved metadata: song.flac"))
        );

        // Revert restores original tags after edits
        let _ = app.update(Message::RemoveMetadataTag(1));
        assert!(app.metadata_dirty());
        let _ = app.update(Message::RevertMetadataEdits);
        assert!(!app.metadata_dirty());
        assert_eq!(app.editable_tags.len(), 2);
    }

    #[test]
    fn context_menu_cut_paste_clear_and_escape_dismissal() {
        let mut app = boot_app();
        app.editable_tags = vec![EditableTag {
            key: "artist".to_string(),
            value: "Original Artist".to_string(),
        }];
        app.original_tags = app.editable_tags.clone();

        // Opening context menu closes any active top menu; Esc closes context menu first
        let _ = app.update(Message::ToggleMenu(ActiveMenu::File));
        assert_eq!(app.active_menu, ActiveMenu::File);
        let _ = app.update(Message::OpenTextContextMenu(
            TextContextTarget::EditableInput {
                field: EditableField::MetadataValue(0),
                text: "Original Artist".to_string(),
                editable: true,
                cursor: TextCursorSnapshot::Unfocused,
            },
        ));
        assert_eq!(app.active_menu, ActiveMenu::None);
        assert!(app.context_menu.is_some());

        let esc = Key::Named(keyboard::key::Named::Escape);
        let _ = app.update(Message::KeyPressed {
            window_id: app.main_window,
            key: esc.clone(),
            modified_key: esc,
            modifiers: Modifiers::empty(),
        });
        assert!(app.context_menu.is_none());

        // Cut clears the field, records undo history, and sets status notice
        let _ = app.update(Message::ContextCut(EditableField::MetadataValue(0)));
        assert_eq!(app.editable_tags[0].value, "");
        assert_eq!(app.status_notice.as_deref(), Some("Cut to clipboard"));

        // Undo restores the cut text; Redo clears it again
        let _ = app.update(Message::UndoRedoActiveField { redo: false });
        assert_eq!(app.editable_tags[0].value, "Original Artist");
        let _ = app.update(Message::UndoRedoActiveField { redo: true });
        assert_eq!(app.editable_tags[0].value, "");

        // Paste into empty field, then insert at caret, then replace selection (like Ctrl+V)
        let _ = app.update(Message::ContextPasteLoaded {
            field: EditableField::MetadataValue(0),
            cursor: TextCursorSnapshot::Unfocused,
            contents: Some("  New\nArtist  ".to_string()),
        });
        assert_eq!(app.editable_tags[0].value, "New Artist");

        let _ = app.update(Message::ContextPasteLoaded {
            field: EditableField::MetadataValue(0),
            cursor: TextCursorSnapshot::Caret(3),
            contents: Some(" Live".to_string()),
        });
        assert_eq!(app.editable_tags[0].value, "New Live Artist");

        let _ = app.update(Message::ContextPasteLoaded {
            field: EditableField::MetadataValue(0),
            cursor: TextCursorSnapshot::Selection { start: 4, end: 8 },
            contents: Some("Studio".to_string()),
        });
        assert_eq!(app.editable_tags[0].value, "New Studio Artist");

        // Undo via context menu reverts the selection paste; Redo reapplies it
        let _ = app.update(Message::ContextUndo(EditableField::MetadataValue(0)));
        assert_eq!(app.editable_tags[0].value, "New Live Artist");
        let _ = app.update(Message::ContextRedo(EditableField::MetadataValue(0)));
        assert_eq!(app.editable_tags[0].value, "New Studio Artist");

        // Clear empties field and can be undone
        let _ = app.update(Message::ContextClear(EditableField::MetadataValue(0)));
        assert_eq!(app.editable_tags[0].value, "");
        let _ = app.update(Message::ContextUndo(EditableField::MetadataValue(0)));
        assert_eq!(app.editable_tags[0].value, "New Studio Artist");
    }

    #[test]
    fn save_spectrogram_modal_applies_preferences_resolution_and_format() {
        let mut app = boot_app();

        // Disabled when no audio file is loaded
        assert!(!app.can_save_spectrogram());
        let _ = app.update(Message::SaveFileDialog);
        assert_eq!(app.active_dialog, ActiveDialog::None);

        // Disabled when loaded media file has no audio / spectrogram error
        app.path = Some(PathBuf::from("/video/silent.mp4"));
        app.meta = Some(PipelineMeta {
            info: AudioInfo {
                path: PathBuf::from("/video/silent.mp4"),
                error: AudioError::NoAudio,
                audio_stream_index: 0,
                codec_name: String::new(),
                bit_rate: 0,
                sample_rate: 0,
                bits_per_sample: 0,
                streams: 0,
                channels: 0,
                duration: 0.0,
                time_base_num: 1,
                time_base_den: 1,
                probe: ProbeMetadata::default(),
            },
            stream: 0,
            channel: 0,
            fft_size: 2048,
            window_function: WindowFunction::Hann,
        });
        assert!(!app.can_save_spectrogram());
        let _ = app.update(Message::SaveFileDialog);
        assert_eq!(app.active_dialog, ActiveDialog::None);

        // Disabled when valid audio metadata exists but no spectrogram data has been generated
        app.path = Some(PathBuf::from("/music/01 - Demo.flac"));
        app.job_id = 1;
        app.buffer = SpectrogramBuffer::new(4, 3);
        let meta = PipelineMeta {
            info: AudioInfo {
                path: PathBuf::from("/music/01 - Demo.flac"),
                error: AudioError::Ok,
                audio_stream_index: 0,
                codec_name: "FLAC".to_string(),
                bit_rate: 0,
                sample_rate: 48_000,
                bits_per_sample: 24,
                streams: 1,
                channels: 2,
                duration: 5.0,
                time_base_num: 1,
                time_base_den: 48_000,
                probe: ProbeMetadata::default(),
            },
            stream: 0,
            channel: 0,
            fft_size: 2048,
            window_function: WindowFunction::Hann,
        };
        let _ = app.update(Message::PipelineUpdate(
            1,
            PipelineEvent::Metadata(Box::new(meta)),
        ));
        assert!(!app.can_save_spectrogram());
        let _ = app.update(Message::SaveFileDialog);
        assert_eq!(app.active_dialog, ActiveDialog::None);

        // Enabled once spectrogram columns populate the buffer
        let _ = app.update(Message::PipelineUpdate(
            1,
            PipelineEvent::Columns(vec![(0, vec![-120.0, -60.0, 0.0])]),
        ));
        assert!(app.can_save_spectrogram());

        app.prefs.export_name_template = "{stem}_{width}x{height}".to_string();
        app.prefs.export_format = ExportImageFormat::Webp;

        // Open Save Spectrogram dialog -> defaults to Documents folder & preference template/format
        let _ = app.update(Message::SaveFileDialog);
        assert_eq!(app.active_dialog, ActiveDialog::SaveSpectrogram);
        assert_eq!(app.export_dialog.format, ExportImageFormat::Webp);
        assert!(!app.export_dialog.use_custom_resolution);
        assert_eq!(
            PathBuf::from(&app.export_dialog.directory),
            crate::config::default_documents_dir()
        );
        assert!(app.export_dialog.filename.starts_with("01 - Demo_"));
        assert!(app.export_dialog.filename.ends_with(".webp"));

        // Selecting Custom from dropdown marks custom mode; selecting a preset clears it
        let _ = app.update(Message::ExportResolutionCustom);
        assert!(app.export_dialog.use_custom_resolution);

        // Resolution preset updates dimensions and regenerates filename when not manually edited
        let _ = app.update(Message::ExportResolutionPreset(1920, 1080));
        assert!(!app.export_dialog.use_custom_resolution);
        assert_eq!(app.export_dialog.validated_dimensions(), Ok((1920, 1080)));
        assert_eq!(app.export_dialog.filename, "01 - Demo_1920x1080.webp");

        // Switching format updates extension cleanly
        let _ = app.update(Message::ExportFormatChanged(ExportImageFormat::Jpeg));
        assert_eq!(app.export_dialog.filename, "01 - Demo_1920x1080.jpg");

        // Manual filename edit is preserved across subsequent resolution changes
        let _ = app.update(Message::ExportFilenameChanged(
            "custom_shot.jpg".to_string(),
        ));
        let _ = app.update(Message::ExportResolutionPreset(3840, 2160));
        assert_eq!(app.export_dialog.filename, "custom_shot.jpg");

        // Invalid dimensions are caught
        let _ = app.update(Message::ExportWidthChanged("50".to_string()));
        assert!(app.export_dialog.validated_dimensions().is_err());
    }

    #[test]
    fn canvas_double_click_disabled_once_audio_is_loaded() {
        let mut app = boot_app();
        // Before any file is loaded, double-clicking spectrogram triggers file picker
        app.active_menu = ActiveMenu::None;
        let _ = app.update(Message::CanvasDoubleClicked);
        assert!(app.path.is_none());

        // Once an audio file is loaded, double-click is a no-op (does not reopen dialog)
        app.path = Some(PathBuf::from("/music/already_analyzed.flac"));
        app.active_menu = ActiveMenu::File;
        let _ = app.update(Message::CanvasDoubleClicked);
        // Active menu remains untouched because CanvasDoubleClicked short-circuits
        assert_eq!(app.active_menu, ActiveMenu::File);
    }
}
