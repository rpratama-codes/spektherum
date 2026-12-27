---
name: spektherum-dev
description: >-
  Development, testing, AppImage packaging, and license maintenance runbook for
  this Rust + Iced Spektherum acoustic spectrum analyser repository. Use this skill
  when modifying Rust source code, adding tests, running CI checks, bundling the
  Linux AppImage, or updating Cargo dependencies and licenses in this project.
---

# Spektherum (Rust + Iced) Development Skill

## Prerequisites

- Rust stable toolchain (`rustc`, `cargo`, `rustfmt`, `clippy`)
- `ffmpeg` and `ffprobe` in `PATH` (required at runtime and by `tests/audio_samples.rs` / `tests/headless_export.rs`)
- System sans-serif fonts (e.g. `fonts-dejavu-core`) for offscreen PNG label rendering
- `desktop-file-validate` and `inkscape` / `rsvg-convert` / `magick` (optional, used by AppImage packaging)

## Repository & Module Boundaries

Preserve the Rust 2024 library + binary layout (`foo.rs` + `foo/`, no `mod.rs`):

- `src/lib.rs`: Crate root and single-source constants (`PACKAGE_NAME`, `PACKAGE_VERSION`, `ICON_PNG`).
- `src/main.rs`: Thin entrypoint — parses CLI flags and dispatches to `cli::run_headless_png` or `ui::run`.
- `src/core/`: Pure audio/DSP domain (`audio`, `fft`, `palette`, `pipeline`). **Never import `iced` or UI crates here.**
- `src/render/`: Offscreen spectrogram buffer (`buffer`), axis geometry (`ruler`), and multi-format image exporter (`export`). Depends only on `core::palette`.
- `src/config.rs`: INI preferences (`~/.config/spektherum/preferences`) and spectrogram export folder/naming defaults.
- `src/cli.rs`: `clap` arguments and headless PNG export.
- `src/ui/`: Multi-window Iced GUI (`app`, `canvas`, `context_menu`, `dialogs`, `info_panel`, `input`, `menubar`, `message`, `text_editing`, `typography`, `wayland_dnd`).
- `tests/`: Integration tests (`audio_samples.rs`, `headless_export.rs`) using fixtures in `tests/samples/`.
- `data/`: Linux desktop launcher (`spektherum.desktop`) and hicolor icons (`icons/`).
- `scripts/`: `bundle-appimage.sh` and `generate-licenses.py`.

For DSP invariants, canvas geometry, and state-management details, read
[references/architecture.md](./references/architecture.md).

## Standard Verification Workflow

Before finishing any code change, run the full check pipeline (matching `.github/workflows/ci.yml`):

```bash
cargo fmt --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked -- --show-output
```

Or via `make`:

```bash
make check
```

### Testing Rules

- Keep unit tests fast and deterministic inside each module (`#[cfg(test)] mod tests`).
- **Never call `Preferences::save()` in tests** — it writes to the user's real `~/.config/spektherum/preferences`. Test `Preferences::parse_ini` / `to_ini` in memory instead.
- Put tests that invoke `ffprobe`/`ffmpeg` on fixtures in `tests/` integration tests.
- When testing Iced `SpektherumApp` logic, construct `SpektherumApp::boot(...)` with `initial_file: None` and drive pure `update(Message::...)` transitions without requiring a display server.

## AppImage Packaging Workflow

1. Bundle using an existing `target/release/spektherum`:
   ```bash
   make appimage
   ```
2. Or rebuild the release binary (`cargo build --release --locked`) and bundle in one step:
   ```bash
   make appimage-build
   ```
   Output: `target/appimage/Spektherum-<version>-<arch>.AppImage`.
   `scripts/bundle-appimage.sh` validates `data/spektherum.desktop`, installs hicolor icons (`16x16` through `512x512` + `scalable/spektherum.svg`) using the pre-rendered `256x256` PNG for the top-level AppImage icon / `.DirIcon`, bundles `LICENSE`, `NOTICE.md`, `lic/`, and `man/spektherum.1`, and auto-caches `appimagetool` under `target/appimage/tools/`.
3. Verify the built AppImage:
   ```bash
   ./target/appimage/Spektherum-*-x86_64.AppImage --version
   ./target/appimage/Spektherum-*-x86_64.AppImage tests/samples/2ch-48000Hz-16bps.flac /tmp/spektherum-smoke.png 800 500
   file /tmp/spektherum-smoke.png && rm -f /tmp/spektherum-smoke.png
   ```

## Dependency & License Maintenance

Whenever `Cargo.toml` or `Cargo.lock` changes:

1. Regenerate per-library license files in `lic/<crate>` and the full transitive manifest in `lic/THIRD_PARTY_LICENSES.md`:
   ```bash
   make licenses
   ```
2. Update the direct dependency list in `NOTICE.md` if crates were added or removed.
3. **Never modify `LICENSE`**: keep root `LICENSE` as the exact verbatim GNU GPLv3 text so GitHub's Licensee detector continues to recognize `GPL-3.0`. Put all author attribution and third-party notices in `NOTICE.md`.
