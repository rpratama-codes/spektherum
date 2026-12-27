# Spektherum Architecture & Invariants Reference

## Audio & DSP Pipeline (`src/core/`)

- **Probing (`core/audio.rs`)**: `probe_audio` runs `ffprobe -v quiet -print_format json -show_format -show_streams` and selects the 0-based audio stream. Note the codec normalization rule: `aac`, `musepack8`, `wmav1`, and `wmav2` clear `bits_per_sample = 0`; any stream with `bits_per_sample > 0` clears `bit_rate = 0`.
- **Decoding (`core/audio.rs`)**: `AudioDecoder` spawns `ffmpeg` outputting interleaved `pcm_f32le` to `pipe:1` and extracts the chosen channel while keeping reads frame-aligned (`4 * channels` bytes). `Drop` kills and reaps the child process.
- **Interval pacing (`IntervalSpec`)**: Bresenham-style accumulator distributing audio frames evenly across `samples` horizontal spectrogram columns without floating-point drift.
- **FFT (`core/fft.rs`)**: `FftPlan` wraps `realfft` (`2^nbits` samples -> `(1 << (nbits - 1)) + 1` frequency bins) and computes power in dBFS: `10 * log10(|X[k]|^2 / N^2)`.
- **Windowing (`core/pipeline.rs`)**: `coss` is precomputed with `cf = 2 * PI / (n - 1)` (period `n - 1`). Multi-harmonic windows like `BlackmanHarris` MUST index `coss` modulo `n - 1` (not `n`) to preserve exact endpoint symmetry.
- **Cancellation**: `run_pipeline` accepts `cancel: &Arc<AtomicBool>` and checks it before metadata emission, per decoded chunk, and per column batch (`BATCH_SIZE = 8`).

## Rendering & Layout (`src/render/`)

- **Coordinate convention (`render/buffer.rs`)**: `SpectrogramBuffer::values` is column-major (`values[col * height + band]`, DC at `band = 0`). `rgba` is row-major top-down (`row = height - y - 1`, so Nyquist is at `row = 0` and DC is at the bottom). Unpopulated entries remain `f32::NEG_INFINITY` and render as opaque black `[0, 0, 0, 255]` during `recolor`.
- **Layout constants (`render/ruler.rs`)**: `LPAD = 60`, `TPAD = 60`, `RPAD = 92`, `BPAD = 40`, `GAP = 10`, `RULER = 10`. Spectrogram width is `canvas_width - LPAD - RPAD`; height is `canvas_height - TPAD - BPAD`.
- **Offscreen Image Export (`render/export.rs`)**: Uses `ab_glyph` with the current OS theme font (resolved via `gsettings` + `fc-match`, falling back to `DejaVuSans`, `LiberationSans`, `NotoSans`, `FreeSans`) and `image::imageops::resize(..., FilterType::Triangle)` to export PNG, JPEG, WebP, and BMP images.

## Iced UI (`src/ui/`)

- **Multi-window daemon (`ui/app.rs`, `ui/dialogs.rs`)**: Runs via `iced::daemon` with a primary window and standalone native popup windows (`Preferences`, `Save Spectrogram`, `About`, `ConfirmSaveMetadata`). Save Spectrogram is gated by `can_save_spectrogram()` (requires a valid loaded file with rendered spectrogram data) and uses a `pick_list` resolution dropdown (`Canvas`, `HD`, `Full HD`, `QHD`, `4K UHD`, `Custom`).
- **OS theme typography (`ui/typography.rs`)**: Detects the desktop UI and monospace font families (`gsettings` → GTK INI → KDE `kdeglobals` → `fc-match`), installs the OS UI font as Iced's `default_font`, and provides semantic scale helpers (`dialog_title`, `section_heading`, `panel_heading`, `group_heading`, `paragraph`, `field_label`, `caption`, `mono_text`).
- **Async pipeline bridge (`ui/app.rs`)**: Each `start_analysis` increments `job_id`, flips the previous `cancel_flag`, spawns a worker thread feeding a `tokio::sync::mpsc` channel, and bridges it into an Iced `Task::run` stream. Stale `PipelineUpdate(id, _)` messages where `id != self.job_id` are dropped.
- **Resize debouncing**: `WindowResized` increments `resize_seq` and schedules a 140ms `ResizeDebounceTick(seq)` before restarting analysis if canvas width changed.
- **Drag-and-drop (`ui/wayland_dnd.rs`)**: Native Wayland `wl_data_device` listener runs alongside X11/XWayland Xdnd; never negotiates destructive `Move` actions.
- **Range invariants**: `MIN_RANGE (-140) <= lrange < urange <= MAX_RANGE (0)` and `MIN_FFT_BITS (8) <= fft_bits <= MAX_FFT_BITS (14)`.
- **Input & Shortcuts (`ui/input.rs`, `ui/text_editing.rs`, `ui/context_menu.rs`)**:
  - Global: `Ctrl+O` (open), `Ctrl+S` (save spectrogram image), `Ctrl+Shift+S` (save metadata), `Ctrl+E` (preferences), `Ctrl+Q` (quit), `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` (per-field text undo/redo), `F1` (manual), `Shift+F1` (about), `Esc` (close active overlay/dialog).
  - Analysis (suppressed while in dialog window, text input captured, or `Alt`/`Logo` held): `c`/`C` (channel), `s`/`S` (stream), `f`/`F` (window function), `w`/`W` (FFT bits), `p`/`P` (palette), `l`/`L` (lower dB), `u`/`U` (upper dB).

## Preferences (`src/config.rs`)

- Stored in `${XDG_CONFIG_HOME:-~/.config}/spektherum/preferences` (Spek-compatible INI format).
- `[general]` keys: `language`, `hidepath` (`0`/`1`), `showdetails` (`0`/`1`), `width` (`>= 200`), `height` (`>= 200`).
- `[export]` keys: `export_dir` (blank falls back to `~/Documents`), `export_name_template`, `export_format` (`png` / `jpeg` / `webp` / `bmp`). Unknown keys and sections are preserved across round-trips.
