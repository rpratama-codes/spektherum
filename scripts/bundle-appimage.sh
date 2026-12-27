#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJ_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

ARCH="${ARCH:-$(uname -m)}"
BIN_PATH="${BIN_PATH:-${PROJ_DIR}/target/release/spektherum}"
BUILD_RELEASE="${BUILD_RELEASE:-0}"
STRIP_BINARY="${STRIP_BINARY:-1}"
OUTPUT=""

usage() {
    cat <<EOF
Usage: $(basename "$0") [OPTIONS]

Bundle Spektherum into a Linux AppImage.

Options:
  --build           Run 'cargo build --release --locked' before bundling
  --bin PATH        Path to the compiled spektherum binary (default: target/release/spektherum)
  --output PATH     Output AppImage path (default: target/appimage/Spektherum-<version>-<arch>.AppImage)
  --no-strip        Do not strip the binary copied into the AppDir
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

VERSION="$(sed -nE 's/^version[[:space:]]*=[[:space:]]*"([^"]+)"/\1/p' "${PROJ_DIR}/Cargo.toml" | head -n 1)"
if [[ -z "${VERSION}" ]]; then
    echo "Error: could not read version from ${PROJ_DIR}/Cargo.toml" >&2
    exit 1
fi

WORK_DIR="${PROJ_DIR}/target/appimage"
APPDIR="${WORK_DIR}/Spektherum.AppDir"
TOOLS_DIR="${WORK_DIR}/tools"
OUTPUT="${OUTPUT:-${WORK_DIR}/Spektherum-${VERSION}-${ARCH}.AppImage}"

if [[ "${BUILD_RELEASE}" == "1" || ! -f "${BIN_PATH}" ]]; then
    echo "==> Building release binary..."
    (cd "${PROJ_DIR}" && cargo build --release --locked)
fi

if [[ ! -x "${BIN_PATH}" ]]; then
    echo "Error: binary not found or not executable: ${BIN_PATH}" >&2
    exit 1
fi

echo "==> Preparing AppDir at ${APPDIR}..."
rm -rf "${APPDIR}"
mkdir -p \
    "${APPDIR}/usr/bin" \
    "${APPDIR}/usr/share/applications" \
    "${APPDIR}/usr/share/icons/hicolor/scalable/apps"

# Install binary
install -m 0755 "${BIN_PATH}" "${APPDIR}/usr/bin/spektherum"
if [[ "${STRIP_BINARY}" == "1" ]] && command -v strip >/dev/null 2>&1; then
    strip --strip-unneeded "${APPDIR}/usr/bin/spektherum" || strip "${APPDIR}/usr/bin/spektherum" || true
fi

# Install and validate desktop launcher
DESKTOP_SRC="${PROJ_DIR}/data/spektherum.desktop"
DESKTOP_DST="${APPDIR}/usr/share/applications/spektherum.desktop"
install -m 0644 "${DESKTOP_SRC}" "${DESKTOP_DST}"

if command -v desktop-file-validate >/dev/null 2>&1; then
    echo "==> Validating desktop entry..."
    desktop-file-validate "${DESKTOP_DST}"
fi

cp "${DESKTOP_DST}" "${APPDIR}/spektherum.desktop"

# Install hicolor icons
for size in 16x16 22x22 24x24 32x32 48x48 64x64 128x128 256x256 512x512; do
    icon_src="${PROJ_DIR}/data/icons/${size}/spektherum.png"
    if [[ -f "${icon_src}" ]]; then
        mkdir -p "${APPDIR}/usr/share/icons/hicolor/${size}/apps"
        install -m 0644 "${icon_src}" "${APPDIR}/usr/share/icons/hicolor/${size}/apps/spektherum.png"
    fi
done

SVG_ICON="${PROJ_DIR}/data/icons/scalable/spektherum.svg"
if [[ -f "${SVG_ICON}" ]]; then
    install -m 0644 "${SVG_ICON}" "${APPDIR}/usr/share/icons/hicolor/scalable/apps/spektherum.svg"
fi

# Use pre-rendered 256x256 PNG (or render from SVG as fallback) for top-level AppImage icon & .DirIcon
mkdir -p "${APPDIR}/usr/share/icons/hicolor/256x256/apps"
ICON_256="${APPDIR}/usr/share/icons/hicolor/256x256/apps/spektherum.png"

render_256_icon() {
    if [[ ! -f "${SVG_ICON}" ]]; then
        return 1
    fi
    if command -v rsvg-convert >/dev/null 2>&1; then
        rsvg-convert -w 256 -h 256 "${SVG_ICON}" -o "${ICON_256}"
    elif command -v inkscape >/dev/null 2>&1; then
        inkscape "${SVG_ICON}" --export-type=png --export-filename="${ICON_256}" -w 256 -h 256 >/dev/null 2>&1
    elif command -v magick >/dev/null 2>&1; then
        magick -background none -density 384 "${SVG_ICON}" -resize 256x256 "${ICON_256}"
    elif command -v convert >/dev/null 2>&1; then
        convert -background none -density 384 "${SVG_ICON}" -resize 256x256 "${ICON_256}"
    else
        return 1
    fi
}

if [[ -s "${ICON_256}" ]] || (render_256_icon && [[ -s "${ICON_256}" ]]); then
    cp "${ICON_256}" "${APPDIR}/spektherum.png"
else
    rm -rf "${APPDIR}/usr/share/icons/hicolor/256x256"
    cp "${PROJ_DIR}/data/icons/48x48/spektherum.png" "${APPDIR}/spektherum.png"
fi
ln -sf spektherum.png "${APPDIR}/.DirIcon"

# Optional manpage & license docs
if [[ -f "${PROJ_DIR}/man/spektherum.1" ]]; then
    mkdir -p "${APPDIR}/usr/share/man/man1"
    install -m 0644 "${PROJ_DIR}/man/spektherum.1" "${APPDIR}/usr/share/man/man1/spektherum.1"
fi
if [[ -f "${PROJ_DIR}/LICENSE" ]]; then
    mkdir -p "${APPDIR}/usr/share/doc/spektherum"
    install -m 0644 "${PROJ_DIR}/LICENSE" "${APPDIR}/usr/share/doc/spektherum/LICENSE"
fi
if [[ -f "${PROJ_DIR}/NOTICE.md" ]]; then
    mkdir -p "${APPDIR}/usr/share/doc/spektherum"
    install -m 0644 "${PROJ_DIR}/NOTICE.md" "${APPDIR}/usr/share/doc/spektherum/NOTICE.md"
fi
if [[ -d "${PROJ_DIR}/lic" ]]; then
    mkdir -p "${APPDIR}/usr/share/doc/spektherum/lic"
    cp -a "${PROJ_DIR}/lic/." "${APPDIR}/usr/share/doc/spektherum/lic/"
fi

# Create AppRun entrypoint
cat > "${APPDIR}/AppRun" <<'EOF'
#!/bin/sh
set -eu
SELF="$(readlink -f "$0")"
HERE="${SELF%/*}"
export PATH="${HERE}/usr/bin:${PATH}"
export XDG_DATA_DIRS="${HERE}/usr/share:${XDG_DATA_DIRS:-/usr/local/share:/usr/share}"
exec "${HERE}/usr/bin/spektherum" "$@"
EOF
chmod 0755 "${APPDIR}/AppRun"

# Locate or download appimagetool
find_appimagetool() {
    if [[ -n "${APPIMAGETOOL:-}" && -x "${APPIMAGETOOL}" ]]; then
        echo "${APPIMAGETOOL}"
        return 0
    fi
    if command -v appimagetool >/dev/null 2>&1; then
        command -v appimagetool
        return 0
    fi

    local cached="${TOOLS_DIR}/appimagetool-${ARCH}.AppImage"
    if [[ -x "${cached}" ]]; then
        echo "${cached}"
        return 0
    fi

    mkdir -p "${TOOLS_DIR}"
    local url="https://github.com/AppImage/appimagetool/releases/download/continuous/appimagetool-${ARCH}.AppImage"
    echo "==> Downloading appimagetool from ${url}..." >&2
    if command -v curl >/dev/null 2>&1; then
        curl -fL --retry 3 -o "${cached}.tmp" "${url}"
    elif command -v wget >/dev/null 2>&1; then
        wget -O "${cached}.tmp" "${url}"
    else
        echo "Error: neither curl nor wget is installed to download appimagetool." >&2
        exit 1
    fi
    chmod 0755 "${cached}.tmp"
    mv "${cached}.tmp" "${cached}"
    echo "${cached}"
}

APPIMAGETOOL_BIN="$(find_appimagetool)"
mkdir -p "$(dirname "${OUTPUT}")"

echo "==> Building AppImage: ${OUTPUT}"
ARCH="${ARCH}" APPIMAGE_EXTRACT_AND_RUN=1 "${APPIMAGETOOL_BIN}" "${APPDIR}" "${OUTPUT}"
chmod 0755 "${OUTPUT}"

echo "==> Done: ${OUTPUT}"
ls -lh "${OUTPUT}"
