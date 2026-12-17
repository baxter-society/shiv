#!/usr/bin/env python3
"""Capture seekable 2x HiDPI raw clips and trace metadata from shiv-rune `--scene` fixtures.

Decouples headless Rune GPU capture from downstream fframes 3D/Skia compositing so
camera moves, 3D rigs, and kinetic typography can iterate rapidly against cached
`showcase/media/*.mp4` + `*.meta.json` artifacts.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_OUT = ROOT / "showcase" / "media"
DEFAULT_SIZE = (1280, 720)
DEFAULT_SCALE = 2
DEFAULT_FPS = 60
DEFAULT_CRF = 12
DEFAULT_THUMB_PREFETCH = 120
MIN_HEALTHY_THUMBS = 80


@dataclass(frozen=True)
class ClipSpec:
    name: str
    scene: str
    duration: float
    script_events: tuple[dict[str, Any], ...]
    track_keys: tuple[str, ...] = ()


CLIP_SPECS: tuple[ClipSpec, ...] = (
    ClipSpec(
        name="browse",
        scene="browse-brass",
        duration=3.2,
        script_events=(
            {"t": 0.10, "type": "scroll", "x": 760, "y": 420, "dy": -1450, "dur": 0.26, "fling": True},
            {"t": 0.44, "type": "scroll", "x": 760, "y": 420, "dy": -1500, "dur": 0.26, "fling": True},
            {"t": 0.86, "type": "scroll", "x": 760, "y": 420, "dy": 1650, "dur": 0.26, "fling": True},
            {"t": 1.24, "type": "scroll", "x": 760, "y": 420, "dy": -1750, "dur": 0.26, "fling": True},
            {"t": 1.66, "type": "scroll", "x": 760, "y": 420, "dy": 1750, "dur": 0.26, "fling": True},
            {"t": 2.08, "type": "scroll", "x": 760, "y": 420, "dy": -1600, "dur": 0.26, "fling": True},
            {"t": 2.50, "type": "scroll", "x": 760, "y": 420, "dy": 1500, "dur": 0.26, "fling": True},
        ),
        track_keys=("browse-scroll", "browse-tabs", "browse-source-wrap"),
    ),
    ClipSpec(
        name="installed",
        scene="installed",
        duration=4.2,
        script_events=(
            {"t": 0.35, "type": "tap", "key": "inst-sw-complock-hud"},
            {"t": 0.80, "type": "tap", "key": "inst-reorder-btn"},
            {"t": 1.35, "type": "drag", "x": 260, "y": 239, "dx": 0, "dy": 115, "dur": 0.65},
            {"t": 2.40, "type": "drag", "x": 260, "y": 389, "dx": 0, "dy": -115, "dur": 0.60},
        ),
        track_keys=(
            "installed-root",
            "installed-rows",
            "inst-reorder-btn",
            "installed-reorder-dlg-card",
            "installed-reorder-list",
        ),
    ),
    ClipSpec(
        name="profiles",
        scene="profiles",
        duration=3.2,
        script_events=(
            {"t": 0.55, "type": "tap", "key": "prof-expand-comp"},
            {"t": 1.85, "type": "tap", "key": "prof-expand-testing"},
        ),
        track_keys=("profiles-root", "profile-comp", "prof-expand-comp", "profile-testing"),
    ),
    ClipSpec(
        name="complock",
        scene="complock-brass",
        duration=4.2,
        script_events=(
            {"t": 0.85, "type": "scroll", "x": 560, "y": 420, "dy": -1400, "dur": 0.70, "fling": False},
            {"t": 1.95, "type": "tap", "key": "split-preset-particles-15"},
            {"t": 2.65, "type": "tap", "key": "split-preset-particles-85"},
            {"t": 3.35, "type": "tap", "key": "split-preset-particles-35"},
        ),
        track_keys=("complock-root", "compare-stage-particles", "complock-scroll"),
    ),
    ClipSpec(
        name="themes",
        scene="settings-brass",
        duration=5.4,
        script_events=(
            {"t": 0.10, "type": "tap", "key": "settings-theme-popup"},
            {"t": 0.40, "type": "key", "name": "ArrowDown"},
            {"t": 0.65, "type": "key", "name": "ArrowDown"},
            {"t": 0.90, "type": "key", "name": "ArrowDown"},
            {"t": 1.15, "type": "key", "name": "Enter"},
            {"t": 1.40, "type": "tap", "key": "settings-modes-seg-2"},
            {"t": 1.75, "type": "tap", "key": "settings-modes-seg-1"},
            {"t": 2.05, "type": "tap", "key": "settings-font-popup"},
            {"t": 2.40, "type": "tap", "key": "settings-font-popover-opt-5"},
            {"t": 2.75, "type": "tap", "key": "settings-section-general"},
            {"t": 3.05, "type": "tap", "key": "settings-lang-popup"},
            {"t": 3.35, "type": "tap", "key": "settings-lang-popover-opt-6"},
            {"t": 4.00, "type": "tap", "key": "settings-lang-popup"},
            {"t": 4.30, "type": "tap", "key": "settings-lang-popover-opt-7"},
        ),
        track_keys=(
            "settings-theme-popup",
            "settings-theme-popover",
            "settings-modes",
            "settings-font-popup",
            "settings-font-popover",
            "settings-section-general",
            "settings-lang-popup",
            "settings-lang-popover",
        ),
    ),
    ClipSpec(
        name="repair",
        scene="repair",
        duration=3.2,
        script_events=(
            {"t": 0.55, "type": "tap", "key": "repair-autofix-switch"},
            {"t": 1.45, "type": "tap", "key": "filter-attn"},
            {"t": 2.25, "type": "scroll", "x": 760, "y": 420, "dy": -360, "dur": 0.55, "fling": False},
        ),
        track_keys=("repair-root", "repair-autofix-switch", "repair-tabs"),
    ),
    ClipSpec(
        name="integrations",
        scene="settings-brass",
        duration=4.2,
        script_events=(
            {"t": 0.05, "type": "tap", "key": "settings-section-integrations"},
            {"t": 0.80, "type": "tap", "key": "tracker-toggle-statlocker"},
            {"t": 1.45, "type": "tap", "key": "settings-rpc-enabled"},
            {"t": 2.00, "type": "scroll", "x": 760, "y": 420, "dy": -540, "dur": 0.60, "fling": False},
        ),
        track_keys=("settings-section-integrations", "settings-show-trackers", "settings-rpc-enabled"),
    ),
    ClipSpec(
        name="visibility",
        scene="settings-brass",
        duration=4.2,
        script_events=(
            {"t": 0.05, "type": "tap", "key": "settings-section-general"},
            {"t": 0.25, "type": "scroll", "x": 760, "y": 420, "dy": -640, "dur": 0.45, "fling": False},
            {"t": 1.15, "type": "tap", "key": "settings-show-crosshair"},
            {"t": 1.85, "type": "tap", "key": "settings-show-repair"},
            {"t": 2.55, "type": "tap", "key": "settings-show-activity"},
            {"t": 3.30, "type": "tap", "key": "settings-show-repair"},
        ),
        track_keys=("settings-section-general", "settings-show-crosshair", "settings-show-repair"),
    ),
)

CLIPS_BY_NAME: dict[str, ClipSpec] = {c.name: c for c in CLIP_SPECS}


def default_binary(root: Path = ROOT) -> Path:
    for profile in ("dev-fast", "release-quick", "release", "debug"):
        candidate = root / "target" / profile / "shiv"
        if candidate.is_file():
            return candidate
    return root / "target" / "dev-fast" / "shiv"


def validate_clip_specs(specs: tuple[ClipSpec, ...] = CLIP_SPECS) -> list[str]:
    errors: list[str] = []
    seen: set[str] = set()
    for spec in specs:
        if spec.name in seen:
            errors.append(f"duplicate clip name: {spec.name}")
        seen.add(spec.name)
        if spec.duration <= 0.0:
            errors.append(f"{spec.name}: duration must be > 0")
        prev_t = -1.0
        for ev in spec.script_events:
            ev_t = float(ev.get("t", -1.0))
            if ev_t < prev_t:
                errors.append(f"{spec.name}: non-monotonic event at t={ev_t}")
            if ev_t < 0.0 or ev_t >= spec.duration:
                errors.append(f"{spec.name}: event t={ev_t} outside [0, {spec.duration})")
            prev_t = ev_t
    return errors


def _match_key(nm: str, key: str) -> bool:
    return nm == key or nm.rsplit("/", 1)[-1] == key


def extract_first_rects(
    trace_path: Path,
    keys: tuple[str, ...],
) -> dict[str, list[float]]:
    """Parse a Rune `--trace` JSONL and return first-seen `[x, y, w, h]` rects for `keys`."""
    names: dict[int, str] = {}
    rects: dict[int, list[float]] = {}
    found: dict[str, list[float]] = {}
    wanted = set(keys)

    with trace_path.open("r", encoding="utf-8") as fh:
        for raw in fh:
            line = raw.strip()
            if not line:
                continue
            rec = json.loads(line)
            if "t" not in rec or "n" not in rec:
                continue
            for meta in rec.get("m", ()):
                eid = int(meta["id"])
                names[eid] = str(meta.get("nm", ""))
            for row in rec.get("e", ()):
                eid = int(row[0])
                rects[eid] = [
                    round(float(row[1]), 2),
                    round(float(row[2]), 2),
                    round(float(row[3]), 2),
                    round(float(row[4]), 2),
                ]
            for gone_id in rec.get("g", ()):
                gid = int(gone_id)
                names.pop(gid, None)
                rects.pop(gid, None)

            if not wanted:
                continue
            for eid, rect in rects.items():
                nm = names.get(eid)
                if not nm:
                    continue
                for key in list(wanted):
                    if _match_key(nm, key):
                        found[key] = rect
                        wanted.discard(key)
    return found


def build_clip_meta(
    spec: ClipSpec,
    trace_path: Path,
    *,
    fps: int = DEFAULT_FPS,
    logical_size: tuple[int, int] = DEFAULT_SIZE,
) -> dict[str, Any]:
    rects = extract_first_rects(trace_path, spec.track_keys)
    return {
        "name": spec.name,
        "scene": spec.scene,
        "fps": fps,
        "duration": spec.duration,
        "logicalSize": [logical_size[0], logical_size[1]],
        "rects": rects,
    }


def _isolated_env(work_dir: Path, live_dir: Path | None) -> dict[str, str]:
    env = os.environ.copy()
    xdg_root = work_dir / "xdg"
    for var, sub in (
        ("XDG_CONFIG_HOME", "config"),
        ("XDG_CACHE_HOME", "cache"),
        ("XDG_DATA_HOME", "data"),
    ):
        p = xdg_root / sub
        p.mkdir(parents=True, exist_ok=True)
        env[var] = str(p)
    if live_dir is not None:
        env["SHIV_SCENE_LIVE_DIR"] = str(live_dir)
    else:
        env.pop("SHIV_SCENE_LIVE_DIR", None)
    return env


def capture_clip(
    binary: Path,
    spec: ClipSpec,
    out_dir: Path,
    *,
    fps: int = DEFAULT_FPS,
    size: tuple[int, int] = DEFAULT_SIZE,
    scale: int = DEFAULT_SCALE,
    crf: int = DEFAULT_CRF,
    live_dir: Path | None = None,
) -> tuple[Path, dict[str, Any]]:
    mp4_path = out_dir / f"{spec.name}.mp4"
    meta_path = out_dir / f"{spec.name}.meta.json"
    out_dir.mkdir(parents=True, exist_ok=True)

    with tempfile.TemporaryDirectory(prefix=f"shiv-clip-{spec.name}-") as tmp:
        work_dir = Path(tmp)
        script_path = work_dir / "script.json"
        trace_path = work_dir / "trace.jsonl"
        script_path.write_text(json.dumps(list(spec.script_events), indent=2), encoding="utf-8")

        cmd = [
            str(binary),
            "--scene",
            spec.scene,
            "--size",
            f"{size[0]}x{size[1]}",
            "--scale",
            str(scale),
            "--fps",
            str(fps),
            "--duration",
            f"{spec.duration:.3f}",
            "--script",
            str(script_path),
            "--trace",
            str(trace_path),
            "--video",
            str(mp4_path),
            "--seekable",
            "--crf",
            str(crf),
        ]
        subprocess.run(cmd, env=_isolated_env(work_dir, live_dir), check=True)
        meta = build_clip_meta(spec, trace_path, fps=fps, logical_size=size)
        meta_path.write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")

    return (mp4_path, meta)


def _prepare_cache_env(thumb_prefetch: int = DEFAULT_THUMB_PREFETCH) -> dict[str, str]:
    env = os.environ.copy()
    env["SHIV_SCENE_THUMB_PREFETCH"] = str(thumb_prefetch)
    return env


def thumbs_index_count(live_dir: Path) -> int:
    thumbs_tsv = live_dir / "thumbs.tsv"
    if not thumbs_tsv.is_file():
        return 0
    return sum(1 for line in thumbs_tsv.read_text(encoding="utf-8").splitlines() if line.strip())


def ensure_live_cache(
    binary: Path,
    cache_dir: Path,
    *,
    thumb_prefetch: int = DEFAULT_THUMB_PREFETCH,
    min_thumbs: int = MIN_HEALTHY_THUMBS,
) -> Path | None:
    if thumbs_index_count(cache_dir) >= min_thumbs:
        return cache_dir
    try:
        print(
            f"[capture] preparing live mod & CompLock cache (prefetch={thumb_prefetch})...",
            flush=True,
        )
        subprocess.run(
            [str(binary), "--prepare-scene-cache", str(cache_dir)],
            env=_prepare_cache_env(thumb_prefetch),
            check=True,
        )
        return cache_dir
    except subprocess.SubprocessError as err:
        print(
            f"[capture] warning: --prepare-scene-cache failed ({err}); falling back to offline fixtures",
            file=sys.stderr,
            flush=True,
        )
        return None


def capture_all(
    binary: Path,
    out_dir: Path,
    *,
    only: set[str] | None = None,
    skip_existing: bool = False,
    live: bool = True,
    fps: int = DEFAULT_FPS,
    size: tuple[int, int] = DEFAULT_SIZE,
    scale: int = DEFAULT_SCALE,
    crf: int = DEFAULT_CRF,
) -> list[Path]:
    if not binary.is_file():
        raise FileNotFoundError(
            f"shiv binary not found at {binary} (build with `cargo build --profile dev-fast -p shiv-rune`)"
        )
    errors = validate_clip_specs()
    if errors:
        raise ValueError("; ".join(errors))

    out_dir.mkdir(parents=True, exist_ok=True)
    written: list[Path] = []
    manifest_clips: dict[str, Any] = {}

    with tempfile.TemporaryDirectory(prefix="shiv-clips-live-") as tmp:
        live_dir: Path | None = None
        if live:
            live_dir = ensure_live_cache(binary, Path(tmp) / "live-cache")

        for spec in CLIP_SPECS:
            mp4_path = out_dir / f"{spec.name}.mp4"
            meta_path = out_dir / f"{spec.name}.meta.json"
            if only and spec.name not in only:
                if meta_path.is_file():
                    manifest_clips[spec.name] = json.loads(meta_path.read_text(encoding="utf-8"))
                continue
            if skip_existing and mp4_path.is_file() and meta_path.is_file():
                print(f"[capture] skipping existing {spec.name}.mp4", flush=True)
                manifest_clips[spec.name] = json.loads(meta_path.read_text(encoding="utf-8"))
                written.append(mp4_path)
                continue

            print(
                f"[capture] {spec.name} (scene={spec.scene}, {spec.duration:.1f}s @ {fps}fps)...",
                flush=True,
            )
            out_mp4, meta = capture_clip(
                binary,
                spec,
                out_dir,
                fps=fps,
                size=size,
                scale=scale,
                crf=crf,
                live_dir=live_dir,
            )
            size_kib = out_mp4.stat().st_size / 1024.0
            print(f"[capture] wrote {out_mp4} ({size_kib:.1f} KiB)", flush=True)
            manifest_clips[spec.name] = meta
            written.append(out_mp4)

    manifest_path = out_dir / "manifest.json"
    manifest_path.write_text(
        json.dumps({"clips": manifest_clips}, indent=2) + "\n",
        encoding="utf-8",
    )
    return written


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--bin",
        type=Path,
        default=None,
        help="Path to built shiv dev-fast binary",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=DEFAULT_OUT,
        help=f"Output directory for captured clips (default: {DEFAULT_OUT})",
    )
    parser.add_argument(
        "--only",
        action="append",
        default=[],
        help="Capture only the named clip (repeatable)",
    )
    parser.add_argument(
        "--skip-existing",
        action="store_true",
        help="Reuse existing <name>.mp4 + <name>.meta.json files instead of re-capturing",
    )
    parser.add_argument(
        "--offline",
        action="store_true",
        help="Skip --prepare-scene-cache and use built-in procedural fixtures",
    )
    parser.add_argument(
        "--fps",
        type=int,
        default=DEFAULT_FPS,
        help=f"Capture frame rate (default: {DEFAULT_FPS})",
    )
    parser.add_argument(
        "--crf",
        type=int,
        default=DEFAULT_CRF,
        help=f"H.264 CRF for seekable intermediates (default: {DEFAULT_CRF})",
    )
    args = parser.parse_args(argv)

    unknown = [name for name in args.only if name not in CLIPS_BY_NAME]
    if unknown:
        avail = ", ".join(CLIPS_BY_NAME)
        print(f"unknown clip(s) {unknown} (available: {avail})", file=sys.stderr)
        return 2

    binary = args.bin if args.bin is not None else default_binary()
    only = set(args.only) if args.only else None
    capture_all(
        binary,
        args.out,
        only=only,
        skip_existing=args.skip_existing,
        live=not args.offline,
        fps=args.fps,
        crf=args.crf,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
