#!/usr/bin/env python3
"""Render showcase screenshots headlessly from shiv-rune `--scene` fixtures.

Single source of truth for the canonical `docs/assets/shiv-*.webp` gallery
(Brass Noir dark) and optional themed dark/light variants under
`docs/assets/themes/<theme>-<mode>/shiv-*.webp` (published to the rolling
`site-screenshots` release by `.github/workflows/screenshots.yml` and unpacked
by `.github/workflows/docs.yml` during GitHub Pages builds).
"""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor, as_completed
import gzip
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parent.parent
SCENES_RS = ROOT / "crates" / "shiv-rune" / "src" / "scenes.rs"
DOCS_SCREENSHOTS = ROOT / "docs" / "screenshots.md"
SITE_INDEX = ROOT / "site" / "src" / "pages" / "index.astro"
DEFAULT_OUT = ROOT / "docs" / "assets"
DEFAULT_SIZE = "1440x810"
DEFAULT_SCALE = "1"
DEFAULT_QUALITY = 88

# Ordered `(output_filename, shiv_scene_name)` pairs. Keep in sync with
# `docs/screenshots.md` and `site/src/pages/index.astro`.
SCREENSHOT_SCENES: tuple[tuple[str, str], ...] = (
    ("shiv-complock.webp", "complock-brass"),
    ("shiv-browse.webp", "browse-brass"),
    ("shiv-installed.webp", "installed"),
    ("shiv-profiles.webp", "profiles"),
    ("shiv-profiles-share.webp", "profiles-share"),
    ("shiv-performance.webp", "gameinfo"),
    ("shiv-crosshair.webp", "crosshair"),
    ("shiv-settings.webp", "settings-theme-picker"),
)

# Matches `THEME_OPTIONS` and `ColorMode` in `site/src/lib/theme.ts`.
SITE_THEMES: tuple[str, ...] = (
    "brass-noir",
    "complock",
    "cursed-jade",
    "statlocker",
    "deadchaps",
)
SITE_MODES: tuple[str, ...] = ("dark", "light")
DEFAULT_THEME = "brass-noir"
DEFAULT_MODE = "dark"

SCENE_ENTRY_RE = re.compile(r'\(\s*"([a-z0-9-]+)"\s*,\s*load_[a-z0-9_]+\s*\)')
WEBP_REF_RE = re.compile(r"\b(shiv-[a-z0-9-]+\.webp)\b")


def registered_scenes(scenes_rs: Path = SCENES_RS) -> set[str]:
    text = scenes_rs.read_text(encoding="utf-8")
    return set(SCENE_ENTRY_RE.findall(text))


def referenced_screenshots(*paths: Path) -> set[str]:
    found: set[str] = set()
    for path in paths:
        if path.is_file():
            found.update(WEBP_REF_RE.findall(path.read_text(encoding="utf-8")))
    return found


def output_path_for(out_dir: Path, filename: str, theme: str, mode: str) -> Path:
    """Canonical Brass Noir dark lives at `docs/assets/<filename>`; other
    theme/mode variants live at `docs/assets/themes/<theme>-<mode>/<filename>`."""
    if theme == DEFAULT_THEME and mode == DEFAULT_MODE:
        return out_dir / filename
    return out_dir / "themes" / f"{theme}-{mode}" / filename


def validate_manifest(
    scenes_rs: Path = SCENES_RS,
    docs_md: Path = DOCS_SCREENSHOTS,
    site_index: Path = SITE_INDEX,
) -> list[str]:
    errors: list[str] = []
    available = registered_scenes(scenes_rs)
    manifest_files = {filename for filename, _ in SCREENSHOT_SCENES}
    if len(manifest_files) != len(SCREENSHOT_SCENES):
        errors.append("SCREENSHOT_SCENES contains duplicate output filenames")

    for filename, scene in SCREENSHOT_SCENES:
        if not filename.endswith(".webp"):
            errors.append(f"{filename}: output filename must end with .webp")
        if scene not in available:
            try:
                rel_scenes = scenes_rs.relative_to(ROOT)
            except ValueError:
                rel_scenes = scenes_rs
            errors.append(
                f"{filename}: scene '{scene}' is not registered in {rel_scenes}"
            )

    referenced = referenced_screenshots(docs_md, site_index)
    missing = sorted(referenced - manifest_files)
    if missing:
        errors.append(
            "docs/site reference screenshots missing from SCREENSHOT_SCENES: "
            + ", ".join(missing)
        )
    return errors


def encode_webp(png_path: Path, webp_path: Path, quality: int) -> None:
    webp_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_webp = webp_path.with_suffix(".webp.tmp")
    cwebp = shutil.which("cwebp")
    try:
        if cwebp:
            subprocess.run(
                [cwebp, "-quiet", "-q", str(quality), "-m", "6", str(png_path), "-o", str(tmp_webp)],
                check=True,
            )
        else:
            from PIL import Image

            with Image.open(png_path) as img:
                img.save(tmp_webp, format="WEBP", quality=quality, method=6)
        os.replace(tmp_webp, webp_path)
    finally:
        if tmp_webp.exists():
            tmp_webp.unlink()


def _is_allowed_archive_path(rel: Path) -> bool:
    """Allow only canonical `shiv-*.webp` and `themes/<theme>-<mode>/shiv-*.webp`."""
    if rel.is_absolute() or ".." in rel.parts:
        return False
    if not (rel.name.startswith("shiv-") and rel.name.endswith(".webp")):
        return False
    if len(rel.parts) == 1:
        return True
    return len(rel.parts) == 3 and rel.parts[0] == "themes"


def pack_themes_archive(out_dir: Path, archive_path: Path) -> int:
    """Pack canonical `<out_dir>/shiv-*.webp` (when present) and
    `<out_dir>/themes/**/*.webp` into a deterministic `.tar.gz` so the website
    receives default and themed screenshots from the same render run."""
    themes_dir = out_dir / "themes"
    if not themes_dir.is_dir():
        raise FileNotFoundError(f"themed screenshots directory not found: {themes_dir}")
    themed_files = sorted(p for p in themes_dir.rglob("*.webp") if p.is_file())
    if not themed_files:
        raise ValueError(f"no themed .webp screenshots found under {themes_dir}")
    canonical_files = sorted(p for p in out_dir.glob("shiv-*.webp") if p.is_file())
    files = canonical_files + themed_files
    archive_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_archive = archive_path.with_name(f"{archive_path.name}.tmp")
    try:
        with (
            tmp_archive.open("wb") as raw,
            gzip.GzipFile(filename="", mode="wb", fileobj=raw, compresslevel=6, mtime=0) as gz,
            tarfile.open(fileobj=gz, mode="w") as tf,
        ):
            for item in files:
                arcname = item.relative_to(out_dir).as_posix()
                info = tf.gettarinfo(str(item), arcname=arcname)
                info.uid = 0
                info.gid = 0
                info.uname = ""
                info.gname = ""
                info.mtime = 0
                info.mode = 0o644
                with item.open("rb") as fh:
                    tf.addfile(info, fh)
        os.replace(tmp_archive, archive_path)
    finally:
        if tmp_archive.exists():
            tmp_archive.unlink()
    return len(files)


def unpack_themes_archive(archive_path: Path, dest_dir: Path) -> int:
    """Safely extract canonical `shiv-*.webp` and `themes/<theme>-<mode>/shiv-*.webp`
    from a `.tar.gz` archive into `dest_dir`, rejecting traversal, symlinks, or
    unexpected paths."""
    dest_root = dest_dir.resolve()
    dest_root.mkdir(parents=True, exist_ok=True)
    count = 0
    with tarfile.open(archive_path, "r:gz") as tf:
        for member in tf.getmembers():
            if not member.isfile():
                raise ValueError(f"refusing non-regular archive member: {member.name}")
            rel = Path(member.name)
            if not _is_allowed_archive_path(rel):
                raise ValueError(f"unexpected archive member path: {member.name}")
            target = (dest_root / rel).resolve()
            if not target.is_relative_to(dest_root):
                raise ValueError(f"archive member escapes destination: {member.name}")
            target.parent.mkdir(parents=True, exist_ok=True)
            src = tf.extractfile(member)
            if src is None:
                continue
            with src, target.open("wb") as out:
                shutil.copyfileobj(src, out)
            count += 1
    return count


def default_binary(root: Path = ROOT) -> Path:
    for profile in ("dev-fast", "release-quick", "release", "debug"):
        candidate = root / "target" / profile / "shiv"
        if candidate.is_file():
            return candidate
    return root / "target" / "dev-fast" / "shiv"


def _capture_one(
    binary: Path,
    tmp_dir: Path,
    out_dir: Path,
    size: str,
    scale: str,
    quality: int,
    theme: str,
    mode: str,
    filename: str,
    scene: str,
    live_dir: Path | None = None,
) -> Path:
    env = os.environ.copy()
    env["SHIV_SCENE_THEME"] = theme
    env["SHIV_SCENE_MODE"] = mode
    if live_dir is not None:
        env["SHIV_SCENE_LIVE_DIR"] = str(live_dir)
    else:
        env.pop("SHIV_SCENE_LIVE_DIR", None)
    png_path = tmp_dir / f"{theme}-{mode}-{Path(filename).stem}.png"
    webp_path = output_path_for(out_dir, filename, theme, mode)
    subprocess.run(
        [
            str(binary),
            "--scene",
            scene,
            "--snap",
            str(png_path),
            "--size",
            size,
            "--scale",
            scale,
        ],
        env=env,
        stdout=subprocess.DEVNULL,
        check=True,
    )
    encode_webp(png_path, webp_path, quality)
    return webp_path


def capture_all(
    binary: Path,
    out_dir: Path,
    size: str,
    scale: str,
    quality: int,
    *,
    themes: tuple[str, ...] = (DEFAULT_THEME,),
    modes: tuple[str, ...] = (DEFAULT_MODE,),
    only: set[str] | None = None,
    jobs: int | None = None,
    live: bool = True,
) -> list[Path]:
    if not binary.is_file():
        raise FileNotFoundError(
            f"shiv binary not found at {binary} (build with `cargo build --profile dev-fast -p shiv-rune`)"
        )
    out_dir.mkdir(parents=True, exist_ok=True)
    tasks: list[tuple[str, str, str, str]] = []
    for theme in themes:
        for mode in modes:
            for filename, scene in SCREENSHOT_SCENES:
                if only and filename not in only and scene not in only:
                    continue
                tasks.append((theme, mode, filename, scene))

    workers = max(1, jobs if jobs is not None else min(os.cpu_count() or 4, 8))
    written: list[Path] = []
    with tempfile.TemporaryDirectory(prefix="shiv-screenshots-") as tmp:
        tmp_dir = Path(tmp)
        live_dir: Path | None = None
        if live:
            live_dir = tmp_dir / "live-cache"
            subprocess.run(
                [str(binary), "--prepare-scene-cache", str(live_dir)],
                check=True,
            )
        with ThreadPoolExecutor(max_workers=workers) as pool:
            futures = {
                pool.submit(
                    _capture_one,
                    binary,
                    tmp_dir,
                    out_dir,
                    size,
                    scale,
                    quality,
                    theme,
                    mode,
                    filename,
                    scene,
                    live_dir,
                ): (theme, mode, filename, scene)
                for theme, mode, filename, scene in tasks
            }
            done = 0
            total = len(futures)
            try:
                for fut in as_completed(futures):
                    webp_path = fut.result()
                    done += 1
                    rel = webp_path.relative_to(out_dir)
                    print(f"[{done}/{total}] {rel}", flush=True)
                    written.append(webp_path)
            except BaseException:
                for pending in futures:
                    pending.cancel()
                raise
    written.sort()
    return written


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--bin",
        type=Path,
        default=None,
        help="Path to the built shiv binary (defaults to target/dev-fast/shiv)",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=DEFAULT_OUT,
        help=f"Output directory for WebP screenshots (default: {DEFAULT_OUT})",
    )
    parser.add_argument(
        "--size",
        default=DEFAULT_SIZE,
        help=f"Logical window size WxH (default: {DEFAULT_SIZE})",
    )
    parser.add_argument(
        "--scale",
        default=DEFAULT_SCALE,
        help=f"Display scale factor (default: {DEFAULT_SCALE})",
    )
    parser.add_argument(
        "--quality",
        type=int,
        default=DEFAULT_QUALITY,
        help=f"WebP quality 0..100 (default: {DEFAULT_QUALITY})",
    )
    parser.add_argument(
        "--all-themes",
        action="store_true",
        help="Also capture all site theme and dark/light mode variants under <out>/themes/",
    )
    parser.add_argument(
        "--pack-themes",
        type=Path,
        default=None,
        help="Pack <out>/themes/**/*.webp into a deterministic .tar.gz archive after capture",
    )
    parser.add_argument(
        "--unpack-themes",
        type=Path,
        default=None,
        help="Safely unpack a site-screenshots.tar.gz archive into --out and exit",
    )
    parser.add_argument(
        "--only",
        action="append",
        default=[],
        help="Capture only the named scene or output filename (repeatable)",
    )
    parser.add_argument(
        "--jobs",
        type=int,
        default=None,
        help="Parallel capture workers (default: min(cpu_count, 8))",
    )
    parser.add_argument(
        "--offline",
        action="store_true",
        help="Use offline procedural scene fixtures instead of fetching live mods and preview images",
    )
    parser.add_argument(
        "--check-manifest",
        action="store_true",
        help="Validate manifest against scenes.rs, docs/screenshots.md, and site/src/pages/index.astro without rendering",
    )
    args = parser.parse_args(argv)

    if args.unpack_themes is not None:
        extracted = unpack_themes_archive(args.unpack_themes, args.out)
        print(f"unpacked {extracted} themed screenshots into {args.out}")
        return 0

    errors = validate_manifest()
    if errors:
        for err in errors:
            print(f"capture_screenshots: {err}", file=sys.stderr)
        return 1

    if args.check_manifest:
        print(
            f"screenshot manifest valid ({len(SCREENSHOT_SCENES)} scenes x "
            f"{len(SITE_THEMES)} themes x {len(SITE_MODES)} modes)"
        )
        return 0

    binary = args.bin if args.bin is not None else default_binary()
    only = set(args.only) if args.only else None
    themes = SITE_THEMES if args.all_themes else (DEFAULT_THEME,)
    modes = SITE_MODES if args.all_themes else (DEFAULT_MODE,)
    written = capture_all(
        binary,
        args.out,
        args.size,
        args.scale,
        args.quality,
        themes=themes,
        modes=modes,
        only=only,
        jobs=args.jobs,
        live=not args.offline,
    )
    print(f"captured {len(written)} screenshots into {args.out}")

    if args.pack_themes is not None:
        packed = pack_themes_archive(args.out, args.pack_themes)
        print(f"packed {packed} themed screenshots into {args.pack_themes}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
