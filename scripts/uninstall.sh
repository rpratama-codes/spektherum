#!/usr/bin/env bash
set -euo pipefail

PREFIX="${SPEKTHERUM_PREFIX:-${HOME}/.local}"
CONFIG_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/spektherum"
PURGE=0
DRY_RUN=0

ICON_SIZES=(16x16 22x22 24x24 32x32 48x48 64x64 128x128 256x256 512x512)

usage() {
    cat <<EOF
Usage: $(basename "${0:-uninstall.sh}") [OPTIONS]

Uninstall Spektherum binary, desktop launcher, hicolor icons, manpage, and
license docs from a local prefix (default: ~/.local).

User preferences (~/.config/spektherum) are preserved by default.

Options:
  --prefix DIR   Installation prefix to uninstall from (default: ~/.local)
  --purge        Also remove user preferences directory (${CONFIG_DIR})
  --dry-run      Show files and directories that would be removed without deleting them
  -h, --help     Show this help message
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --prefix)
            PREFIX="$2"
            shift 2
            ;;
        --purge)
            PURGE=1
            shift
            ;;
        --dry-run)
            DRY_RUN=1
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

if [[ "${PREFIX}" != "/" ]]; then
    PREFIX="${PREFIX%/}"
fi

REMOVED_COUNT=0

remove_file() {
    local target="$1"
    if [[ -e "${target}" || -L "${target}" ]]; then
        if [[ "${DRY_RUN}" == "1" ]]; then
            echo "[dry-run] Would remove file: ${target}"
        else
            rm -f "${target}"
            echo "Removed: ${target}"
        fi
        REMOVED_COUNT=$((REMOVED_COUNT + 1))
    fi
}

remove_dir() {
    local target="$1"
    if [[ -d "${target}" ]]; then
        if [[ "${DRY_RUN}" == "1" ]]; then
            echo "[dry-run] Would remove directory: ${target}"
        else
            rm -rf "${target}"
            echo "Removed: ${target}"
        fi
        REMOVED_COUNT=$((REMOVED_COUNT + 1))
    fi
}

echo "==> Uninstalling Spektherum from ${PREFIX}..."

remove_file "${PREFIX}/bin/spektherum"
remove_file "${PREFIX}/share/applications/spektherum.desktop"

for size in "${ICON_SIZES[@]}"; do
    remove_file "${PREFIX}/share/icons/hicolor/${size}/apps/spektherum.png"
done
remove_file "${PREFIX}/share/icons/hicolor/scalable/apps/spektherum.svg"

remove_file "${PREFIX}/share/man/man1/spektherum.1"
remove_dir "${PREFIX}/share/doc/spektherum"

if [[ "${PURGE}" == "1" ]]; then
    remove_dir "${CONFIG_DIR}"
fi

if [[ "${DRY_RUN}" == "0" ]]; then
    if command -v update-desktop-database >/dev/null 2>&1 && [[ -d "${PREFIX}/share/applications" ]]; then
        update-desktop-database "${PREFIX}/share/applications" >/dev/null 2>&1 || true
    fi
    if command -v gtk-update-icon-cache >/dev/null 2>&1 && [[ -f "${PREFIX}/share/icons/hicolor/index.theme" ]]; then
        gtk-update-icon-cache -f -t "${PREFIX}/share/icons/hicolor" >/dev/null 2>&1 || true
    fi
fi

echo ""
if [[ "${REMOVED_COUNT}" -eq 0 ]]; then
    echo "==> No Spektherum files found under ${PREFIX}."
elif [[ "${DRY_RUN}" == "1" ]]; then
    echo "==> Dry run complete (${REMOVED_COUNT} item(s) would be removed)."
else
    echo "==> Spektherum uninstalled (${REMOVED_COUNT} item(s) removed)."
fi

if [[ "${PURGE}" == "0" && -d "${CONFIG_DIR}" ]]; then
    echo "    Preserved user config: ${CONFIG_DIR}"
    echo "    Re-run with '--purge' to remove user preferences as well."
fi
