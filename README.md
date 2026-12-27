# Spektherum

*Spektherum* (pronounced *spek-teh-HEH-rum*, `/ˌspɛk.təˈhɛ.rəm/`, stress on the third syllable) generates a spectrogram for the input audio file. Its name is inspired by the color spectrum and the audiophile jargon used to describe tonal character and coloration—such as *bright*, *warm*, *dark*, *cold*, *colored*, and *neutral*.  

![](docs/Screenshoot.png)

It is a Rust rewrite inspired by [Spek-X](https://github.com/MikeWang000000/spek-X), originally derived from [Spek-alternative](https://github.com/withmorten/spek-alternative) and [Spek](https://github.com/alexkay/spek).

## Features

- Real-time streaming acoustic spectrogram rendering in Iced (`wgpu` / `tiny-skia`, Wayland & X11)
- Menubar (`File`, `View`, `Analysis`, `Help`) with a resizable bottom **`ffprobe` File Information** panel (draggable splitter, double-click to reset)
- Inline **metadata tag editing** with lossless `ffmpeg -c copy` saving (`Ctrl+Shift+S`) and an irreversible-save confirmation dialog
- Native multi-window popup dialogs (`Preferences`, `Save Spectrogram`, `About`, `Save Metadata Warning`) with their own OS title bars
- Automatic **OS desktop theme font** detection (GNOME, GTK, KDE, fontconfig) with semantic typography across the GUI and exported spectrogram images
- Broad audio codec support via `ffmpeg` / `ffprobe` (FLAC, WAV, MP3, AAC, ALAC, Ogg Vorbis, Opus, APE, WavPack, DTS, AC3, Musepack, WMA, etc.)
- Exact real-to-complex FFT power spectrum (`realfft`) with Hann, Hamming, and Blackman-Harris window functions
- Spectrum, SoX, and Mono color palettes with instant recoloring on palette or dB range adjustments
- Interactive hover crosshair showing time and frequency coordinates in tabular monospace
- Native Wayland (`wl_data_device`) and X11/XWayland drag-and-drop audio loading, plus double-clicking the empty spectrogram canvas to open a file (disabled once audio is loaded)
- Right-click context menus across the application, with per-field Undo/Redo (`Ctrl+Z` / `Ctrl+Y`) and `Ctrl+V`-equivalent Paste in editable fields
- **Save Spectrogram** popup (`Ctrl+S`, enabled whenever a spectrogram is available) supporting **PNG, JPEG, WebP, and BMP**, a **Resolution dropdown** (`Canvas`, `HD`, `Full HD`, `QHD`, `4K UHD`, `Custom`), configurable default folder (falling back to `~/Documents`) and filename templates, plus headless CLI PNG export (`spektherum FILE PNG [WIDTH HEIGHT]`)
- Preferences persisted in `~/.config/spektherum/preferences` (compatible with Spek INI format)

## Suggested Features

The following ideas are proposed for future releases:

### Metadata-Based Audio File Renamer & Organizer

- **Flexible naming templates**: Rename audio files using embedded metadata tags in customizable formats—such as `{artist} - {title}.{ext}`, `{title} - {artist}.{ext}` (title first), `{track} - {artist} - {title}.{ext}`, or other custom patterns.
- **Duplicate filename handling**: Configurable behavior when a destination filename already exists:
  - Append an incrementing suffix such as ` (2)`, ` (3)`, etc.
  - Replace (overwrite) the existing file
  - Skip the conflicting file
- **Missing metadata handling**: Configurable fallback when metadata tags are missing or unavailable:
  - Keep the original filename (or skip the file)
  - Fill missing fields with configurable defaults (e.g., `Unknown Artist`, `Unknown Title`, `Unknown Album`)
  - Flag the file for manual review before applying changes
- **Direct rename or copy to another folder**: Choose between renaming files directly in-place or copying them to a separate destination directory with the new filenames (preserving the originals).
- **Automatic folder organization (foldering)**: Organize files into subdirectories based on metadata such as artist, album, year, genre, or custom nested structures (e.g., `{artist}/{album}/`, `{artist}/{year} - {album}/`, or `{year}/{artist}/`).

## Prerequisites (Linux)

- Rust toolchain (`cargo` / `rustc`)
- `ffmpeg` and `ffprobe` available in `PATH`

## Build & Run

```bash
cargo build --release
./target/release/spektherum [FILE]
```

Or run directly with Cargo:

```bash
cargo run -- path/to/audio.flac
```

### Headless CLI PNG Export

```bash
cargo run -- path/to/audio.flac output.png 900 600
```

## AppImage Packaging (Linux)

Bundle an already-built `target/release/spektherum` into an AppImage:

```bash
make appimage
```

Or rebuild the release binary and bundle it in one step:

```bash
make appimage-build
# or: ./scripts/bundle-appimage.sh --build
```

The generated AppImage is written to `target/appimage/Spektherum-<version>-<arch>.AppImage` (automatically downloads `appimagetool` into `target/appimage/tools/` if not already installed).

## Keyboard Shortcuts

- `Ctrl+O`: Open audio file
- `Ctrl+S`: Save spectrogram image (PNG, JPEG, WebP, or BMP; enabled when a spectrogram is loaded)
- `Ctrl+Shift+S`: Save edited metadata tags (opens confirmation warning)
- `Ctrl+E`: Preferences
- `Ctrl+Q`: Quit
- `Ctrl+Z` / `Ctrl+Y` (`Ctrl+Shift+Z`): Undo / Redo in editable text fields
- `Esc`: Close active menu, context menu, or popup dialog
- `F1`: Open online manual
- `Shift+F1`: About dialog
- `c` / `C`: Next / previous audio channel
- `s` / `S`: Next / previous audio stream
- `f` / `F`: Next / previous DFT window function
- `w` / `W`: Increase / decrease DFT window size (`256`–`16384`)
- `p` / `P`: Next / previous color palette
- `l` / `L`: Increase / decrease lower dBFS limit
- `u` / `U`: Increase / decrease upper dBFS limit

## Project Layout

```text
src/
├── lib.rs              # Library root & shared constants/assets
├── main.rs             # Thin binary entrypoint
├── cli.rs              # CLI argument parsing & headless PNG export
├── config.rs           # INI preferences (~/.config/spektherum/preferences)
├── core/               # Audio probing/decoding, metadata writer, FFT, palettes, pipeline
├── render/             # Spectrogram buffer, ruler geometry, multi-format image exporter
└── ui/                 # Iced daemon, menubar, canvas, info panel, dialogs, typography, text editing, input, Wayland DnD
tests/
├── audio_samples.rs    # Codec probing, decoding & metadata save integration tests
├── headless_export.rs  # End-to-end headless PNG export tests
└── samples/            # Audio test fixtures
data/                   # Linux desktop launcher & hicolor icons (16x16 to 512x512 + scalable SVG)
scripts/                # AppImage bundling & license generation scripts
```

## Testing & Linting

```bash
make check
# or individually:
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked
```

## License

Licensed under the [GNU General Public License v3.0](LICENSE) (`GPL-3.0-only`).
See [NOTICE.md](NOTICE.md) and [lic/THIRD_PARTY_LICENSES.md](lic/THIRD_PARTY_LICENSES.md) for author attribution and third-party dependency licenses.
