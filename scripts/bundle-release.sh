#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJ_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

RAW_ARCH="${ARCH:-$(uname -m)}"
BIN_PATH="${BIN_PATH:-${PROJ_DIR}/target/release/spektherum}"
BUILD_RELEASE="${BUILD_RELEASE:-0}"
STRIP_BINARY="${STRIP_BINARY:-1}"
OUTPUT=""

normalize_arch() {
    case "$1" in
        x86_64|amd64)
            echo "x86_64"
            ;;
        aarch64|arm64)
            echo "aarch64"
            ;;
        *)
            echo "Error: unsupported architecture '$1' (supported: x86_64, aarch64)" >&2
            exit 1
            ;;
    esac
}

usage() {
    cat <<EOF
Usage: $(basename "$0") [OPTIONS]

Bundle Spektherum into a versioned Linux release tarball (.tar.gz).

Options:
  --build           Run 'cargo build --release --locked' before bundling
  --bin PATH        Path to the compiled spektherum binary (default: target/release/spektherum)
  --arch ARCH       Target architecture label (default: host uname -m; x86_64 or aarch64)
  --output PATH     Output tarball path (default: target/release-dist/spektherum-v<version>-linux-<arch>.tar.gz)
  --no-strip        Do not strip the binary copied into the tarball
  -h, --help        Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --build)
            BUILD_RELEASE=1
            shift
            ;;
        --bin)
            BIN_PATH="$2"
            shift 2
            ;;
        --arch)
            RAW_ARCH="$2"
            shift 2
            ;;
        --output)
            OUTPUT="$2"
            shift 2
            ;;
        --no-strip)
            STRIP_BINARY=0
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Unknown option: $1" >&2
            usage >&2
            exit 1
            ;;
    esac
done

ARCH="$(normalize_arch "${RAW_ARCH}")"

VERSION="$(sed -nE 's/^version[[:space:]]*=[[:space:]]*"([^"]+)"/\1/p' "${PROJ_DIR}/Cargo.toml" | head -n 1)"
if [[ -z "${VERSION}" ]]; then
    echo "Error: could not read version from ${PROJ_DIR}/Cargo.toml" >&2
    exit 1
fi

DIST_DIR="${PROJ_DIR}/target/release-dist"
ARCHIVE_ROOT="spektherum-v${VERSION}-linux-${ARCH}"
STAGE_PARENT="${DIST_DIR}/stage-${ARCH}"
STAGE_DIR="${STAGE_PARENT}/${ARCHIVE_ROOT}"
OUTPUT="${OUTPUT:-${DIST_DIR}/${ARCHIVE_ROOT}.tar.gz}"

if [[ "${BUILD_RELEASE}" == "1" || ! -f "${BIN_PATH}" ]]; then
    echo "==> Building release binary..."
    (cd "${PROJ_DIR}" && cargo build --release --locked)
fi

if [[ ! -x "${BIN_PATH}" ]]; then
    echo "Error: binary not found or not executable: ${BIN_PATH}" >&2
    exit 1
fi

echo "==> Staging release archive at ${STAGE_DIR}..."
rm -rf "${STAGE_PARENT}"
mkdir -p \
    "${STAGE_DIR}/bin" \
    "${STAGE_DIR}/share/applications" \
    "${STAGE_DIR}/share/icons/hicolor/scalable/apps"

# Install binary
install -m 0755 "${BIN_PATH}" "${STAGE_DIR}/bin/spektherum"
if [[ "${STRIP_BINARY}" == "1" ]] && command -v strip >/dev/null 2>&1; then
    strip --strip-unneeded "${STAGE_DIR}/bin/spektherum" || strip "${STAGE_DIR}/bin/spektherum" || true
fi

# Install and validate desktop launcher
DESKTOP_SRC="${PROJ_DIR}/data/spektherum.desktop"
DESKTOP_DST="${STAGE_DIR}/share/applications/spektherum.desktop"
install -m 0644 "${DESKTOP_SRC}" "${DESKTOP_DST}"

if command -v desktop-file-validate >/dev/null 2>&1; then
    echo "==> Validating desktop entry..."
    desktop-file-validate "${DESKTOP_DST}"
fi

# Install hicolor PNG icons
for size in 16x16 22x22 24x24 32x32 48x48 64x64 128x128 256x256 512x512; do
    icon_src="${PROJ_DIR}/data/icons/${size}/spektherum.png"
    if [[ -f "${icon_src}" ]]; then
        mkdir -p "${STAGE_DIR}/share/icons/hicolor/${size}/apps"
        install -m 0644 "${icon_src}" "${STAGE_DIR}/share/icons/hicolor/${size}/apps/spektherum.png"
    fi
done

# Install scalable SVG icon
SVG_ICON="${PROJ_DIR}/data/icons/scalable/spektherum.svg"
if [[ -f "${SVG_ICON}" ]]; then
    install -m 0644 "${SVG_ICON}" "${STAGE_DIR}/share/icons/hicolor/scalable/apps/spektherum.svg"
fi

# Install manpage
if [[ -f "${PROJ_DIR}/man/spektherum.1" ]]; then
    mkdir -p "${STAGE_DIR}/share/man/man1"
    install -m 0644 "${PROJ_DIR}/man/spektherum.1" "${STAGE_DIR}/share/man/man1/spektherum.1"
fi

# Install license & attribution docs
if [[ -f "${PROJ_DIR}/LICENSE" ]]; then
    mkdir -p "${STAGE_DIR}/share/doc/spektherum"
    install -m 0644 "${PROJ_DIR}/LICENSE" "${STAGE_DIR}/share/doc/spektherum/LICENSE"
fi
if [[ -f "${PROJ_DIR}/NOTICE.md" ]]; then
    mkdir -p "${STAGE_DIR}/share/doc/spektherum"
    install -m 0644 "${PROJ_DIR}/NOTICE.md" "${STAGE_DIR}/share/doc/spektherum/NOTICE.md"
fi
if [[ -d "${PROJ_DIR}/lic" ]]; then
    mkdir -p "${STAGE_DIR}/share/doc/spektherum/lic"
    cp -a "${PROJ_DIR}/lic/." "${STAGE_DIR}/share/doc/spektherum/lic/"
fi

# Include installer & uninstaller scripts inside the tarball for manual extraction installs
if [[ -f "${SCRIPT_DIR}/install.sh" ]]; then
    install -m 0755 "${SCRIPT_DIR}/install.sh" "${STAGE_DIR}/install.sh"
fi
if [[ -f "${SCRIPT_DIR}/uninstall.sh" ]]; then
    install -m 0755 "${SCRIPT_DIR}/uninstall.sh" "${STAGE_DIR}/uninstall.sh"
fi

mkdir -p "$(dirname "${OUTPUT}")"
echo "==> Creating tarball: ${OUTPUT}"
tar -czf "${OUTPUT}" -C "${STAGE_PARENT}" "${ARCHIVE_ROOT}"
rm -rf "${STAGE_PARENT}"

echo "==> Done: ${OUTPUT}"
ls -lh "${OUTPUT}"
