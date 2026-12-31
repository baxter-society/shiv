#!/usr/bin/env python3
"""Visual regression gate for Shiv's 8 canonical Brass Noir screenshots.

Uses only Python stdlib + `libwebp` (`dwebp`/`cwebp`) so it runs identically
in `devenv shell`, Nix builds, and GitHub Actions with zero pip dependencies.
"""

from __future__ import annotations

import argparse
import math
import subprocess
import sys
import tempfile
from pathlib import Path

EXPECTED_W = 1440
EXPECTED_H = 810

CANONICAL_SCENES: list[tuple[str, str]] = [
    ("shiv-complock", "complock-brass"),
    ("shiv-browse", "browse-brass"),
    ("shiv-installed", "installed"),
    ("shiv-profiles", "profiles"),
    ("shiv-profiles-share", "profiles-share"),
    ("shiv-performance", "gameinfo"),
    ("shiv-crosshair", "crosshair"),
    ("shiv-settings", "settings-theme-picker"),
]


def parse_ppm_p6(data: bytes) -> tuple[int, int, bytes]:
    if not data.startswith(b"P6"):
        raise ValueError("expected binary PPM (P6)")
    pos = 2
    n = len(data)
    tokens: list[bytes] = []
    while len(tokens) < 3:
        while pos < n and data[pos] in b" \t\r\n":
            pos += 1
        if pos < n and data[pos] == ord("#"):
            while pos < n and data[pos] != ord("\n"):
                pos += 1
            continue
        start = pos
        while pos < n and data[pos] not in b" \t\r\n#":
            pos += 1
        if start == pos:
            raise ValueError("truncated PPM header")
        tokens.append(data[start:pos])
    if pos < n and data[pos] in b" \t\r\n":
        pos += 1
    w, h, maxval = int(tokens[0]), int(tokens[1]), int(tokens[2])
    if maxval != 255:
        raise ValueError(f"unsupported PPM maxval {maxval}")
    pixels = data[pos:]
    if len(pixels) != w * h * 3:
        raise ValueError(f"PPM payload mismatch: got {len(pixels)}, expected {w * h * 3}")
    return w, h, pixels


def decode_image_rgb(path: Path, tmp_dir: Path) -> tuple[int, int, bytes]:
    suffix = path.suffix.lower()
    if suffix == ".ppm":
        return parse_ppm_p6(path.read_bytes())
    if suffix == ".webp":
        webp_path = path
    elif suffix == ".png":
        webp_path = tmp_dir / f"{path.stem}.lossless.webp"
        subprocess.run(
            ["cwebp", "-quiet", "-lossless", str(path), "-o", str(webp_path)],
            check=True,
        )
    else:
        raise ValueError(f"unsupported image format: {path}")
    ppm_path = tmp_dir / f"{path.stem}.{webp_path.stat().st_size}.ppm"
    subprocess.run(
        ["dwebp", "-quiet", str(webp_path), "-ppm", "-o", str(ppm_path)],
        check=True,
    )
    return parse_ppm_p6(ppm_path.read_bytes())


def image_luma_stats(pixels: bytes) -> tuple[float, float]:
    # Sample every 4th pixel for fast exact-enough brightness/variance guard.
    stride = 12
    total = 0.0
    total_sq = 0.0
    count = 0
    for i in range(0, len(pixels), stride):
        y = 0.2126 * pixels[i] + 0.7152 * pixels[i + 1] + 0.0722 * pixels[i + 2]
        total += y
        total_sq += y * y
        count += 1
    mean = total / max(count, 1)
    var = max((total_sq / max(count, 1)) - (mean * mean), 0.0)
    return mean, math.sqrt(var)


def compare_rgb(base: bytes, cand: bytes, pixel_tol: int) -> tuple[float, float]:
    # Sample every 2nd pixel across full 1440x810 frame (~583k pixels) for speed + precision.
    n_channels = len(base)
    stride = 6
    diff_sum = 0
    changed = 0
    samples = 0
    for i in range(0, n_channels, stride):
        dr = abs(base[i] - cand[i])
        dg = abs(base[i + 1] - cand[i + 1])
        db = abs(base[i + 2] - cand[i + 2])
        diff_sum += dr + dg + db
        if dr > pixel_tol or dg > pixel_tol or db > pixel_tol:
            changed += 1
        samples += 1
    mean_abs_diff = diff_sum / max(samples * 3, 1)
    changed_pct = (changed * 100.0) / max(samples, 1)
    return mean_abs_diff, changed_pct


def find_candidate(out_dir: Path, name: str) -> Path | None:
    png = out_dir / f"{name}.png"
    if png.is_file():
        return png
    webp = out_dir / f"{name}.webp"
    if webp.is_file():
        return webp
    return None


def render_scenes(binary: Path, out_dir: Path) -> None:
    out_dir.mkdir(parents=True, exist_ok=True)
    for name, scene in CANONICAL_SCENES:
        out_png = out_dir / f"{name}.png"
        subprocess.run(
            [
                str(binary),
                "--scene",
                scene,
                "--size",
                f"{EXPECTED_W}x{EXPECTED_H}",
                "--headless-render",
                str(out_png),
                "--frames",
                "4",
            ],
            check=True,
        )


def parse_args() -> argparse.Namespace:
    p = argparse.ArgumentParser(description="Check canonical Shiv screenshots against baselines.")
    p.add_argument("--bin", type=Path, default=Path("target/shiv"))
    p.add_argument("--baseline-dir", type=Path, default=Path("docs/assets"))
    p.add_argument("--out-dir", type=Path, default=Path("target/shots-verify"))
    p.add_argument("--render", action="store_true", help="Render scenes with --bin before comparing.")
    p.add_argument("--max-mean-diff", type=float, default=8.0)
    p.add_argument("--max-changed-pct", type=float, default=6.0)
    p.add_argument("--pixel-tol", type=int, default=16)
    p.add_argument("--min-luma", type=float, default=10.0)
    p.add_argument("--max-luma", type=float, default=245.0)
    p.add_argument("--min-stddev", type=float, default=5.0)
    return p.parse_args()


def check_one(
    name: str,
    args: argparse.Namespace,
    tmp_dir: Path,
) -> tuple[bool, str]:
    base_path = args.baseline_dir / f"{name}.webp"
    if not base_path.is_file():
        return False, f"FAIL {name}: missing baseline {base_path}"
    cand_path = find_candidate(args.out_dir, name)
    if cand_path is None:
        return False, f"FAIL {name}: missing rendered candidate in {args.out_dir}"

    bw, bh, base_rgb = decode_image_rgb(base_path, tmp_dir)
    cw, ch, cand_rgb = decode_image_rgb(cand_path, tmp_dir)
    if (bw, bh) != (EXPECTED_W, EXPECTED_H):
        return False, f"FAIL {name}: baseline size {bw}x{bh} != {EXPECTED_W}x{EXPECTED_H}"
    if (cw, ch) != (EXPECTED_W, EXPECTED_H):
        return False, f"FAIL {name}: candidate size {cw}x{ch} != {EXPECTED_W}x{EXPECTED_H}"

    luma, stddev = image_luma_stats(cand_rgb)
    mean_diff, changed_pct = compare_rgb(base_rgb, cand_rgb, args.pixel_tol)

    reasons: list[str] = []
    if luma < args.min_luma or luma > args.max_luma:
        reasons.append(f"luma {luma:.1f} outside [{args.min_luma:.1f}, {args.max_luma:.1f}]")
    if stddev < args.min_stddev:
        reasons.append(f"stddev {stddev:.1f} < {args.min_stddev:.1f} (blank/flat frame)")
    if mean_diff > args.max_mean_diff:
        reasons.append(f"mean_diff {mean_diff:.2f} > {args.max_mean_diff:.2f}")
    if changed_pct > args.max_changed_pct:
        reasons.append(f"changed {changed_pct:.2f}% > {args.max_changed_pct:.2f}%")

    metrics = f"luma={luma:.1f} std={stddev:.1f} diff={mean_diff:.2f} chg={changed_pct:.2f}%"
    if reasons:
        return False, f"FAIL {name}: {metrics} ({'; '.join(reasons)})"
    return True, f"PASS {name}: {metrics}"


def main() -> int:
    args = parse_args()
    if args.render:
        render_scenes(args.bin, args.out_dir)

    failures = 0
    with tempfile.TemporaryDirectory(prefix="shiv-shot-check-") as td:
        tmp_dir = Path(td)
        for name, _ in CANONICAL_SCENES:
            ok, line = check_one(name, args, tmp_dir)
            print(line)
            if not ok:
                failures += 1
    if failures:
        print(f"Screenshot gate failed: {failures}/{len(CANONICAL_SCENES)} scene(s) regressed.")
        return 1
    print(f"Screenshot gate passed: {len(CANONICAL_SCENES)}/{len(CANONICAL_SCENES)} scenes within bounds.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
