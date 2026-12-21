# Spek-X (Rust + Iced)

Spek-X is an acoustic spectrum analyser rewritten in **Rust** using the **[Iced](https://iced.rs)** GUI framework (initially targeting Linux).

It is a rewrite of [Spek-X](https://github.com/MikeWang000000/spek-X), originally derived from [Spek-alternative](https://github.com/withmorten/spek-alternative) and [Spek](https://github.com/alexkay/spek).

## Features

- Real-time streaming acoustic spectrogram rendering in Iced (`wgpu` / `tiny-skia`, Wayland & X11)
- Broad audio codec support via `ffmpeg` / `ffprobe` (FLAC, WAV, MP3, AAC, ALAC, Ogg Vorbis, Opus, APE, WavPack, DTS, AC3, Musepack, WMA, etc.)
- Exact real-to-complex FFT power spectrum (`realfft`) with Hann, Hamming, and Blackman-Harris window functions
- Spectrum, SoX, and Mono color palettes with instant recoloring on palette or dB range adjustments
- Interactive hover crosshair showing time and frequency coordinates
- Drag-and-drop audio files onto the window
- Export spectrogram as PNG from the GUI (`Ctrl+S`) or headlessly from the CLI (`spek FILE PNG [WIDTH HEIGHT]`)
- Preferences persisted in `~/.config/spek/preferences` (compatible with Spek INI format)

## Prerequisites (Linux)

- Rust toolchain (`cargo` / `rustc`)
- `ffmpeg` and `ffprobe` available in `PATH`

## Build & Run

```bash
cargo build --release
./target/release/spek [FILE]
```

Or run directly with Cargo:

```bash
cargo run -- path/to/audio.flac
```

### Headless CLI PNG Export

```bash
cargo run -- path/to/audio.flac output.png 900 600
```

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

## Testing

```bash
cargo test
```
