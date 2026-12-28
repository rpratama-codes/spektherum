#!/usr/bin/env bash
set -euo pipefail

REPO="${SPEKTHERUM_REPO:-rpratama-codes/spektherum}"
PREFIX="${SPEKTHERUM_PREFIX:-${HOME}/.local}"
MODE="github"
VERSION="latest"
ARCHIVE_PATH=""
BIN_PATH=""
BUILD_RELEASE=0
VERIFY_CHECKSUM=1

ICON_SIZES=(16x16 22x22 24x24 32x32 48x48 64x64 128x128 256x256 512x512)

TMP_DIR=""
cleanup() {
    if [[ -n "${TMP_DIR}" && -d "${TMP_DIR}" ]]; then
        rm -rf "${TMP_DIR}"
    fi
}
trap cleanup EXIT

usage() {
    cat <<EOF
Usage: $(basename "${0:-install.sh}") [OPTIONS]

Install Spektherum binary, desktop launcher, hicolor icons, manpage, and license
docs into a local prefix (default: ~/.local).

By default, downloads the latest release tarball from GitHub (${REPO}),
verifies its SHA-256 checksum, and installs it.

Options:
  --local           Install from a local release build (repository target/release
                    or an extracted release tarball directory) instead of GitHub
  --build           Build with 'cargo build --release --locked' first (implies --local)
  --bin PATH        Path to compiled spektherum binary (used with --local)
  --archive PATH    Install from a local release tarball (.tar.gz)
  --version TAG     Download a specific GitHub release tag (e.g., v1.0.0) instead of latest
  --prefix DIR      Installation prefix (default: ~/.local)
  --repo OWNER/REPO GitHub repository to download from (default: ${REPO})
  --no-verify       Skip SHA-256 checksum verification when downloading from GitHub
  -h, --help        Show this help message

Examples:
  # Install latest release from GitHub into ~/.local
  curl -fsSL https://raw.githubusercontent.com/${REPO}/main/scripts/install.sh | bash

  # Install from a local release build in this repository
  ./scripts/install.sh --local

  # Build and install from source in one step
  ./scripts/install.sh --build

  # Install a specific GitHub release version
  ./scripts/install.sh --version v1.0.0
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --local)
            MODE="local"
            shift
            ;;
        --build)
            MODE="local"
            BUILD_RELEASE=1
            shift
            ;;
        --bin)
            BIN_PATH="$2"
            shift 2
            ;;
        --archive)
            MODE="archive"
            ARCHIVE_PATH="$2"
            shift 2
            ;;
        --version)
            VERSION="$2"
            shift 2
            ;;
        --prefix)
            PREFIX="$2"
            shift 2
            ;;
        --repo)
            REPO="$2"
            shift 2
            ;;
        --no-verify)
            VERIFY_CHECKSUM=0
            shift
            ;;
        -h|--help)
            usage
            exit 0
            ;;
        *)
            echo "Error: unknown option '$1'" >&2
            usage >&2
            exit 1
            ;;
    esac
done

# Strip trailing slash from prefix unless it is '/'
if [[ "${PREFIX}" != "/" ]]; then
    PREFIX="${PREFIX%/}"
fi

detect_os() {
    local os
    os="$(uname -s)"
    case "${os}" in
        Linux)
            echo "linux"
            ;;
        *)
            echo "Error: unsupported OS '${os}'. This installer supports Linux only." >&2
            exit 1
            ;;
    esac
}

detect_arch() {
    local arch
    arch="$(uname -m)"
    case "${arch}" in
        x86_64|amd64)
            echo "x86_64"
            ;;
        aarch64|arm64)
            echo "Error: prebuilt GitHub releases are currently published for Linux x86_64 only." >&2
            echo "       On aarch64/arm64, build and install from source with: ./scripts/install.sh --build" >&2
            exit 1
            ;;
        *)
            echo "Error: unsupported CPU architecture '${arch}' (supported prebuilt release arch: x86_64)." >&2
            exit 1
            ;;
    esac
}

have_downloader() {
    if command -v curl >/dev/null 2>&1; then
        echo "curl"
    elif command -v wget >/dev/null 2>&1; then
        echo "wget"
    else
        echo "Error: neither 'curl' nor 'wget' is installed. Please install one and retry." >&2
        exit 1
    fi
}

download_file() {
    local url="$1"
    local dest="$2"
    local dl
    dl="$(have_downloader)"

    if [[ "${dl}" == "curl" ]]; then
        curl -fsSL --retry 3 --retry-delay 1 -o "${dest}" "${url}"
    else
        wget -q --tries=3 -O "${dest}" "${url}"
    fi
}

resolve_latest_tag() {
    local repo="$1"
    local dl final_url tag api_json
    dl="$(have_downloader)"
    tag=""

    # Primary: follow /releases/latest redirect (avoids GitHub API rate limits)
    if [[ "${dl}" == "curl" ]]; then
        final_url="$(curl -fsSLI -o /dev/null -w '%{url_effective}' "https://github.com/${repo}/releases/latest" 2>/dev/null || true)"
        if [[ "${final_url}" == *"/releases/tag/"* ]]; then
            tag="${final_url##*/releases/tag/}"
            tag="${tag%%\?*}"
            tag="${tag%%#*}"
        fi
    else
        final_url="$(wget --max-redirect=5 --spider "https://github.com/${repo}/releases/latest" 2>&1 | sed -nE 's/^Location: ([^ ]+).*/\1/p' | tail -n 1 || true)"
        if [[ "${final_url}" == *"/releases/tag/"* ]]; then
            tag="${final_url##*/releases/tag/}"
            tag="${tag%%\?*}"
            tag="${tag%%#*}"
        fi
    fi

    # Fallback: GitHub REST API
    if [[ -z "${tag}" ]]; then
        if [[ "${dl}" == "curl" ]]; then
            api_json="$(curl -fsSL -H "Accept: application/vnd.github+json" "https://api.github.com/repos/${repo}/releases/latest" 2>/dev/null || true)"
        else
            api_json="$(wget -qO- --header="Accept: application/vnd.github+json" "https://api.github.com/repos/${repo}/releases/latest" 2>/dev/null || true)"
        fi
        tag="$(printf '%s\n' "${api_json}" | sed -nE 's/^[[:space:]]*"tag_name"[[:space:]]*:[[:space:]]*"([^"]+)".*/\1/p' | head -n 1)"
    fi

    if [[ -z "${tag}" ]]; then
        echo "Error: could not resolve the latest GitHub release for '${repo}'." >&2
        echo "       Ensure a release has been published, or install from a local build with '--local' / '--build'." >&2
        exit 1
    fi

    echo "${tag}"
}

verify_sha256() {
    local archive_file="$1"
    local sums_file="$2"
    local asset_name expected actual

    asset_name="$(basename "${archive_file}")"
    expected="$(awk -v name="${asset_name}" '$2 == name || $2 == "*" name { print $1; exit }' "${sums_file}")"
    if [[ -z "${expected}" ]]; then
        echo "Error: checksum entry for '${asset_name}' not found in SHA256SUMS." >&2
        exit 1
    fi

    if command -v sha256sum >/dev/null 2>&1; then
        actual="$(sha256sum "${archive_file}" | awk '{ print $1 }')"
    elif command -v shasum >/dev/null 2>&1; then
        actual="$(shasum -a 256 "${archive_file}" | awk '{ print $1 }')"
    else
        echo "Warning: neither 'sha256sum' nor 'shasum' found; skipping checksum verification." >&2
        return 0
    fi

    if [[ "${actual}" != "${expected}" ]]; then
        echo "Error: SHA-256 checksum mismatch for ${asset_name}!" >&2
        echo "  Expected: ${expected}" >&2
        echo "  Actual:   ${actual}" >&2
        exit 1
    fi

    echo "==> SHA-256 checksum verified (${asset_name})."
}

format_desktop_exec() {
    local bin_path="$1"
    # Quote executable path per Desktop Entry specification if it contains whitespace or special characters
    if [[ "${bin_path}" =~ [[:space:]\"\'\\\`\$\<\>\~\|\&\;\*\?\#\(\)] ]]; then
        local escaped="${bin_path//\\/\\\\}"
        escaped="${escaped//\"/\\\"}"
        escaped="${escaped//\$/\\\$}"
        escaped="${escaped//\`/\\\`}"
        printf '"%s" %%f' "${escaped}"
    else
        printf '%s %%f' "${bin_path}"
    fi
}

install_desktop_entry() {
    local src="$1"
    local dst="$2"
    local bin_dst="$3"
    local exec_val

    exec_val="$(format_desktop_exec "${bin_dst}")"
    mkdir -p "$(dirname "${dst}")"

    awk -v exec_val="${exec_val}" '
        /^Exec=/ { print "Exec=" exec_val; next }
        { print }
    ' "${src}" > "${dst}.tmp"
    install -m 0644 "${dst}.tmp" "${dst}"
    rm -f "${dst}.tmp"

    if command -v desktop-file-validate >/dev/null 2>&1; then
        desktop-file-validate "${dst}" || echo "Warning: desktop-file-validate reported issues for ${dst}" >&2
    fi
}

install_from_bundle_dir() {
    local root="$1"
    local bin_src="${root}/bin/spektherum"
    local desktop_src="${root}/share/applications/spektherum.desktop"
    local icons_src="${root}/share/icons/hicolor"
    local man_src="${root}/share/man/man1/spektherum.1"
    local doc_src="${root}/share/doc/spektherum"

    if [[ ! -f "${bin_src}" ]]; then
        echo "Error: binary not found in bundle at ${bin_src}" >&2
        exit 1
    fi

    local bin_dst="${PREFIX}/bin/spektherum"
    local app_dir="${PREFIX}/share/applications"
    local icon_root="${PREFIX}/share/icons/hicolor"

    echo "==> Installing Spektherum into ${PREFIX}..."
    mkdir -p "${PREFIX}/bin" "${app_dir}"
    install -m 0755 "${bin_src}" "${bin_dst}"

    if [[ -f "${desktop_src}" ]]; then
        install_desktop_entry "${desktop_src}" "${app_dir}/spektherum.desktop" "${bin_dst}"
    fi

    for size in "${ICON_SIZES[@]}"; do
        local png="${icons_src}/${size}/apps/spektherum.png"
        if [[ -f "${png}" ]]; then
            mkdir -p "${icon_root}/${size}/apps"
            install -m 0644 "${png}" "${icon_root}/${size}/apps/spektherum.png"
        fi
    done

    local svg="${icons_src}/scalable/apps/spektherum.svg"
    if [[ -f "${svg}" ]]; then
        mkdir -p "${icon_root}/scalable/apps"
        install -m 0644 "${svg}" "${icon_root}/scalable/apps/spektherum.svg"
    fi

    if [[ -f "${man_src}" ]]; then
        mkdir -p "${PREFIX}/share/man/man1"
        install -m 0644 "${man_src}" "${PREFIX}/share/man/man1/spektherum.1"
    fi

    if [[ -d "${doc_src}" ]]; then
        rm -rf "${PREFIX}/share/doc/spektherum"
        mkdir -p "${PREFIX}/share/doc/spektherum"
        cp -a "${doc_src}/." "${PREFIX}/share/doc/spektherum/"
    fi
}

install_from_repo_dir() {
    local proj_dir="$1"
    local bin_src="${BIN_PATH:-${proj_dir}/target/release/spektherum}"

    if [[ "${BUILD_RELEASE}" == "1" ]]; then
        echo "==> Building release binary in ${proj_dir}..."
        (cd "${proj_dir}" && cargo build --release --locked)
    fi

    if [[ ! -x "${bin_src}" ]]; then
        echo "Error: release binary not found or not executable: ${bin_src}" >&2
        echo "       Run 'cargo build --release --locked' first or pass '--build'." >&2
        exit 1
    fi

    local bin_dst="${PREFIX}/bin/spektherum"
    local app_dir="${PREFIX}/share/applications"
    local icon_root="${PREFIX}/share/icons/hicolor"

    echo "==> Installing local build into ${PREFIX}..."
    mkdir -p "${PREFIX}/bin" "${app_dir}"
    install -m 0755 "${bin_src}" "${bin_dst}"

    if [[ -f "${proj_dir}/data/spektherum.desktop" ]]; then
        install_desktop_entry "${proj_dir}/data/spektherum.desktop" "${app_dir}/spektherum.desktop" "${bin_dst}"
    fi

    for size in "${ICON_SIZES[@]}"; do
        local png="${proj_dir}/data/icons/${size}/spektherum.png"
        if [[ -f "${png}" ]]; then
            mkdir -p "${icon_root}/${size}/apps"
            install -m 0644 "${png}" "${icon_root}/${size}/apps/spektherum.png"
        fi
    done

    local svg="${proj_dir}/data/icons/scalable/spektherum.svg"
    if [[ -f "${svg}" ]]; then
        mkdir -p "${icon_root}/scalable/apps"
        install -m 0644 "${svg}" "${icon_root}/scalable/apps/spektherum.svg"
    fi

    if [[ -f "${proj_dir}/man/spektherum.1" ]]; then
        mkdir -p "${PREFIX}/share/man/man1"
        install -m 0644 "${proj_dir}/man/spektherum.1" "${PREFIX}/share/man/man1/spektherum.1"
    fi

    mkdir -p "${PREFIX}/share/doc/spektherum"
    if [[ -f "${proj_dir}/LICENSE" ]]; then
        install -m 0644 "${proj_dir}/LICENSE" "${PREFIX}/share/doc/spektherum/LICENSE"
    fi
    if [[ -f "${proj_dir}/NOTICE.md" ]]; then
        install -m 0644 "${proj_dir}/NOTICE.md" "${PREFIX}/share/doc/spektherum/NOTICE.md"
    fi
    if [[ -d "${proj_dir}/lic" ]]; then
        rm -rf "${PREFIX}/share/doc/spektherum/lic"
        mkdir -p "${PREFIX}/share/doc/spektherum/lic"
        cp -a "${proj_dir}/lic/." "${PREFIX}/share/doc/spektherum/lic/"
    fi
}

install_from_archive() {
    local archive="$1"
    if [[ ! -f "${archive}" ]]; then
        echo "Error: archive not found: ${archive}" >&2
        exit 1
    fi

    TMP_DIR="$(mktemp -d)"
    tar -xzf "${archive}" -C "${TMP_DIR}"

    local extracted_root=""
    for candidate in "${TMP_DIR}"/spektherum-* "${TMP_DIR}"; do
        if [[ -f "${candidate}/bin/spektherum" ]]; then
            extracted_root="${candidate}"
            break
        fi
    done

    if [[ -z "${extracted_root}" ]]; then
        echo "Error: could not locate 'bin/spektherum' inside archive '${archive}'." >&2
        exit 1
    fi

    install_from_bundle_dir "${extracted_root}"
}

refresh_desktop_caches() {
    if command -v update-desktop-database >/dev/null 2>&1; then
        update-desktop-database "${PREFIX}/share/applications" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1 && [[ -f "${PREFIX}/share/icons/hicolor/index.theme" ]]; then
        gtk-update-icon-cache -f -t "${PREFIX}/share/icons/hicolor" >/dev/null 2>&1 || true
    fi
}

post_install_summary() {
    local bin_dst="${PREFIX}/bin/spektherum"
    local installed_version=""
    installed_version="$("${bin_dst}" --version 2>/dev/null || true)"

    echo ""
    echo "==> Spektherum installed successfully!"
    if [[ -n "${installed_version}" ]]; then
        echo "    Version:  ${installed_version}"
    fi
    echo "    Binary:   ${bin_dst}"
    echo "    Launcher: ${PREFIX}/share/applications/spektherum.desktop"
    echo "    Icons:    ${PREFIX}/share/icons/hicolor/*/apps/spektherum.*"

    case ":${PATH}:" in
        *":${PREFIX}/bin:"*)
            ;;
        *)
            echo ""
            echo "Note: '${PREFIX}/bin' is not currently in your PATH."
            echo "      Add this line to your shell profile (~/.bashrc, ~/.zshrc, or ~/.profile):"
            echo "        export PATH=\"${PREFIX}/bin:\$PATH\""
            ;;
    esac

    local missing_deps=()
    command -v ffmpeg >/dev/null 2>&1 || missing_deps+=("ffmpeg")
    command -v ffprobe >/dev/null 2>&1 || missing_deps+=("ffprobe")
    if [[ ${#missing_deps[@]} -gt 0 ]]; then
        echo ""
        echo "Warning: runtime dependency not found in PATH: ${missing_deps[*]}"
        echo "         Install FFmpeg (which provides ffmpeg and ffprobe) to decode audio files."
    fi
}

case "${MODE}" in
    github)
        OS="$(detect_os)"
        ARCH="$(detect_arch)"

        if [[ "${VERSION}" == "latest" ]]; then
            echo "==> Checking latest Spektherum release on GitHub (${REPO})..."
            TAG="$(resolve_latest_tag "${REPO}")"
        else
            TAG="${VERSION}"
            if [[ "${TAG}" != v* ]]; then
                TAG="v${TAG}"
            fi
        fi

        ASSET="spektherum-${TAG}-${OS}-${ARCH}.tar.gz"
        BASE_URL="https://github.com/${REPO}/releases/download/${TAG}"
        ARCHIVE_URL="${BASE_URL}/${ASSET}"
        SUMS_URL="${BASE_URL}/SHA256SUMS"

        TMP_DIR="$(mktemp -d)"
        LOCAL_ARCHIVE="${TMP_DIR}/${ASSET}"

        echo "==> Downloading ${ASSET} (${TAG})..."
        download_file "${ARCHIVE_URL}" "${LOCAL_ARCHIVE}"

        if [[ "${VERIFY_CHECKSUM}" == "1" ]]; then
            LOCAL_SUMS="${TMP_DIR}/SHA256SUMS"
            echo "==> Downloading SHA256SUMS..."
            download_file "${SUMS_URL}" "${LOCAL_SUMS}"
            verify_sha256 "${LOCAL_ARCHIVE}" "${LOCAL_SUMS}"
        fi

        tar -xzf "${LOCAL_ARCHIVE}" -C "${TMP_DIR}"
        EXTRACTED_ROOT="${TMP_DIR}/spektherum-${TAG}-${OS}-${ARCH}"
        if [[ ! -f "${EXTRACTED_ROOT}/bin/spektherum" ]]; then
            for candidate in "${TMP_DIR}"/spektherum-*; do
                if [[ -f "${candidate}/bin/spektherum" ]]; then
                    EXTRACTED_ROOT="${candidate}"
                    break
                fi
            done
        fi
        install_from_bundle_dir "${EXTRACTED_ROOT}"
        ;;

    archive)
        install_from_archive "${ARCHIVE_PATH}"
        ;;

    local)
        SCRIPT_PATH="${BASH_SOURCE[0]:-}"
        BASE_DIR=""
        if [[ -n "${SCRIPT_PATH}" && -f "${SCRIPT_PATH}" ]]; then
            BASE_DIR="$(cd "$(dirname "${SCRIPT_PATH}")" && pwd)"
        else
            BASE_DIR="$(pwd)"
        fi

        if [[ -f "${BASE_DIR}/bin/spektherum" && -d "${BASE_DIR}/share" ]]; then
            install_from_bundle_dir "${BASE_DIR}"
        elif [[ -f "${BASE_DIR}/../Cargo.toml" ]]; then
            install_from_repo_dir "$(cd "${BASE_DIR}/.." && pwd)"
        elif [[ -f "${BASE_DIR}/Cargo.toml" ]]; then
            install_from_repo_dir "${BASE_DIR}"
        elif [[ -f "$(pwd)/Cargo.toml" ]]; then
            install_from_repo_dir "$(pwd)"
        else
            echo "Error: '--local' must be run from the Spektherum repository or an extracted release tarball." >&2
            exit 1
        fi
        ;;
esac

refresh_desktop_caches
post_install_summary
