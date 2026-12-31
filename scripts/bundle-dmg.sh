#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
PROJ_DIR="$(cd "${SCRIPT_DIR}/.." && pwd)"

if [[ "$(uname -s)" != "Darwin" ]]; then
    echo "Error: $(basename "$0") must be run on macOS (Darwin)." >&2
    exit 1
fi

RAW_ARCH="${ARCH:-$(uname -m)}"
BIN_PATH="${BIN_PATH:-${PROJ_DIR}/target/release/spektherum}"
BUILD_RELEASE="${BUILD_RELEASE:-0}"
STRIP_BINARY="${STRIP_BINARY:-1}"
CODESIGN_APP="${CODESIGN_APP:-1}"
OUTPUT=""

normalize_arch() {
    case "$1" in
        arm64|aarch64)
            echo "arm64"
            ;;
        x86_64|amd64)
            echo "x86_64"
            ;;
        *)
            echo "Error: unsupported architecture '$1' (supported: arm64, x86_64)" >&2
            exit 1
            ;;
    esac
}

usage() {
    cat <<EOF
Usage: $(basename "$0") [OPTIONS]

Bundle Spektherum into a macOS .app bundle and compressed .dmg disk image.

Options:
  --build           Run 'cargo build --release --locked' before bundling
  --bin PATH        Path to the compiled spektherum binary (default: target/release/spektherum)
  --arch ARCH       Target architecture label (default: host uname -m; arm64 or x86_64)
  --output PATH     Output DMG path (default: target/dmg/Spektherum-<version>-macos-<arch>.dmg)
  --no-strip        Do not strip the binary copied into the .app bundle
  --no-sign         Skip ad-hoc code signing of the .app bundle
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
        --no-sign)
            CODESIGN_APP=0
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

WORK_DIR="${PROJ_DIR}/target/dmg"
APP_BUNDLE="${WORK_DIR}/Spektherum.app"
DMG_STAGE="${WORK_DIR}/stage-${ARCH}"
ICONSET_DIR="${WORK_DIR}/Spektherum.iconset"
OUTPUT="${OUTPUT:-${WORK_DIR}/Spektherum-${VERSION}-macos-${ARCH}.dmg}"

if [[ "${BUILD_RELEASE}" == "1" || ! -f "${BIN_PATH}" ]]; then
    echo "==> Building release binary..."
    (cd "${PROJ_DIR}" && cargo build --release --locked)
fi

if [[ ! -x "${BIN_PATH}" ]]; then
    echo "Error: binary not found or not executable: ${BIN_PATH}" >&2
    exit 1
fi

echo "==> Preparing app bundle at ${APP_BUNDLE}..."
rm -rf "${APP_BUNDLE}" "${DMG_STAGE}" "${ICONSET_DIR}"
mkdir -p \
    "${APP_BUNDLE}/Contents/MacOS" \
    "${APP_BUNDLE}/Contents/Resources"

# Install binary
install -m 0755 "${BIN_PATH}" "${APP_BUNDLE}/Contents/MacOS/spektherum"
if [[ "${STRIP_BINARY}" == "1" ]] && command -v strip >/dev/null 2>&1; then
    strip -u -r "${APP_BUNDLE}/Contents/MacOS/spektherum" || strip "${APP_BUNDLE}/Contents/MacOS/spektherum" || true
fi

# Generate macOS .icns icon from hicolor PNGs
echo "==> Generating Spektherum.icns..."
mkdir -p "${ICONSET_DIR}"
cp "${PROJ_DIR}/data/icons/16x16/spektherum.png"   "${ICONSET_DIR}/icon_16x16.png"
cp "${PROJ_DIR}/data/icons/32x32/spektherum.png"   "${ICONSET_DIR}/icon_16x16@2x.png"
cp "${PROJ_DIR}/data/icons/32x32/spektherum.png"   "${ICONSET_DIR}/icon_32x32.png"
cp "${PROJ_DIR}/data/icons/64x64/spektherum.png"   "${ICONSET_DIR}/icon_32x32@2x.png"
cp "${PROJ_DIR}/data/icons/128x128/spektherum.png" "${ICONSET_DIR}/icon_128x128.png"
cp "${PROJ_DIR}/data/icons/256x256/spektherum.png" "${ICONSET_DIR}/icon_128x128@2x.png"
cp "${PROJ_DIR}/data/icons/256x256/spektherum.png" "${ICONSET_DIR}/icon_256x256.png"
cp "${PROJ_DIR}/data/icons/512x512/spektherum.png" "${ICONSET_DIR}/icon_256x256@2x.png"
cp "${PROJ_DIR}/data/icons/512x512/spektherum.png" "${ICONSET_DIR}/icon_512x512.png"

SVG_ICON="${PROJ_DIR}/data/icons/scalable/spektherum.svg"
if command -v rsvg-convert >/dev/null 2>&1 && [[ -f "${SVG_ICON}" ]]; then
    rsvg-convert -w 1024 -h 1024 "${SVG_ICON}" -o "${ICONSET_DIR}/icon_512x512@2x.png"
else
    sips -z 1024 1024 "${PROJ_DIR}/data/icons/512x512/spektherum.png" --out "${ICONSET_DIR}/icon_512x512@2x.png" >/dev/null
fi

iconutil -c icns "${ICONSET_DIR}" -o "${APP_BUNDLE}/Contents/Resources/Spektherum.icns"
rm -rf "${ICONSET_DIR}"

# Install license, attribution, and manpage docs inside Resources/doc
mkdir -p "${APP_BUNDLE}/Contents/Resources/doc"
if [[ -f "${PROJ_DIR}/LICENSE" ]]; then
    install -m 0644 "${PROJ_DIR}/LICENSE" "${APP_BUNDLE}/Contents/Resources/doc/LICENSE"
fi
if [[ -f "${PROJ_DIR}/NOTICE.md" ]]; then
    install -m 0644 "${PROJ_DIR}/NOTICE.md" "${APP_BUNDLE}/Contents/Resources/doc/NOTICE.md"
fi
if [[ -d "${PROJ_DIR}/lic" ]]; then
    mkdir -p "${APP_BUNDLE}/Contents/Resources/doc/lic"
    cp -a "${PROJ_DIR}/lic/." "${APP_BUNDLE}/Contents/Resources/doc/lic/"
fi
if [[ -f "${PROJ_DIR}/man/spektherum.1" ]]; then
    install -m 0644 "${PROJ_DIR}/man/spektherum.1" "${APP_BUNDLE}/Contents/Resources/doc/spektherum.1"
fi

# Write Info.plist
cat > "${APP_BUNDLE}/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>Spektherum</string>
    <key>CFBundleExecutable</key>
    <string>spektherum</string>
    <key>CFBundleIconFile</key>
    <string>Spektherum</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.rpratama-codes.spektherum</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Spektherum</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${VERSION}</string>
    <key>CFBundleVersion</key>
    <string>${VERSION}</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.music</string>
    <key>LSMinimumSystemVersion</key>
    <string>11.0</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSSupportsAutomaticGraphicsSwitching</key>
    <true/>
    <key>CFBundleDocumentTypes</key>
    <array>
        <dict>
            <key>CFBundleTypeName</key>
            <string>Audio File</string>
            <key>CFBundleTypeRole</key>
            <string>Viewer</string>
            <key>LSHandlerRank</key>
            <string>Alternate</string>
            <key>LSItemContentTypes</key>
            <array>
                <string>public.audio</string>
            </array>
            <key>CFBundleTypeExtensions</key>
            <array>
                <string>3gp</string>
                <string>aac</string>
                <string>ac3</string>
                <string>aif</string>
                <string>aifc</string>
                <string>aiff</string>
                <string>amr</string>
                <string>ape</string>
                <string>au</string>
                <string>dts</string>
                <string>flac</string>
                <string>m4a</string>
                <string>mka</string>
                <string>mp3</string>
                <string>mpc</string>
                <string>oga</string>
                <string>ogg</string>
                <string>opus</string>
                <string>wav</string>
                <string>wma</string>
                <string>wv</string>
            </array>
        </dict>
    </array>
</dict>
</plist>
EOF

# Ad-hoc sign the app bundle (required for Apple Silicon execution after stripping)
if [[ "${CODESIGN_APP}" == "1" ]] && command -v codesign >/dev/null 2>&1; then
    echo "==> Ad-hoc code signing ${APP_BUNDLE}..."
    codesign --force --deep --sign - "${APP_BUNDLE}"
fi

# Stage DMG contents with Applications symlink
echo "==> Staging DMG contents at ${DMG_STAGE}..."
mkdir -p "${DMG_STAGE}"
cp -a "${APP_BUNDLE}" "${DMG_STAGE}/Spektherum.app"
ln -s /Applications "${DMG_STAGE}/Applications"

mkdir -p "$(dirname "${OUTPUT}")"
rm -f "${OUTPUT}"

echo "==> Creating DMG: ${OUTPUT}"
for attempt in 1 2 3; do
    if hdiutil create \
        -volname "Spektherum ${VERSION}" \
        -srcfolder "${DMG_STAGE}" \
        -ov \
        -format UDZO \
        -imagekey zlib-level=9 \
        "${OUTPUT}"; then
        break
    fi
    if [[ "${attempt}" -eq 3 ]]; then
        echo "Error: hdiutil create failed after 3 attempts" >&2
        exit 1
    fi
    echo "==> hdiutil create failed (attempt ${attempt}/3), retrying..." >&2
    rm -f "${OUTPUT}"
    sleep 2
done

rm -rf "${DMG_STAGE}"

echo "==> Verifying DMG integrity..."
hdiutil verify "${OUTPUT}"

echo "==> Done: ${OUTPUT}"
ls -lh "${OUTPUT}"
