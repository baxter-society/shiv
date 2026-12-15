#!/usr/bin/env python3
# /// script
# requires-python = ">=3.11"
# dependencies = [
#   "pillow>=11.0",
#   "numpy>=2.0",
# ]
# ///
"""Render automated feature demo videos headlessly from shiv-rune `--scene` fixtures.

Captures deterministic high-DPI PNG frames and live element-tree geometry (`--trace`)
via Rune's headless `--script` driver, then composites them onto a 1920x1080 studio
canvas with trace-targeted smooth camera zoom-ins, palette-matched ambient glow,
animated typography, active state badges, synthetic cursor + click ripples, and VP9
WebM / H.264 MP4 output via ffmpeg.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
import json
import math
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
from typing import Any

ROOT = Path(__file__).resolve().parent.parent
DEFAULT_OUT = ROOT / "target" / "demos"
STAGE_W = 1920
STAGE_H = 1080
DEFAULT_APP_SIZE = (1280, 720)
DEFAULT_APP_SCALE = 2
DEFAULT_FPS = 60

# Base 16:9 floating window placement in Stage Space (1920x1080) at zoom=1.0.
# Leaves 198 px top margin for studio headlines and 72 px bottom breathing room.
BASE_WIN_RECT: tuple[float, float, float, float] = (240.0, 198.0, 1440.0, 810.0)
WINDOW_CORNER_RADIUS = 16.0

RGB = tuple[int, int, int]


def clamp(val: float, lo: float, hi: float) -> float:
    return lo if val < lo else hi if val > hi else val


def lerp(a: float, b: float, t: float) -> float:
    return a + (b - a) * t


def lerp_rgb(a: RGB, b: RGB, t: float) -> RGB:
    u = clamp(t, 0.0, 1.0)
    return (
        int(round(lerp(a[0], b[0], u))),
        int(round(lerp(a[1], b[1], u))),
        int(round(lerp(a[2], b[2], u))),
    )


def ease_out_cubic(t: float) -> float:
    u = 1.0 - clamp(t, 0.0, 1.0)
    return 1.0 - u * u * u


def ease_in_out_cubic(t: float) -> float:
    u = clamp(t, 0.0, 1.0)
    if u < 0.5:
        return 4.0 * u * u * u
    return 1.0 - ((-2.0 * u + 2.0) ** 3) / 2.0


def ease_in_out_quint(t: float) -> float:
    u = clamp(t, 0.0, 1.0)
    if u < 0.5:
        return 16.0 * u * u * u * u * u
    return 1.0 - ((-2.0 * u + 2.0) ** 5) / 2.0


def apply_ease(t: float, name: str) -> float:
    if name == "linear":
        return clamp(t, 0.0, 1.0)
    if name == "out_cubic":
        return ease_out_cubic(t)
    if name == "in_out_cubic":
        return ease_in_out_cubic(t)
    return ease_in_out_quint(t)


def default_binary(root: Path = ROOT) -> Path:
    for profile in ("dev-fast", "release-quick", "release", "debug"):
        candidate = root / "target" / profile / "shiv"
        if candidate.is_file():
            return candidate
    return root / "target" / "dev-fast" / "shiv"


def _match_key(nm: str, key: str) -> bool:
    return nm == key or nm.rsplit("/", 1)[-1] == key


class TraceIndex:
    """Indexed element geometry timeline parsed from Rune's `--trace <out.jsonl>`."""

    def __init__(self, snapshots: list[tuple[float, dict[str, tuple[float, float, float, float]]]]) -> None:
        self._snapshots = snapshots

    @classmethod
    def from_jsonl(cls, path: Path) -> TraceIndex:
        names: dict[int, str] = {}
        rects: dict[int, tuple[float, float, float, float]] = {}
        snapshots: list[tuple[float, dict[str, tuple[float, float, float, float]]]] = []

        with path.open("r", encoding="utf-8") as fh:
            for raw in fh:
                line = raw.strip()
                if not line:
                    continue
                rec = json.loads(line)
                if "t" not in rec or "n" not in rec:
                    continue
                t_sec = float(rec["t"]) / 1000.0
                for meta in rec.get("m", ()):
                    eid = int(meta["id"])
                    names[eid] = str(meta.get("nm", ""))
                for row in rec.get("e", ()):
                    eid = int(row[0])
                    rects[eid] = (float(row[1]), float(row[2]), float(row[3]), float(row[4]))
                for gone_id in rec.get("g", ()):
                    gid = int(gone_id)
                    names.pop(gid, None)
                    rects.pop(gid, None)

                by_name: dict[str, tuple[float, float, float, float]] = {}
                for eid, rect in rects.items():
                    nm = names.get(eid)
                    if nm:
                        by_name[nm] = rect
                snapshots.append((t_sec, by_name))

        return cls(snapshots)

    def rect_at(self, key: str, t: float) -> tuple[float, float, float, float] | None:
        chosen: dict[str, tuple[float, float, float, float]] | None = None
        for snap_t, by_name in self._snapshots:
            if snap_t <= t + 1e-6:
                chosen = by_name
            else:
                break
        if chosen is None and self._snapshots:
            chosen = self._snapshots[0][1]
        if chosen is None:
            return None
        if key in chosen:
            return chosen[key]
        for nm, rect in chosen.items():
            if _match_key(nm, key):
                return rect
        return None

    def first_rect(self, key: str, after_t: float = 0.0) -> tuple[float, float, float, float] | None:
        for snap_t, by_name in self._snapshots:
            if snap_t < after_t - 1e-6:
                continue
            if key in by_name:
                return by_name[key]
            for nm, rect in by_name.items():
                if _match_key(nm, key):
                    return rect
        return None


def union_rects(
    a: tuple[float, float, float, float] | None,
    b: tuple[float, float, float, float] | None,
) -> tuple[float, float, float, float] | None:
    if a is None:
        return b
    if b is None:
        return a
    x0 = min(a[0], b[0])
    y0 = min(a[1], b[1])
    x1 = max(a[0] + a[2], b[0] + b[2])
    y1 = max(a[1] + a[3], b[1] + b[3])
    return (x0, y0, x1 - x0, y1 - y0)


def stage_point_from_app(
    app_x: float,
    app_y: float,
    logical_size: tuple[int, int] = DEFAULT_APP_SIZE,
    win_rect: tuple[float, float, float, float] = BASE_WIN_RECT,
) -> tuple[float, float]:
    sx = win_rect[0] + (app_x / logical_size[0]) * win_rect[2]
    sy = win_rect[1] + (app_y / logical_size[1]) * win_rect[3]
    return (sx, sy)


def stage_rect_from_app(
    rect_pt: tuple[float, float, float, float],
    logical_size: tuple[int, int] = DEFAULT_APP_SIZE,
    win_rect: tuple[float, float, float, float] = BASE_WIN_RECT,
) -> tuple[float, float, float, float]:
    x, y = stage_point_from_app(rect_pt[0], rect_pt[1], logical_size, win_rect)
    w = (rect_pt[2] / logical_size[0]) * win_rect[2]
    h = (rect_pt[3] / logical_size[1]) * win_rect[3]
    return (x, y, w, h)


def focus_camera_on_rect(
    rect_pt: tuple[float, float, float, float],
    logical_size: tuple[int, int] = DEFAULT_APP_SIZE,
    win_rect: tuple[float, float, float, float] = BASE_WIN_RECT,
    zoom: float = 1.5,
    screen_y_bias: float = 0.57,
) -> tuple[float, float, float]:
    sx, sy, sw, sh = stage_rect_from_app(rect_pt, logical_size, win_rect)
    tx = sx + sw * 0.5
    ty = sy + sh * 0.5
    cx = clamp(tx, win_rect[0] + 180.0, win_rect[0] + win_rect[2] - 180.0)
    cy_raw = ty - (screen_y_bias - 0.5) * STAGE_H / max(zoom, 1.0)
    cy = clamp(cy_raw, win_rect[1] + 60.0, win_rect[1] + win_rect[3] - 60.0)
    return (cx, cy, zoom)


@dataclass(frozen=True)
class CameraKeyframe:
    t: float
    cx: float
    cy: float
    zoom: float
    ease: str = "quint"


@dataclass
class CameraTrack:
    keyframes: list[CameraKeyframe]

    def sample(self, t: float) -> tuple[float, float, float]:
        if not self.keyframes:
            return (STAGE_W * 0.5, STAGE_H * 0.5, 1.0)
        if t <= self.keyframes[0].t:
            k = self.keyframes[0]
            return (k.cx, k.cy, k.zoom)
        for i in range(len(self.keyframes) - 1):
            a = self.keyframes[i]
            b = self.keyframes[i + 1]
            if a.t <= t <= b.t:
                span = max(b.t - a.t, 1e-6)
                u = apply_ease((t - a.t) / span, b.ease)
                return (
                    lerp(a.cx, b.cx, u),
                    lerp(a.cy, b.cy, u),
                    lerp(a.zoom, b.zoom, u),
                )
        last = self.keyframes[-1]
        return (last.cx, last.cy, last.zoom)


@dataclass(frozen=True)
class TextBeat:
    start: float
    end: float
    eyebrow: str
    headline: str
    subline: str = ""


@dataclass(frozen=True)
class BadgeBeat:
    start: float
    end: float
    label: str
    accent_rgb: RGB
    swatch_rgbs: tuple[RGB, RGB, RGB, RGB]
    mode_label: str = "Dark"


@dataclass(frozen=True)
class StagePaletteBeat:
    t: float
    bg_top: RGB
    bg_bottom: RGB
    glow_rgb: RGB
    accent_rgb: RGB
    transition_s: float = 0.28


@dataclass(frozen=True)
class CursorStep:
    t: float
    key: str | None = None
    stage_xy: tuple[float, float] | None = None
    after_t: float = 0.0
    offset_pt: tuple[float, float] = (0.0, 0.0)
    click: bool = False
    visible: bool = True


def beat_alpha_and_offset(
    t: float,
    start: float,
    end: float,
    fade_in: float = 0.28,
    fade_out: float = 0.22,
    travel_px: float = 16.0,
) -> tuple[float, float]:
    if t < start or t > end:
        return (0.0, travel_px)
    in_dur = max(fade_in, 1e-4)
    out_dur = max(fade_out, 1e-4)
    if t < start + in_dur:
        u = ease_out_cubic((t - start) / in_dur)
        return (u, (1.0 - u) * travel_px)
    if t > end - out_dur:
        u = ease_out_cubic((end - t) / out_dur)
        return (u, -(1.0 - u) * (travel_px * 0.45))
    return (1.0, 0.0)


def sample_palette(beats: tuple[StagePaletteBeat, ...], t: float) -> StagePaletteBeat:
    if len(beats) == 1 or t <= beats[0].t:
        return beats[0]
    active = beats[0]
    for idx in range(1, len(beats)):
        prev = beats[idx - 1]
        cur = beats[idx]
        if t < cur.t:
            return active
        dt = t - cur.t
        if dt < cur.transition_s:
            u = ease_out_cubic(dt / max(cur.transition_s, 1e-4))
            return StagePaletteBeat(
                t=t,
                bg_top=lerp_rgb(prev.bg_top, cur.bg_top, u),
                bg_bottom=lerp_rgb(prev.bg_bottom, cur.bg_bottom, u),
                glow_rgb=lerp_rgb(prev.glow_rgb, cur.glow_rgb, u),
                accent_rgb=lerp_rgb(prev.accent_rgb, cur.accent_rgb, u),
                transition_s=cur.transition_s,
            )
        active = cur
    return active


class CursorTrack:
    """Resolves synthetic pointer positions and click ripples in Stage Space."""

    def __init__(self, resolved: list[tuple[float, float, float, bool, bool]]) -> None:
        # Each tuple: (t, stage_x, stage_y, click, visible)
        self._steps = resolved

    @classmethod
    def from_steps(
        cls,
        steps: tuple[CursorStep, ...],
        trace: TraceIndex,
        logical_size: tuple[int, int] = DEFAULT_APP_SIZE,
        win_rect: tuple[float, float, float, float] = BASE_WIN_RECT,
    ) -> CursorTrack:
        resolved: list[tuple[float, float, float, bool, bool]] = []
        last_xy = (STAGE_W * 0.65, STAGE_H * 0.68)
        for step in steps:
            if step.stage_xy is not None:
                pos = step.stage_xy
            elif step.key is not None:
                rect = trace.first_rect(step.key, after_t=step.after_t)
                if rect is not None:
                    pos = stage_point_from_app(
                        rect[0] + rect[2] * 0.5 + step.offset_pt[0],
                        rect[1] + rect[3] * 0.5 + step.offset_pt[1],
                        logical_size,
                        win_rect,
                    )
                else:
                    pos = last_xy
            else:
                pos = last_xy
            last_xy = pos
            resolved.append((step.t, pos[0], pos[1], step.click, step.visible))
        return cls(resolved)

    def sample(self, t: float) -> tuple[float, float, float, list[tuple[float, float, float]]]:
        """Returns `(stage_x, stage_y, opacity, ripples)` where each ripple is `(sx, sy, progress)`."""
        ripples: list[tuple[float, float, float]] = []
        ripple_dur = 0.45
        for st_t, sx, sy, click, _ in self._steps:
            if click and st_t <= t <= st_t + ripple_dur:
                ripples.append((sx, sy, (t - st_t) / ripple_dur))

        if not self._steps:
            return (0.0, 0.0, 0.0, ripples)

        if t <= self._steps[0][0]:
            _, sx, sy, _, vis = self._steps[0]
            return (sx, sy, 1.0 if vis else 0.0, ripples)

        for i in range(len(self._steps) - 1):
            t0, x0, y0, _, v0 = self._steps[i]
            t1, x1, y1, _, v1 = self._steps[i + 1]
            if t0 <= t <= t1:
                u = ease_in_out_cubic((t - t0) / max(t1 - t0, 1e-6))
                op = lerp(1.0 if v0 else 0.0, 1.0 if v1 else 0.0, u)
                return (lerp(x0, x1, u), lerp(y0, y1, u), op, ripples)

        _, sx, sy, _, vis = self._steps[-1]
        return (sx, sy, 1.0 if vis else 0.0, ripples)


@dataclass(frozen=True)
class DemoSpec:
    name: str
    description: str
    scene: str
    duration: float
    app_size: tuple[int, int]
    app_scale: int
    script_events: tuple[dict[str, Any], ...]
    text_beats: tuple[TextBeat, ...]
    badge_beats: tuple[BadgeBeat, ...]
    palette_beats: tuple[StagePaletteBeat, ...]
    cursor_steps: tuple[CursorStep, ...]
    preview_times: tuple[float, ...] = ()
    camera_builder_kind: str = "theme_switch"


def build_camera_track(spec: DemoSpec, trace: TraceIndex) -> CameraTrack:
    win = BASE_WIN_RECT
    mid_x = STAGE_W * 0.5
    mid_y = STAGE_H * 0.5

    if spec.camera_builder_kind == "theme_switch":
        popup = trace.first_rect("settings-theme-popup", after_t=0.2)
        popover = trace.first_rect("settings-theme-popover", after_t=1.25)
        picker_focus = union_rects(popup, popover) or (720.0, 220.0, 320.0, 380.0)
        modes_focus = trace.first_rect("settings-modes", after_t=0.2) or (720.0, 180.0, 260.0, 44.0)

        cam_picker = focus_camera_on_rect(
            picker_focus,
            logical_size=spec.app_size,
            win_rect=win,
            zoom=1.38,
            screen_y_bias=0.60,
        )
        cam_modes_raw = focus_camera_on_rect(
            modes_focus,
            logical_size=spec.app_size,
            win_rect=win,
            zoom=1.16,
            screen_y_bias=0.56,
        )
        cam_modes = (
            lerp(mid_x, cam_modes_raw[0], 0.12),
            cam_modes_raw[1],
            cam_modes_raw[2],
        )

        return CameraTrack(
            keyframes=[
                CameraKeyframe(0.00, mid_x, mid_y, 0.96, ease="out_cubic"),
                CameraKeyframe(0.55, mid_x, mid_y, 1.00, ease="out_cubic"),
                CameraKeyframe(1.00, mid_x, mid_y, 1.00, ease="quint"),
                CameraKeyframe(1.85, cam_picker[0], cam_picker[1], cam_picker[2], ease="quint"),
                CameraKeyframe(5.15, cam_picker[0], cam_picker[1], cam_picker[2], ease="quint"),
                CameraKeyframe(5.95, cam_modes[0], cam_modes[1], cam_modes[2], ease="quint"),
                CameraKeyframe(7.90, cam_modes[0], cam_modes[1], cam_modes[2], ease="quint"),
                CameraKeyframe(8.70, mid_x, mid_y, 1.00, ease="quint"),
                CameraKeyframe(spec.duration, mid_x, mid_y, 1.00, ease="linear"),
            ]
        )

    return CameraTrack(keyframes=[CameraKeyframe(0.0, mid_x, mid_y, 1.0)])


THEME_SWITCH_DEMO = DemoSpec(
    name="theme-switch",
    description="Theme & color-mode switching inside Settings -> Appearance with live preview zoom-ins.",
    scene="settings-brass",
    duration=9.2,
    app_size=DEFAULT_APP_SIZE,
    app_scale=DEFAULT_APP_SCALE,
    script_events=(
        {"t": 1.20, "type": "tap", "key": "settings-theme-popup"},
        {"t": 2.15, "type": "key", "name": "ArrowDown"},
        {"t": 2.85, "type": "key", "name": "ArrowDown"},
        {"t": 3.55, "type": "key", "name": "ArrowDown"},
        {"t": 4.25, "type": "key", "name": "ArrowDown"},
        {"t": 5.05, "type": "key", "name": "Enter"},
        {"t": 6.20, "type": "tap", "key": "settings-modes-seg-2"},
        {"t": 7.50, "type": "tap", "key": "settings-modes-seg-1"},
    ),
    text_beats=(
        TextBeat(
            start=0.15,
            end=1.78,
            eyebrow="APPEARANCE",
            headline="53 Themes. Instant Swaps.",
            subline="Curated and community palettes compiled right into the GPU renderer.",
        ),
        TextBeat(
            start=1.84,
            end=5.32,
            eyebrow="LIVE PREVIEW",
            headline="Zero crossfade. Next-frame repaint.",
            subline="Keyboard navigation and hover settle repaint every surface immediately.",
        ),
        TextBeat(
            start=5.42,
            end=8.04,
            eyebrow="DARK & LIGHT",
            headline="Adaptive contrast across every surface.",
            subline="Polarity-aware hairlines, shadows, and semantic tokens stay balanced.",
        ),
        TextBeat(
            start=8.12,
            end=9.15,
            eyebrow="SHIV",
            headline="Native speed. Your palette.",
            subline="Built in Rust on Rune — responsive down to the frame.",
        ),
    ),
    badge_beats=(
        BadgeBeat(
            start=0.15,
            end=2.14,
            label="Brass Noir",
            accent_rgb=(201, 164, 76),
            swatch_rgbs=((11, 10, 9), (30, 27, 23), (237, 230, 214), (201, 164, 76)),
            mode_label="Dark",
        ),
        BadgeBeat(
            start=2.15,
            end=2.84,
            label="CompLock",
            accent_rgb=(56, 189, 248),
            swatch_rgbs=((10, 12, 16), (22, 26, 34), (242, 244, 247), (56, 189, 248)),
            mode_label="Dark",
        ),
        BadgeBeat(
            start=2.85,
            end=3.54,
            label="Deadchaps",
            accent_rgb=(155, 114, 248),
            swatch_rgbs=((5, 5, 6), (20, 20, 21), (255, 255, 255), (155, 114, 248)),
            mode_label="Dark",
        ),
        BadgeBeat(
            start=3.55,
            end=4.24,
            label="Statlocker",
            accent_rgb=(105, 231, 153),
            swatch_rgbs=((6, 7, 7), (18, 18, 18), (247, 250, 252), (105, 231, 153)),
            mode_label="Dark",
        ),
        BadgeBeat(
            start=4.25,
            end=6.19,
            label="Cursed Jade",
            accent_rgb=(45, 212, 191),
            swatch_rgbs=((8, 13, 14), (19, 29, 32), (235, 244, 243), (45, 212, 191)),
            mode_label="Dark",
        ),
        BadgeBeat(
            start=6.20,
            end=7.49,
            label="Cursed Jade",
            accent_rgb=(15, 118, 110),
            swatch_rgbs=((226, 236, 233), (249, 252, 251), (16, 32, 30), (15, 118, 110)),
            mode_label="Light",
        ),
        BadgeBeat(
            start=7.50,
            end=9.15,
            label="Cursed Jade",
            accent_rgb=(45, 212, 191),
            swatch_rgbs=((8, 13, 14), (19, 29, 32), (235, 244, 243), (45, 212, 191)),
            mode_label="Dark",
        ),
    ),
    palette_beats=(
        StagePaletteBeat(
            t=0.00,
            bg_top=(14, 13, 12),
            bg_bottom=(9, 8, 8),
            glow_rgb=(78, 60, 24),
            accent_rgb=(201, 164, 76),
        ),
        StagePaletteBeat(
            t=2.15,
            bg_top=(11, 15, 20),
            bg_bottom=(7, 9, 13),
            glow_rgb=(22, 68, 96),
            accent_rgb=(56, 189, 248),
        ),
        StagePaletteBeat(
            t=2.85,
            bg_top=(14, 12, 20),
            bg_bottom=(8, 7, 12),
            glow_rgb=(62, 38, 108),
            accent_rgb=(155, 114, 248),
        ),
        StagePaletteBeat(
            t=3.55,
            bg_top=(10, 15, 13),
            bg_bottom=(7, 10, 9),
            glow_rgb=(26, 78, 48),
            accent_rgb=(105, 231, 153),
        ),
        StagePaletteBeat(
            t=4.25,
            bg_top=(10, 16, 18),
            bg_bottom=(7, 11, 12),
            glow_rgb=(18, 74, 70),
            accent_rgb=(45, 212, 191),
        ),
        StagePaletteBeat(
            t=6.20,
            bg_top=(20, 30, 32),
            bg_bottom=(12, 18, 20),
            glow_rgb=(42, 114, 108),
            accent_rgb=(45, 212, 191),
        ),
        StagePaletteBeat(
            t=7.50,
            bg_top=(10, 16, 18),
            bg_bottom=(7, 11, 12),
            glow_rgb=(18, 74, 70),
            accent_rgb=(45, 212, 191),
        ),
    ),
    cursor_steps=(
        CursorStep(t=0.00, stage_xy=(1280.0, 740.0), visible=False),
        CursorStep(t=0.45, stage_xy=(1240.0, 680.0), visible=True),
        CursorStep(t=1.12, key="settings-theme-popup", after_t=0.2, visible=True),
        CursorStep(t=1.20, key="settings-theme-popup", after_t=0.2, click=True, visible=True),
        CursorStep(t=1.95, stage_xy=(1410.0, 640.0), visible=True),
        CursorStep(t=5.20, stage_xy=(1410.0, 640.0), visible=True),
        CursorStep(t=6.12, key="settings-modes-seg-2", after_t=0.2, visible=True),
        CursorStep(t=6.20, key="settings-modes-seg-2", after_t=0.2, click=True, visible=True),
        CursorStep(t=6.85, key="settings-modes-seg-2", after_t=0.2, visible=True),
        CursorStep(t=7.42, key="settings-modes-seg-1", after_t=0.2, visible=True),
        CursorStep(t=7.50, key="settings-modes-seg-1", after_t=0.2, click=True, visible=True),
        CursorStep(t=8.25, stage_xy=(1290.0, 710.0), visible=False),
    ),
    preview_times=(0.65, 1.90, 2.45, 3.15, 3.85, 4.65, 5.65, 6.65, 7.80, 8.60),
)


DEMOS: dict[str, DemoSpec] = {
    THEME_SWITCH_DEMO.name: THEME_SWITCH_DEMO,
}


def validate_demo_spec(spec: DemoSpec) -> list[str]:
    errors: list[str] = []
    if spec.duration <= 0.0:
        errors.append(f"{spec.name}: duration must be > 0")
    prev_t = -1.0
    for ev in spec.script_events:
        ev_t = float(ev.get("t", -1.0))
        if ev_t < prev_t:
            errors.append(f"{spec.name}: script events not monotonic at t={ev_t}")
        if ev_t < 0.0 or ev_t >= spec.duration:
            errors.append(f"{spec.name}: script event t={ev_t} outside [0, {spec.duration})")
        prev_t = ev_t
    for beat in spec.text_beats:
        if beat.start < 0.0 or beat.end > spec.duration or beat.start >= beat.end:
            errors.append(f"{spec.name}: invalid text beat range [{beat.start}, {beat.end}]")
    for badge in spec.badge_beats:
        if badge.start < 0.0 or badge.end > spec.duration or badge.start >= badge.end:
            errors.append(f"{spec.name}: invalid badge beat range [{badge.start}, {badge.end}]")
    if not spec.palette_beats:
        errors.append(f"{spec.name}: requires at least one StagePaletteBeat")
    return errors


def _resolve_font_spec(pattern: str) -> tuple[str | None, int]:
    fc_match = shutil.which("fc-match")
    if not fc_match:
        return (None, 0)
    try:
        res = subprocess.run(
            [fc_match, "-f", "%{file}\t%{index}\n", pattern],
            capture_output=True,
            text=True,
            check=True,
        )
    except subprocess.SubprocessError:
        return (None, 0)
    line = res.stdout.strip().splitlines()[0] if res.stdout.strip() else ""
    if "\t" not in line:
        return (None, 0)
    path_str, idx_str = line.split("\t", 1)
    if not Path(path_str).is_file():
        return (None, 0)
    try:
        return (path_str, int(idx_str))
    except ValueError:
        return (path_str, 0)


def _load_fonts() -> dict[str, Any]:
    from PIL import ImageFont

    def pick(patterns: tuple[str, ...], size: int) -> Any:
        for pat in patterns:
            path, index = _resolve_font_spec(pat)
            if path is not None:
                try:
                    return ImageFont.truetype(path, size=size, index=index)
                except OSError:
                    continue
        return ImageFont.load_default()

    return {
        "headline": pick(("Inter Display:style=SemiBold", "Inter:style=Bold", "DejaVu Sans:style=Bold"), 46),
        "subline": pick(("Inter:style=Regular", "DejaVu Sans:style=Regular"), 20),
        "eyebrow": pick(("JetBrainsMono NF:style=Medium", "JetBrains Mono:style=Medium", "DejaVu Sans Mono"), 14),
        "badge_title": pick(("Inter:style=SemiBold", "Inter:style=Medium", "DejaVu Sans:style=Bold"), 18),
        "badge_mode": pick(("JetBrainsMono NF:style=Medium", "JetBrains Mono:style=Medium", "DejaVu Sans Mono"), 13),
    }


def _stage_maps(width: int, height: int) -> tuple[Any, Any, Any]:
    import numpy as np

    ys = np.linspace(0.0, 1.0, height, dtype=np.float32)[:, None]
    xs = np.linspace(0.0, 1.0, width, dtype=np.float32)[None, :]

    # Soft studio radial glow centered behind the elevated window stage.
    dx = (xs - 0.50) * 1.15
    dy = (ys - 0.56) * 1.45
    glow = np.exp(-(dx * dx + dy * dy) * 3.8).astype(np.float32)

    # Subtle outer vignette so edges stay calm and cinematic.
    vx = (xs - 0.50) * 1.35
    vy = (ys - 0.50) * 1.35
    vignette = np.clip(1.0 - 0.30 * (vx * vx + vy * vy), 0.65, 1.0).astype(np.float32)

    # Top scrim weight for crisp headline contrast whenever zoomed window travels upward.
    top_scrim = np.clip((0.26 - ys) / 0.10, 0.0, 1.0).astype(np.float32) ** 1.4
    return (ys, glow, vignette, top_scrim)


def _rounded_box_sdf(
    xs: Any,
    ys: Any,
    cx: float,
    cy: float,
    hw: float,
    hh: float,
    radius: float,
) -> Any:
    import numpy as np

    r = max(0.0, min(radius, hw, hh))
    qx = np.abs(xs - cx) - (hw - r)
    qy = np.abs(ys - cy) - (hh - r)
    ox = np.maximum(qx, 0.0)
    oy = np.maximum(qy, 0.0)
    return np.sqrt(ox * ox + oy * oy) + np.minimum(np.maximum(qx, qy), 0.0) - r


def _composite_frame(
    src_img: Any,
    t: float,
    spec: DemoSpec,
    cam_pos: tuple[float, float, float],
    palette: StagePaletteBeat,
    cursor_state: tuple[float, float, float, list[tuple[float, float, float]]],
    fonts: dict[str, Any],
    maps: tuple[Any, Any, Any, Any],
) -> Any:
    import numpy as np
    from PIL import Image, ImageDraw

    ys_norm, glow_map, vignette_map, top_scrim_map = maps
    cx, cy, zoom = cam_pos
    win_x, win_y, win_w, win_h = BASE_WIN_RECT

    # 1. Render palette-matched studio backdrop (fast float32 broadcast in numpy).
    bg_t = np.array(palette.bg_top, dtype=np.float32)
    bg_b = np.array(palette.bg_bottom, dtype=np.float32)
    glow_c = np.array(palette.glow_rgb, dtype=np.float32)

    frame_f = bg_t * (1.0 - ys_norm[:, :, None]) + bg_b * ys_norm[:, :, None]
    frame_f = frame_f + glow_c * glow_map[:, :, None]
    frame_f = frame_f * vignette_map[:, :, None]

    # 2. Project floating app window onto Screen Space.
    scr_x = STAGE_W * 0.5 + (win_x - cx) * zoom
    scr_y = STAGE_H * 0.5 + (win_y - cy) * zoom
    scr_w = win_w * zoom
    scr_h = win_h * zoom
    corner_r = WINDOW_CORNER_RADIUS * zoom

    # Soft studio drop shadow around window bounds (wide pad + Gaussian falloff = zero seam).
    spread = max(34.0 * zoom, 16.0)
    sh_pad = int(math.ceil(spread * 3.5))
    sh_l = max(0, int(math.floor(scr_x - sh_pad)))
    sh_t = max(0, int(math.floor(scr_y + 18.0 * zoom - sh_pad)))
    sh_r = min(STAGE_W, int(math.ceil(scr_x + scr_w + sh_pad)))
    sh_b = min(STAGE_H, int(math.ceil(scr_y + scr_h + 18.0 * zoom + sh_pad)))
    if sh_r > sh_l and sh_b > sh_t:
        xs = np.arange(sh_l, sh_r, dtype=np.float32)[None, :] + 0.5
        ys = np.arange(sh_t, sh_b, dtype=np.float32)[:, None] + 0.5
        sd_sh = _rounded_box_sdf(
            xs,
            ys,
            scr_x + scr_w * 0.5,
            scr_y + scr_h * 0.5 + 18.0 * zoom,
            scr_w * 0.5,
            scr_h * 0.5,
            corner_r,
        )
        d = np.maximum(sd_sh, 0.0) / (spread * 0.65)
        sh_alpha = np.clip(0.54 * np.exp(-0.5 * d * d), 0.0, 0.58)[:, :, None]
        frame_f[sh_t:sh_b, sh_l:sh_r] *= 1.0 - sh_alpha

    # 3. Single-pass subpixel-exact Lanczos sample of visible app region.
    dst_l = max(0, int(math.floor(scr_x)))
    dst_t = max(0, int(math.floor(scr_y)))
    dst_r = min(STAGE_W, int(math.ceil(scr_x + scr_w)))
    dst_b = min(STAGE_H, int(math.ceil(scr_y + scr_h)))
    if dst_r > dst_l and dst_b > dst_t:
        img_w, img_h = src_img.size
        src_l = clamp(((dst_l - scr_x) / scr_w) * img_w, 0.0, float(img_w))
        src_t = clamp(((dst_t - scr_y) / scr_h) * img_h, 0.0, float(img_h))
        src_r = clamp(((dst_r - scr_x) / scr_w) * img_w, src_l, float(img_w))
        src_b = clamp(((dst_b - scr_y) / scr_h) * img_h, src_t, float(img_h))
        if src_r > src_l and src_b > src_t:
            sampled = src_img.resize(
                (dst_r - dst_l, dst_b - dst_t),
                Image.Resampling.LANCZOS,
                box=(src_l, src_t, src_r, src_b),
            )
            win_np = np.asarray(sampled, dtype=np.float32)[:, :, :3]

            xs = np.arange(dst_l, dst_r, dtype=np.float32)[None, :] + 0.5
            ys = np.arange(dst_t, dst_b, dtype=np.float32)[:, None] + 0.5
            sd = _rounded_box_sdf(
                xs,
                ys,
                scr_x + scr_w * 0.5,
                scr_y + scr_h * 0.5,
                scr_w * 0.5,
                scr_h * 0.5,
                corner_r,
            )
            win_alpha = np.clip(0.5 - sd, 0.0, 1.0)[:, :, None]

            # Subtle top-lit rim along the rounded window silhouette.
            top_falloff = np.clip(1.0 - (ys - scr_y) / max(scr_h * 0.45, 1.0), 0.18, 1.0)
            rim = np.clip(1.0 - np.abs(sd + 0.65), 0.0, 1.0) * (0.20 * top_falloff)
            win_np = np.clip(win_np + rim[:, :, None] * 255.0, 0.0, 255.0)

            region = frame_f[dst_t:dst_b, dst_l:dst_r]
            frame_f[dst_t:dst_b, dst_l:dst_r] = region * (1.0 - win_alpha) + win_np * win_alpha

    # 4. Dynamic top scrim when zoom pulls UI closer to the headline band.
    scrim_strength = clamp((zoom - 1.02) / 0.22, 0.08, 0.98)
    scrim_mask = (top_scrim_map * scrim_strength)[:, :, None]
    frame_f = frame_f * (1.0 - scrim_mask) + bg_t * 0.90 * scrim_mask

    # Gentle intro/outro fade to studio ground.
    fade_io = 1.0
    if t < 0.25:
        fade_io = ease_out_cubic(t / 0.25)
    elif t > spec.duration - 0.30:
        fade_io = ease_out_cubic((spec.duration - t) / 0.30)
    if fade_io < 0.999:
        frame_f = bg_b * (1.0 - fade_io) + frame_f * fade_io

    canvas = Image.fromarray(np.clip(frame_f, 0.0, 255.0).astype(np.uint8), mode="RGB").convert("RGBA")

    # 5. Synthetic cursor + click ripples in Screen Space (2x supersampled).
    cur_sx, cur_sy, cur_op, ripples = cursor_state
    overlay = Image.new("RGBA", (STAGE_W, STAGE_H), (0, 0, 0, 0))
    if cur_op > 0.01 or ripples:
        _draw_cursor_and_ripples(overlay, cur_sx, cur_sy, cur_op, ripples, cam_pos, palette.accent_rgb)

    # 6. Top studio headline + subline and active theme pill.
    draw = ImageDraw.Draw(overlay)
    _draw_text_beats(draw, t, spec.text_beats, palette.accent_rgb, fonts)
    _draw_badge_beats(draw, t, spec.badge_beats, fonts)

    composited = Image.alpha_composite(canvas, overlay).convert("RGB")
    return composited


def _to_screen(stage_x: float, stage_y: float, cam_pos: tuple[float, float, float]) -> tuple[float, float]:
    cx, cy, zoom = cam_pos
    return (
        STAGE_W * 0.5 + (stage_x - cx) * zoom,
        STAGE_H * 0.5 + (stage_y - cy) * zoom,
    )


def _draw_cursor_and_ripples(
    overlay: Any,
    cur_sx: float,
    cur_sy: float,
    cur_op: float,
    ripples: list[tuple[float, float, float]],
    cam_pos: tuple[float, float, float],
    accent_rgb: RGB,
) -> None:
    from PIL import Image, ImageDraw

    # Draw ripples directly via 2x supersampled local patch for silky rings.
    for rx, ry, prog in ripples:
        px, py = _to_screen(rx, ry, cam_pos)
        u = ease_out_cubic(prog)
        rad = lerp(6.0, 38.0, u) * math.sqrt(cam_pos[2])
        alpha = int(round((1.0 - u) * 210))
        if alpha <= 2:
            continue
        pad = int(math.ceil(rad + 8.0))
        patch = Image.new("RGBA", (pad * 4, pad * 4), (0, 0, 0, 0))
        pd = ImageDraw.Draw(patch)
        c = pad * 2
        r2 = rad * 2.0
        pd.ellipse((c - r2, c - r2, c + r2, c + r2), outline=(*accent_rgb, alpha), width=5)
        patch_small = patch.resize((pad * 2, pad * 2), Image.Resampling.LANCZOS)
        overlay.alpha_composite(patch_small, (int(round(px - pad)), int(round(py - pad))))

    if cur_op <= 0.02:
        return
    px, py = _to_screen(cur_sx, cur_sy, cam_pos)
    a = int(round(clamp(cur_op, 0.0, 1.0) * 255))
    # Crisp 2x supersampled pointer arrow (64x64 -> 32x32).
    cur_hi = Image.new("RGBA", (72, 72), (0, 0, 0, 0))
    cd = ImageDraw.Draw(cur_hi)
    ox, oy = 12.0, 10.0
    pts = [
        (ox, oy),
        (ox, oy + 40.0),
        (ox + 11.0, oy + 31.0),
        (ox + 18.0, oy + 46.0),
        (ox + 24.0, oy + 43.0),
        (ox + 17.0, oy + 28.0),
        (ox + 30.0, oy + 28.0),
    ]
    shadow_pts = [(x + 2.0, y + 3.0) for x, y in pts]
    cd.polygon(shadow_pts, fill=(0, 0, 0, int(a * 0.45)))
    cd.polygon(pts, fill=(248, 246, 240, a), outline=(18, 17, 16, a), width=3)
    cur_lo = cur_hi.resize((36, 36), Image.Resampling.LANCZOS)
    overlay.alpha_composite(cur_lo, (int(round(px - 6)), int(round(py - 5))))


def _draw_text_beats(
    draw: Any,
    t: float,
    beats: tuple[TextBeat, ...],
    accent_rgb: RGB,
    fonts: dict[str, Any],
) -> None:
    for beat in beats:
        alpha, y_off = beat_alpha_and_offset(t, beat.start, beat.end)
        if alpha <= 0.01:
            continue
        a_main = int(round(alpha * 246))
        a_sub = int(round(alpha * 188))
        a_eye = int(round(alpha * 240))

        # Eyebrow pill/kicker centered above headline.
        eye_y = 32.0 + y_off
        eye_text = beat.eyebrow
        bbox = draw.textbbox((0, 0), eye_text, font=fonts["eyebrow"])
        ew = bbox[2] - bbox[0]
        eh = bbox[3] - bbox[1]
        pill_w = ew + 26
        pill_h = eh + 12
        px0 = (STAGE_W - pill_w) * 0.5
        py0 = eye_y
        draw.rounded_rectangle(
            (px0, py0, px0 + pill_w, py0 + pill_h),
            radius=pill_h * 0.5,
            fill=(accent_rgb[0], accent_rgb[1], accent_rgb[2], int(round(alpha * 34))),
            outline=(accent_rgb[0], accent_rgb[1], accent_rgb[2], int(round(alpha * 125))),
            width=1,
        )
        draw.text(
            (STAGE_W * 0.5, py0 + pill_h * 0.5 - 1),
            eye_text,
            font=fonts["eyebrow"],
            fill=(*accent_rgb, a_eye),
            anchor="mm",
        )

        # Headline.
        hl_y = 74.0 + y_off
        draw.text(
            (STAGE_W * 0.5, hl_y + 2.0),
            beat.headline,
            font=fonts["headline"],
            fill=(0, 0, 0, int(round(alpha * 110))),
            anchor="mt",
        )
        draw.text(
            (STAGE_W * 0.5, hl_y),
            beat.headline,
            font=fonts["headline"],
            fill=(244, 241, 234, a_main),
            anchor="mt",
        )

        if beat.subline:
            draw.text(
                (STAGE_W * 0.5, hl_y + 56.0),
                beat.subline,
                font=fonts["subline"],
                fill=(186, 184, 178, a_sub),
                anchor="mt",
            )


def _draw_badge_beats(
    draw: Any,
    t: float,
    badges: tuple[BadgeBeat, ...],
    fonts: dict[str, Any],
) -> None:
    for badge in badges:
        if t < badge.start or t > badge.end:
            continue
        in_u = ease_out_cubic(clamp((t - badge.start) / 0.16, 0.0, 1.0))
        out_u = ease_out_cubic(clamp((badge.end - t) / 0.14, 0.0, 1.0)) if badge.end - t < 0.14 else 1.0
        alpha = min(in_u, out_u)
        if alpha <= 0.02:
            continue

        sw_w = 44
        sw_h = 20
        title_box = draw.textbbox((0, 0), badge.label, font=fonts["badge_title"])
        mode_box = draw.textbbox((0, 0), badge.mode_label.upper(), font=fonts["badge_mode"])
        tw = title_box[2] - title_box[0]
        mw = mode_box[2] - mode_box[0]

        pill_w = 18 + sw_w + 12 + tw + 14 + mw + 18
        pill_h = 44
        x1 = STAGE_W - 44
        y1 = STAGE_H - 36
        x0 = x1 - pill_w
        y0 = y1 - pill_h + (1.0 - in_u) * 8.0

        a_bg = int(round(alpha * 224))
        a_bd = int(round(alpha * 145))
        draw.rounded_rectangle(
            (x0, y0, x1, y0 + pill_h),
            radius=12,
            fill=(16, 16, 18, a_bg),
            outline=(badge.accent_rgb[0], badge.accent_rgb[1], badge.accent_rgb[2], a_bd),
            width=1,
        )

        # 4-band theme swatch.
        sx = x0 + 16
        sy = y0 + (pill_h - sw_h) * 0.5
        widths = (13, 9, 13, 9)
        cur_x = sx
        for band_rgb, bw in zip(badge.swatch_rgbs, widths):
            draw.rectangle(
                (cur_x, sy, cur_x + bw, sy + sw_h),
                fill=(*band_rgb, int(round(alpha * 255))),
            )
            cur_x += bw
        draw.rounded_rectangle(
            (sx, sy, sx + sw_w, sy + sw_h),
            radius=4,
            outline=(255, 255, 255, int(round(alpha * 70))),
            width=1,
        )

        tx = sx + sw_w + 12
        ty = y0 + pill_h * 0.5
        draw.text(
            (tx, ty),
            badge.label,
            font=fonts["badge_title"],
            fill=(244, 241, 234, int(round(alpha * 245))),
            anchor="lm",
        )

        mx = tx + tw + 12
        draw.rounded_rectangle(
            (mx, y0 + 10, mx + mw + 14, y0 + pill_h - 10),
            radius=6,
            fill=(*badge.accent_rgb, int(round(alpha * 38))),
        )
        draw.text(
            (mx + 7, ty),
            badge.mode_label.upper(),
            font=fonts["badge_mode"],
            fill=(*badge.accent_rgb, int(round(alpha * 240))),
            anchor="lm",
        )


def _ffmpeg_cmd(out_path: Path, fps: int, codec: str) -> list[str]:
    common = [
        "ffmpeg",
        "-hide_banner",
        "-loglevel",
        "error",
        "-nostdin",
        "-y",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "rgb24",
        "-s",
        f"{STAGE_W}x{STAGE_H}",
        "-r",
        str(fps),
        "-i",
        "-",
    ]
    if codec == "vp9":
        return [
            *common,
            "-c:v",
            "libvpx-vp9",
            "-crf",
            "24",
            "-b:v",
            "0",
            "-row-mt",
            "1",
            "-deadline",
            "good",
            "-cpu-used",
            "2",
            "-pix_fmt",
            "yuv420p",
            "-colorspace",
            "bt709",
            "-color_primaries",
            "bt709",
            "-color_trc",
            "bt709",
            str(out_path),
        ]
    return [
        *common,
        "-c:v",
        "libx264",
        "-preset",
        "slow",
        "-crf",
        "17",
        "-pix_fmt",
        "yuv420p",
        "-colorspace",
        "bt709",
        "-color_primaries",
        "bt709",
        "-color_trc",
        "bt709",
        "-movflags",
        "+faststart",
        str(out_path),
    ]


def _spawn_encoders(paths_and_codecs: list[tuple[Path, str]], fps: int) -> list[subprocess.Popen[bytes]]:
    procs: list[subprocess.Popen[bytes]] = []
    for out_path, codec in paths_and_codecs:
        out_path.parent.mkdir(parents=True, exist_ok=True)
        proc = subprocess.Popen(_ffmpeg_cmd(out_path, fps, codec), stdin=subprocess.PIPE)
        procs.append(proc)
    return procs


def _capture_rune_frames(
    binary: Path,
    spec: DemoSpec,
    fps: int,
    work_dir: Path,
) -> tuple[list[Path], TraceIndex]:
    frames_dir = work_dir / "raw_frames"
    frames_dir.mkdir(parents=True, exist_ok=True)
    script_path = work_dir / "script.json"
    trace_path = work_dir / "trace.jsonl"
    script_path.write_text(json.dumps(list(spec.script_events), indent=2), encoding="utf-8")

    env = os.environ.copy()
    xdg_root = work_dir / "xdg"
    for var, sub in (("XDG_CONFIG_HOME", "config"), ("XDG_CACHE_HOME", "cache"), ("XDG_DATA_HOME", "data")):
        p = xdg_root / sub
        p.mkdir(parents=True, exist_ok=True)
        env[var] = str(p)

    cmd = [
        str(binary),
        "--scene",
        spec.scene,
        "--size",
        f"{spec.app_size[0]}x{spec.app_size[1]}",
        "--scale",
        str(spec.app_scale),
        "--fps",
        str(fps),
        "--duration",
        f"{spec.duration:.3f}",
        "--script",
        str(script_path),
        "--trace",
        str(trace_path),
        "--out",
        str(frames_dir),
    ]
    subprocess.run(cmd, env=env, check=True)
    frame_paths = sorted(frames_dir.glob("frame_*.png"))
    if not frame_paths:
        raise RuntimeError(f"Rune produced no PNG frames in {frames_dir}")
    trace = TraceIndex.from_jsonl(trace_path)
    return (frame_paths, trace)


def render_demo(
    spec: DemoSpec,
    binary: Path,
    out_dir: Path,
    *,
    fps: int = DEFAULT_FPS,
    emit_mp4: bool = False,
    preview_dir: Path | None = None,
) -> list[Path]:
    from PIL import Image

    if not binary.is_file():
        raise FileNotFoundError(
            f"shiv binary not found at {binary} (build with `cargo build --profile dev-fast -p shiv-rune`)"
        )
    errors = validate_demo_spec(spec)
    if errors:
        raise ValueError("; ".join(errors))

    out_dir.mkdir(parents=True, exist_ok=True)
    if preview_dir is not None:
        preview_dir.mkdir(parents=True, exist_ok=True)

    outputs: list[tuple[Path, str]] = [(out_dir / f"shiv-{spec.name}.webm", "vp9")]
    if emit_mp4:
        outputs.append((out_dir / f"shiv-{spec.name}.mp4", "h264"))

    with tempfile.TemporaryDirectory(prefix=f"shiv-demo-{spec.name}-") as tmp:
        work_dir = Path(tmp)
        print(f"[{spec.name}] capturing {spec.duration:.1f}s @ {fps}fps via {binary.name}...", flush=True)
        frame_paths, trace = _capture_rune_frames(binary, spec, fps, work_dir)
        camera = build_camera_track(spec, trace)
        cursor = CursorTrack.from_steps(spec.cursor_steps, trace, spec.app_size, BASE_WIN_RECT)
        fonts = _load_fonts()
        maps = _stage_maps(STAGE_W, STAGE_H)

        preview_indices: dict[int, float] = {}
        for pt in spec.preview_times:
            idx = max(0, min(len(frame_paths) - 1, int(round(pt * fps))))
            preview_indices[idx] = pt

        procs = _spawn_encoders(outputs, fps)
        try:
            total = len(frame_paths)
            for idx, frame_path in enumerate(frame_paths):
                t = idx / fps
                with Image.open(frame_path) as src_img:
                    src_rgb = src_img.convert("RGB")
                    composited = _composite_frame(
                        src_rgb,
                        t,
                        spec,
                        camera.sample(t),
                        sample_palette(spec.palette_beats, t),
                        cursor.sample(t),
                        fonts,
                        maps,
                    )
                if idx in preview_indices and preview_dir is not None:
                    pt = preview_indices[idx]
                    composited.save(preview_dir / f"{spec.name}-t{pt:05.2f}.png")
                raw_bytes = composited.tobytes()
                for proc in procs:
                    assert proc.stdin is not None
                    proc.stdin.write(raw_bytes)
                if (idx + 1) % max(1, fps) == 0 or idx + 1 == total:
                    print(f"[{spec.name}] composited {idx + 1}/{total} frames", flush=True)
        finally:
            for proc in procs:
                if proc.stdin is not None and not proc.stdin.closed:
                    proc.stdin.close()

        for (out_path, _), proc in zip(outputs, procs):
            rc = proc.wait()
            if rc != 0:
                raise RuntimeError(f"ffmpeg exited with {rc} writing {out_path}")

    return [p for p, _ in outputs]


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "--demo",
        default="theme-switch",
        help="Demo clip name to render (default: theme-switch)",
    )
    parser.add_argument(
        "--list",
        action="store_true",
        help="List available demo presets and exit",
    )
    parser.add_argument(
        "--bin",
        type=Path,
        default=None,
        help="Path to built shiv dev-fast binary (requires debug_assertions tooling)",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=DEFAULT_OUT,
        help=f"Output directory (default: {DEFAULT_OUT})",
    )
    parser.add_argument(
        "--fps",
        type=int,
        default=DEFAULT_FPS,
        help=f"Frame rate (default: {DEFAULT_FPS})",
    )
    parser.add_argument(
        "--mp4",
        action="store_true",
        help="Also encode H.264 MP4 alongside VP9 WebM",
    )
    parser.add_argument(
        "--preview-dir",
        type=Path,
        default=None,
        help="Optional directory to save composited PNG keyframe previews",
    )
    args = parser.parse_args(argv)

    if args.list:
        for name, spec in DEMOS.items():
            print(f"{name:16s} {spec.duration:4.1f}s  {spec.description}")
        return 0

    if args.demo not in DEMOS:
        avail = ", ".join(sorted(DEMOS))
        print(f"unknown demo {args.demo!r} (available: {avail})", file=sys.stderr)
        return 2

    binary = args.bin if args.bin is not None else default_binary()
    written = render_demo(
        DEMOS[args.demo],
        binary,
        args.out,
        fps=args.fps,
        emit_mp4=args.mp4,
        preview_dir=args.preview_dir,
    )
    for p in written:
        size_kb = p.stat().st_size / 1024.0
        print(f"wrote {p} ({size_kb:.1f} KiB)", flush=True)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
