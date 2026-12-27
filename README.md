# Spektherum

Spektherum is an acoustic spectrum analyser written in **Rust** using the **[Iced](https://iced.rs)** GUI framework (targeting Linux).

It is a Rust rewrite inspired by [Spek-X](https://github.com/MikeWang000000/spek-X), originally derived from [Spek-alternative](https://github.com/withmorten/spek-alternative) and [Spek](https://github.com/alexkay/spek).

## Features

- Real-time streaming acoustic spectrogram rendering in Iced (`wgpu` / `tiny-skia`, Wayland & X11)
- Broad audio codec support via `ffmpeg` / `ffprobe` (FLAC, WAV, MP3, AAC, ALAC, Ogg Vorbis, Opus, APE, WavPack, DTS, AC3, Musepack, WMA, etc.)
- Exact real-to-complex FFT power spectrum (`realfft`) with Hann, Hamming, and Blackman-Harris window functions
- Spectrum, SoX, and Mono color palettes with instant recoloring on palette or dB range adjustments
- Interactive hover crosshair showing time and frequency coordinates
- Drag-and-drop audio files onto the window
- Export spectrogram as PNG from the GUI (`Ctrl+S`) or headlessly from the CLI (`spektherum FILE PNG [WIDTH HEIGHT]`)
- Preferences persisted in `~/.config/spektherum/preferences` (compatible with Spek INI format)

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
- `Ctrl+S`: Save spectrogram as PNG
- `Ctrl+E`: Preferences
- `Ctrl+Q`: Quit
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
├── core/               # Audio probing/decoding, FFT, palettes, analysis pipeline
├── render/             # Spectrogram buffer, ruler geometry, offscreen PNG renderer
└── ui/                 # Iced application, canvas, toolbar/statusbar, modals, shortcuts
tests/
├── audio_samples.rs    # Codec probing & decoding integration tests
├── headless_export.rs  # End-to-end headless PNG export tests
└── samples/            # Audio test fixtures
data/                   # Linux desktop launcher & hicolor icons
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
