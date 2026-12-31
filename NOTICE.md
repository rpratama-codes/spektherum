# Spektherum — Attribution & Third-Party Notices

```text
Spektherum - Acoustic Spectrum Analyser (Rust + Iced)
Copyright (C) 2026 rpratama-codes
Copyright (C) 2022-2026 Mike Wang and Spek-X contributors
Copyright (C) 2010-2013 Alexander Kojevnikov and Spek contributors

This program is free software: you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation, version 3 only.

This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
GNU General Public License for more details.

You should have received a copy of the GNU General Public License
along with this program (see LICENSE). If not, see <https://www.gnu.org/licenses/gpl-3.0.html>.
```

SPDX-License-Identifier: `GPL-3.0-only` — full license text in [LICENSE](LICENSE).

## Authors & Attribution

### Rust + Iced Rewrite

* rpratama-codes (<https://github.com/rpratama-codes/spektherum>)

### Upstream Projects

This project is a Rust rewrite derived from:

* [Spek-X](https://github.com/MikeWang000000/spek-X) — Mike Wang and contributors
* [Spek-alternative](https://github.com/withmorten/spek-alternative) — Morten and contributors
* [Spek](https://github.com/alexkay/spek) — Alexander Kojevnikov (<alexander@kojevnikov.com>) and contributors:
  * Andreas Cadhalpun
  * Colin Watson
  * Daniel Hams
  * Fabian Deutsch
  * Jonathan Gonzalez V
  * Simon Ruderich
  * Stefan Kost
  * Thibault North

### Artwork

* Application icons (`data/icons/`): Olga Vasylevska

## Third-Party Dependencies

Spektherum depends on open-source Rust crates and invokes `ffmpeg` / `ffprobe` at runtime.

### Direct Rust Dependencies

* [ab_glyph](https://github.com/alexheretic/ab-glyph) — Apache-2.0 (see [lic/ab_glyph](lic/ab_glyph))
* [clap](https://github.com/clap-rs/clap) — MIT OR Apache-2.0 (see [lic/clap](lic/clap))
* [dirs](https://github.com/soc/dirs-rs) — MIT OR Apache-2.0 (see [lic/dirs](lic/dirs))
* [futures](https://github.com/rust-lang/futures-rs) — MIT OR Apache-2.0 (see [lic/futures](lic/futures))
* [iced](https://github.com/iced-rs/iced) — MIT (see [lic/iced](lic/iced))
* [image](https://github.com/image-rs/image) — MIT OR Apache-2.0 (see [lic/image](lic/image))
* [objc2](https://github.com/madsmtm/objc2) — MIT (macOS native menu bar)
* [objc2-app-kit](https://github.com/madsmtm/objc2) — Zlib OR Apache-2.0 OR MIT (macOS native menu bar)
* [objc2-foundation](https://github.com/madsmtm/objc2) — Zlib OR Apache-2.0 OR MIT (macOS native menu bar)
* [realfft](https://github.com/HEnquist/realfft) — MIT (see [lic/realfft](lic/realfft))
* [rfd](https://github.com/PolyMeilex/rfd) — MIT (see [lic/rfd](lic/rfd))
* [serde](https://github.com/serde-rs/serde) — MIT OR Apache-2.0 (see [lic/serde](lic/serde))
* [serde_json](https://github.com/serde-rs/json) — MIT OR Apache-2.0 (see [lic/serde_json](lic/serde_json))
* [tokio](https://github.com/tokio-rs/tokio) — MIT (see [lic/tokio](lic/tokio))
* [wayland-client](https://github.com/Smithay/wayland-rs) — MIT (see [lic/wayland-client](lic/wayland-client))

### Runtime Dependencies

* [FFmpeg](https://ffmpeg.org/) (`ffmpeg` / `ffprobe`) — GNU LGPL / GNU GPL (<https://ffmpeg.org/legal.html>)

### Transitive Rust Dependencies

For the complete list of all resolved Rust crates, their SPDX licenses, and copyright notices, see [lic/THIRD_PARTY_LICENSES.md](lic/THIRD_PARTY_LICENSES.md). Regenerate after dependency updates with `make licenses`.
