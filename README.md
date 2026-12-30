# Spektherum

*Spektherum* (pronounced *spek-teh-HEH-rum*, `/ˌspɛk.təˈhɛ.rəm/`, stress on the third syllable) generates a spectrogram for the input audio file. Its name is inspired by the color spectrum and the audiophile jargon used to describe tonal character and coloration—such as *bright*, *warm*, *dark*, *cold*, *colored*, and *neutral*.  

![](docs/Screenshoot.png)

It is a Rust rewrite inspired by [Spek-X](https://github.com/MikeWang000000/spek-X), originally derived from [Spek-alternative](https://github.com/withmorten/spek-alternative) and [Spek](https://github.com/alexkay/spek).

## Features

- **Real-time acoustic spectrogram**: Streams audio spectrograms with Spektherum (default), Spectrum, SoX, and Mono color palettes, adjustable dBFS dynamic range, audio channel/stream switching, FFT window sizing, and Hann, Hamming, and Blackman-Harris window functions
- **Interactive inspection**: Hover crosshair showing live time and frequency coordinates
- **Broad audio format support**: Inspect FLAC, WAV, MP3, AAC, ALAC, Ogg Vorbis, Opus, APE, WavPack, DTS, AC3, Musepack, WMA, and other formats
- **File information & inline metadata editor**: Resizable bottom panel showing detailed audio stream and container properties, with inline lossless metadata tag editing and a confirmation warning before saving (`Ctrl+Shift+S`)
- **Spectrogram image export**: Save spectrograms as PNG, JPEG, WebP, or BMP with selectable resolution presets (`Canvas`, `HD`, `Full HD`, `QHD`, `4K UHD`, or `Custom`), configurable default save folder and filename templates in Preferences, plus headless CLI PNG export (`spektherum FILE PNG [WIDTH HEIGHT]`)
- **Desktop workflow**: Drag-and-drop audio files on Wayland and X11, double-click the empty canvas to open a file, right-click text context menus with Undo/Redo, and dedicated popup windows for dialogs
- **Native appearance & preferences**: Automatically uses your current OS desktop theme font across the UI and exported images, with preferences saved in `~/.config/spektherum/preferences` (Spek INI compatible)
- **Technical stack**: Written in Rust using the Iced GUI framework (`wgpu` / `tiny-skia`), `realfft` for exact real-to-complex FFT power spectra, and `ffmpeg` / `ffprobe` for audio decoding and lossless metadata writing

## Next Milestone

Planned features for upcoming releases:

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

- `ffmpeg` and `ffprobe` available in `PATH` (required at runtime)
- Rust toolchain (`cargo` / `rustc`, only required when building from source)

## Installation (Linux)

### Install Latest Release from GitHub (`~/.local`)

Download and install the latest GitHub Release binary, desktop launcher, hicolor icons, manpage, and license docs into `~/.local` (verifying `SHA256SUMS` automatically):

```bash
curl -fsSL https://raw.githubusercontent.com/rpratama-codes/spektherum/main/scripts/install.sh | bash
```

To install a specific release tag or custom prefix:

```bash
./scripts/install.sh --version v1.1.0
./scripts/install.sh --prefix /custom/prefix
```

### Install from a Local Release Build

If you built Spektherum from source (`cargo build --release --locked`), install directly into `~/.local`:

```bash
./scripts/install.sh --local
# Or build and install in one step:
./scripts/install.sh --build
# Equivalent Makefile targets:
make install
make install-build
```

Installed paths under `~/.local`:

- Binary: `~/.local/bin/spektherum`
- Desktop launcher: `~/.local/share/applications/spektherum.desktop`
- Icons: `~/.local/share/icons/hicolor/<size>/apps/spektherum.png` and `scalable/apps/spektherum.svg`
- Manpage: `~/.local/share/man/man1/spektherum.1`
- License & attribution docs: `~/.local/share/doc/spektherum/`

### Uninstall

Remove the installed binary, desktop launcher, icons, manpage, and docs (keeps `~/.config/spektherum` preferences by default):

```bash
./scripts/uninstall.sh
# Or via curl:
curl -fsSL https://raw.githubusercontent.com/rpratama-codes/spektherum/main/scripts/uninstall.sh | bash
```

To also remove saved user preferences (`~/.config/spektherum`):

```bash
./scripts/uninstall.sh --purge
```

See [docs/BINARY_NAMING.md](docs/BINARY_NAMING.md) for the full release binary and artifact naming specification.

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

## Release Packaging (Linux)

Bundle a versioned Linux release tarball (`target/release-dist/spektherum-v<version>-linux-<arch>.tar.gz`):

```bash
make release-tarball        # uses existing target/release/spektherum
make release-tarball-build  # builds release binary first
```

Bundle an already-built `target/release/spektherum` into an AppImage:

```bash
make appimage
```

Or rebuild the release binary and bundle it in one step:

```bash
make appimage-build
# or: ./scripts/bundle-appimage.sh --build
```

The generated AppImage is written to `target/appimage/Spektherum-<version>-<arch>.AppImage` (automatically downloads `appimagetool` into `target/appimage/tools/` if not already installed). See [docs/BINARY_NAMING.md](docs/BINARY_NAMING.md) for artifact naming conventions.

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
docs/                   # Documentation (screenshots & binary naming specification)
scripts/                # Release bundling, AppImage bundling, install/uninstall & license scripts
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
