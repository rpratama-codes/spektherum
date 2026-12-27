#!/usr/bin/env python3
"""Collect Rust dependency license files from Cargo metadata into lic/<crate>."""

from __future__ import annotations

import json
import os
import re
import subprocess
import sys
from collections import Counter
from pathlib import Path

PROJ_DIR = Path(__file__).resolve().parent.parent
LIC_DIR = PROJ_DIR / "lic"
TARGET_TRIPLE = os.environ.get("TARGET_TRIPLE", "x86_64-unknown-linux-gnu")

COPYRIGHT_RE = re.compile(r"(?i)^\s*(copyright\b.*|©\s*\d.*|\(c\)\s*\d.*)$")


def find_license_files(pkg_dir: Path) -> list[Path]:
    if not pkg_dir.is_dir():
        return []
    matches = []
    for entry in sorted(pkg_dir.iterdir()):
        if not entry.is_file():
            continue
        upper = entry.name.upper()
        if any(tok in upper for tok in ("LICENSE", "LICENCE", "COPYING", "COPYRIGHT", "UNLICENSE")):
            matches.append(entry)
    return matches


def extract_copyrights(pkg: dict, lic_files: list[Path]) -> str:
    notices: list[str] = []
    seen: set[str] = set()
    for path in lic_files:
        try:
            text = path.read_text(encoding="utf-8", errors="replace")
        except OSError:
            continue
        for line in text.splitlines()[:40]:
            line = line.strip()
            if not line or len(line) > 160:
                continue
            if any(
                skip in line.lower()
                for skip in (
                    "[yyyy]",
                    "<year>",
                    "name of copyright owner",
                    "copyright and related rights",
                    "copyright license",
                    "copyright notice",
                    "copyright holder",
                    "copyrighted",
                )
            ):
                continue
            if COPYRIGHT_RE.match(line):
                clean = re.sub(r"\s+", " ", line).replace("|", "\\|")
                if clean not in seen:
                    seen.add(clean)
                    notices.append(clean)
        if notices:
            break

    if notices:
        return "; ".join(notices[:2])

    authors = pkg.get("authors") or []
    if authors:
        return ", ".join(a.replace("|", "\\|") for a in authors[:3])
    return "—"


def build_crate_license_text(pkg: dict, lic_files: list[Path]) -> str | None:
    if not lic_files:
        return None
    if len(lic_files) == 1:
        return lic_files[0].read_text(encoding="utf-8", errors="replace").strip() + "\n"

    # Combine multiple license files (e.g. LICENSE-MIT + LICENSE-APACHE) into one file.
    ordered = sorted(lic_files, key=lambda p: (0 if "MIT" in p.name.upper() else 1, p.name))
    parts: list[str] = []
    for path in ordered:
        body = path.read_text(encoding="utf-8", errors="replace").strip()
        if body:
            parts.append(f"=== {pkg['name']} {pkg['version']} ({path.name}) ===\n\n{body}")
    return "\n\n".join(parts) + "\n" if parts else None


def main() -> int:
    cmd = [
        "cargo",
        "metadata",
        "--format-version",
        "1",
        "--locked",
        "--filter-platform",
        TARGET_TRIPLE,
    ]
    raw = subprocess.check_output(cmd, cwd=PROJ_DIR)
    data = json.loads(raw)

    root_id = data["resolve"]["root"]
    pkgs_by_id = {p["id"]: p for p in data["packages"]}
    root_pkg = pkgs_by_id[root_id]
    direct_names = {
        d["name"] for d in root_pkg.get("dependencies", []) if d.get("kind") in (None, "normal")
    }

    deps = sorted(
        (p for p in data["packages"] if p["id"] != root_id),
        key=lambda p: (p["name"].lower(), p["version"]),
    )

    LIC_DIR.mkdir(parents=True, exist_ok=True)

    # Write one license file per direct Rust dependency named after the library (lic/<crate>)
    written_libs: list[dict] = []
    for p in deps:
        if p["name"] not in direct_names:
            continue
        pkg_dir = Path(p["manifest_path"]).parent
        lic_files = find_license_files(pkg_dir)
        text = build_crate_license_text(p, lic_files)
        if text is None:
            print(f"Warning: no license file found for {p['name']}", file=sys.stderr)
            continue
        (LIC_DIR / p["name"]).write_text(text, encoding="utf-8")
        written_libs.append(p)

    spdx_counts = Counter((p.get("license") or "UNKNOWN") for p in deps)

    lines: list[str] = [
        "# Third-Party Rust Dependency Licenses",
        "",
        f"Generated from `Cargo.lock` for target `{TARGET_TRIPLE}` ({len(deps)} crates).",
        "Regenerate with `make licenses` (`python3 scripts/generate-licenses.py`).",
        "",
        "## Direct Dependency License Files in `lic/`",
        "",
        "| Crate | Version | License | License File | Repository |",
        "| --- | --- | --- | --- | --- |",
    ]
    for p in written_libs:
        repo = p.get("repository") or p.get("homepage") or ""
        repo_col = f"<{repo}>" if repo else "—"
        lic = p.get("license") or "UNKNOWN"
        lines.append(
            f"| `{p['name']}` | `{p['version']}` | `{lic}` | [lic/{p['name']}](./{p['name']}) | {repo_col} |"
        )

    lines += [
        "",
        "## License Distribution (All Resolved Crates)",
        "",
        "| SPDX License Expression | Crates |",
        "| --- | ---: |",
    ]
    for lic_expr, count in spdx_counts.most_common():
        lines.append(f"| `{lic_expr}` | {count} |")

    lines += [
        "",
        "## All Resolved Dependencies",
        "",
        "| Crate | Version | License | Copyright / Authors | Repository |",
        "| --- | --- | --- | --- | --- |",
    ]
    for p in deps:
        pkg_dir = Path(p["manifest_path"]).parent
        lic_files = find_license_files(pkg_dir)
        copyright_str = extract_copyrights(p, lic_files)
        repo = p.get("repository") or p.get("homepage") or ""
        repo_col = f"<{repo}>" if repo else "—"
        lic = p.get("license") or "UNKNOWN"
        lines.append(
            f"| `{p['name']}` | `{p['version']}` | `{lic}` | {copyright_str} | {repo_col} |"
        )

    lines.append("")
    out_md = LIC_DIR / "THIRD_PARTY_LICENSES.md"
    out_md.write_text("\n".join(lines), encoding="utf-8")

    print(f"Wrote {len(written_libs)} library license files and {out_md} ({len(deps)} crates).")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
