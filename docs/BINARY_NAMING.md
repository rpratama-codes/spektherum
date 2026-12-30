# Binary & Release Artifact Naming Convention

This document specifies the naming standard for Spektherum executables, GitHub Release archives, AppImages, and checksum manifests. Automated installers (`scripts/install.sh`) and release workflows (`.github/workflows/release.yml`) depend on these exact patterns.

## Versioning & Git Tags

- Spektherum follows [Semantic Versioning](https://semver.org/) (`MAJOR.MINOR.PATCH`, with optional pre-release suffixes such as `1.0.0-rc.1`).
- The single source of truth for `<version>` is `package.version` in [`Cargo.toml`](../Cargo.toml).
- Git release tags **must** prefix the Cargo version with `v`:
  - Cargo version: `1.0.0`
  - Git tag: `v1.0.0`
- The release workflow verifies that `refs/tags/v<version>` matches `Cargo.toml` before publishing.

## Artifact Naming Patterns

| Artifact | Pattern | Case | Notes |
| --- | --- | --- | --- |
| Installed executable | `spektherum` | lowercase | Installed to `~/.local/bin/spektherum` |
| Release tarball (Linux) | `spektherum-v<version>-<os>-<arch>.tar.gz` | lowercase | Primary artifact downloaded by `scripts/install.sh` |
| AppImage (Linux) | `Spektherum-<version>-<arch>.AppImage` | TitleCase app name | Matches AppImage naming conventions (`scripts/bundle-appimage.sh`) |
| Checksum manifest | `SHA256SUMS` | UPPERCASE | SHA-256 digests for every tarball and AppImage in the release |

### Token Definitions

- **`<version>`**: SemVer string without the leading `v` (e.g., `1.0.0`, `1.2.3`, `1.1.0-rc.1`).
  - Release tarballs include an explicit `v` before `<version>` (`spektherum-v1.0.0-...`) so the filename matches the Git tag (`v1.0.0`).
  - AppImages omit the `v` (`Spektherum-1.0.0-x86_64.AppImage`) to follow standard AppImage conventions.
- **`<os>`**: Lowercase operating system name.
  - Supported value: `linux`
- **`<arch>`**: Canonical Linux `uname -m` CPU architecture name.
  - Published in GitHub Releases:
    - `x86_64` (64-bit x86 / AMD64)
    - `aarch64` (64-bit ARM / ARM64)
  - Architecture aliases normalized by `scripts/install.sh` and `scripts/bundle-release.sh`:
    - `amd64` -> `x86_64`
    - `arm64` -> `aarch64`

## Examples for Release `v1.1.0`

The GitHub Release for `v1.1.0` publishes the following assets:

```text
spektherum-v1.1.0-linux-x86_64.tar.gz
spektherum-v1.1.0-linux-aarch64.tar.gz
Spektherum-1.1.0-x86_64.AppImage
Spektherum-1.1.0-aarch64.AppImage
SHA256SUMS
```

Download URLs follow the standard GitHub Releases structure:

```text
https://github.com/rpratama-codes/spektherum/releases/download/v1.1.0/spektherum-v1.1.0-linux-x86_64.tar.gz
https://github.com/rpratama-codes/spektherum/releases/download/v1.1.0/spektherum-v1.1.0-linux-aarch64.tar.gz
https://github.com/rpratama-codes/spektherum/releases/download/v1.1.0/Spektherum-1.1.0-x86_64.AppImage
https://github.com/rpratama-codes/spektherum/releases/download/v1.1.0/Spektherum-1.1.0-aarch64.AppImage
https://github.com/rpratama-codes/spektherum/releases/download/v1.1.0/SHA256SUMS
```

## Release Tarball Layout

Each `.tar.gz` archive extracts into a single top-level directory matching the archive stem (`spektherum-v<version>-linux-<arch>/`):

```text
spektherum-v1.1.0-linux-x86_64/
├── bin/
│   └── spektherum
├── share/
│   ├── applications/
│   │   └── spektherum.desktop
│   ├── doc/
│   │   └── spektherum/
│   │       ├── LICENSE
│   │       ├── NOTICE.md
│   │       └── lic/
│   ├── icons/
│   │   └── hicolor/
│   │       ├── 16x16/apps/spektherum.png
│   │       ├── 22x22/apps/spektherum.png
│   │       ├── 24x24/apps/spektherum.png
│   │       ├── 32x32/apps/spektherum.png
│   │       ├── 48x48/apps/spektherum.png
│   │       ├── 64x64/apps/spektherum.png
│   │       ├── 128x128/apps/spektherum.png
│   │       ├── 256x256/apps/spektherum.png
│   │       ├── 512x512/apps/spektherum.png
│   │       └── scalable/apps/spektherum.svg
│   └── man/
│       └── man1/
│           └── spektherum.1
├── install.sh
└── uninstall.sh
```

## Local Installation Layout (`~/.local`)

When installed via `scripts/install.sh` (using the default `--prefix ~/.local`), files are placed according to the XDG Base Directory Specification:

| Component | Installed Path |
| --- | --- |
| Executable | `~/.local/bin/spektherum` |
| Desktop launcher | `~/.local/share/applications/spektherum.desktop` |
| Hicolor PNG icons | `~/.local/share/icons/hicolor/<size>/apps/spektherum.png` |
| Scalable SVG icon | `~/.local/share/icons/hicolor/scalable/apps/spektherum.svg` |
| Manpage | `~/.local/share/man/man1/spektherum.1` |
| License & attribution docs | `~/.local/share/doc/spektherum/` |
| User preferences (created at runtime) | `~/.config/spektherum/preferences` |

During installation, `install.sh` sets `Exec=` in `~/.local/share/applications/spektherum.desktop` to the absolute path of the installed binary (`~/.local/bin/spektherum %f`) so desktop environments launch Spektherum reliably even when `~/.local/bin` is not in the graphical session's `PATH`.

## How `install.sh` Resolves the Latest Release

By default, `scripts/install.sh` always installs the latest published GitHub Release:

1. Detects the host OS (`linux`) and canonical architecture (`x86_64` or `aarch64`).
2. Resolves the latest release tag by following the HTTP redirect of:
   `https://github.com/rpratama-codes/spektherum/releases/latest` -> `.../releases/tag/v<version>`
   (falls back to the GitHub REST API `/repos/rpratama-codes/spektherum/releases/latest` if needed).
3. Downloads `spektherum-<tag>-linux-<arch>.tar.gz` and `SHA256SUMS` from `.../releases/download/<tag>/`.
4. Verifies the archive digest against the matching entry in `SHA256SUMS`.
5. Extracts the archive and installs the binary, desktop launcher, icons, manpage, and license docs into `~/.local` (or `--prefix`).

## Manual Checksum Verification

To verify a downloaded release asset manually:

```bash
sha256sum -c SHA256SUMS --ignore-missing
```

## Rules for Future Platforms & Releases

- Do not rename existing filename templates without updating `scripts/bundle-release.sh`, `scripts/bundle-appimage.sh`, `scripts/install.sh`, and `.github/workflows/release.yml` together.
- Any newly added platform should follow `spektherum-v<version>-<os>-<arch>.<ext>` (for example, `.tar.gz` on Unix-like systems and `.zip` on Windows), using lowercase OS names (`linux`, `macos`, `windows`) and canonical architecture labels (`x86_64`, `aarch64`).
- Keep `SHA256SUMS` formatted as standard GNU `sha256sum` output (`<64-hex-sha256>  <filename>`) with filenames relative to the release root (no directory prefixes).
