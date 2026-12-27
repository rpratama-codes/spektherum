# Spek-X (Rust + Iced) License

Spek-X (Rust + Iced) is licensed under the **GNU General Public License v3.0 (`GPL-3.0-only`)**.
The full license text is available in [lic/GPL](lic/GPL) or on the
[GNU website](https://www.gnu.org/licenses/gpl-3.0.html).

```text
This program is free software: you can redistribute it and/or modify
it under the terms of the GNU General Public License as published by
the Free Software Foundation, version 3 only.

This program is distributed in the hope that it will be useful,
but WITHOUT ANY WARRANTY; without even the implied warranty of
MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE. See the
GNU General Public License for more details.
```

## Authors & Attribution

### Rust + Iced Rewrite

* rpratama-codes (<https://github.com/rpratama-codes/spek-rust>)

### Upstream Projects

This project is a Rust rewrite derived from:

* [Spek-X](https://github.com/MikeWang000000/spek-X) by Mike Wang and contributors
* [Spek-alternative](https://github.com/withmorten/spek-alternative) by Morten and contributors
* [Spek](https://github.com/alexkay/spek) by Alexander Kojevnikov (<alexander@kojevnikov.com>) and contributors:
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

Spek-X (Rust + Iced) depends on open-source Rust crates and invokes `ffmpeg` / `ffprobe` at runtime.

### Direct Rust Dependencies

* [ab_glyph](https://github.com/alexheretic/ab-glyph) — Apache-2.0 (see [lic/ab_glyph](lic/ab_glyph))
* [clap](https://github.com/clap-rs/clap) — MIT OR Apache-2.0 (see [lic/clap](lic/clap))
* [dirs](https://github.com/soc/dirs-rs) — MIT OR Apache-2.0 (see [lic/dirs](lic/dirs))
* [futures](https://github.com/rust-lang/futures-rs) — MIT OR Apache-2.0 (see [lic/futures](lic/futures))
* [iced](https://github.com/iced-rs/iced) — MIT (see [lic/iced](lic/iced))
* [image](https://github.com/image-rs/image) — MIT OR Apache-2.0 (see [lic/image](lic/image))
* [realfft](https://github.com/HEnquist/realfft) — MIT (see [lic/realfft](lic/realfft))
* [rfd](https://github.com/PolyMeilex/rfd) — MIT (see [lic/rfd](lic/rfd))
* [serde](https://github.com/serde-rs/serde) — MIT OR Apache-2.0 (see [lic/serde](lic/serde))
* [serde_json](https://github.com/serde-rs/json) — MIT OR Apache-2.0 (see [lic/serde_json](lic/serde_json))
* [tokio](https://github.com/tokio-rs/tokio) — MIT (see [lic/tokio](lic/tokio))

### Runtime Dependencies

* [FFmpeg](https://ffmpeg.org/) (`ffmpeg` / `ffprobe`) — GNU LGPL / GNU GPL (see [lic/GPL](lic/GPL))

### Transitive Rust Dependencies

For the complete list of all resolved Rust crates, their SPDX licenses, and copyright notices, see [lic/THIRD_PARTY_LICENSES.md](lic/THIRD_PARTY_LICENSES.md). Regenerate after dependency updates with `make licenses`.
