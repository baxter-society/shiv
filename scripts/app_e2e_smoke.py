#!/usr/bin/env python3
"""Black-box E2E smoke suite against the compiled Shiv release binary.

Covers:
1. ELF hygiene (`readelf -d`): no `libwgpu_native`, `libvulkan`, `libEGL`,
   `libGLESv2`, or `libarchive` in `DT_NEEDED`, binary size <= 25 MiB.
2. 14-scene headless Software-EGL render smoke (`LIBGL_ALWAYS_SOFTWARE=1`),
   checking valid 1440x810 PNG, non-blank variance/luma (`browse-light` brighter
   than `browse-brass`), zero `MESA-EGL: warning:`, zero panic/segfault, < 15s each.
3. Live CLI & security lifecycle (install, list, conflicts, disable/enable/remove,
   profiles export/import/switch, repair, traversal/symlink/http/invalid-flag).
4. Real `AF_UNIX` single-instance deep-link forwarding (`<bin> deadlock-mod-manager:...`).
"""

from __future__ import annotations

import argparse
import json
import os
import re
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import zipfile
import zlib
from pathlib import Path

EXPECTED_W = 1440
EXPECTED_H = 810
MAX_BINARY_BYTES = 25 * 1024 * 1024
FORBIDDEN_NEEDED = (
    "libwgpu_native",
    "libvulkan",
    "libEGL",
    "libGLESv2",
    "libarchive",
)

SMOKE_SCENES = (
    "browse-brass",
    "browse-light",
    "browse-detail",
    "installed",
    "installed-reorder",
    "crosshair",
    "complock-brass",
    "complock-zh",
    "gameinfo",
    "repair",
    "profiles",
    "profiles-share",
    "activity",
    "settings-theme-picker",
)

MINIMAL_GAMEINFO = """\
"GameInfo"
{
    game "citadel"
    FileSystem
    {
        SearchPaths
        {
            Game citadel/addons
            Game citadel
        }
    }
    ConVars
    {
        "fps_max" "240"
    }
}
"""

MINIMAL_STEAM_INF = "ClientVersion=5500\nServerVersion=5500\nPatchVersion=5500\nProductName=citadel\nappID=1422450\n"


def minimal_vpk(payload: bytes = b"shiv-e2e") -> bytes:
    header = struct.pack("<IIIIIII", 0x55AA1234, 2, 1, 0, 0, 48, 0)
    return header + b"\x00" + payload


def make_zip_bytes(entries: list[tuple[str, bytes, int]]) -> bytes:
    buf = bytearray()
    cd = bytearray()
    for name, payload, ext_attrs in entries:
        nb = name.encode("utf-8")
        crc = zlib.crc32(payload) & 0xFFFFFFFF
        local_off = len(buf)
        buf += struct.pack("<IHHHHHIIIHH", 0x04034B50, 20, 0, 0, 0, 0, crc, len(payload), len(payload), len(nb), 0)
        buf += nb + payload
        cd += struct.pack(
            "<IHHHHHHIIIHHHHHII",
            0x02014B50, 0x031E, 20, 0, 0, 0, 0, crc, len(payload), len(payload),
            len(nb), 0, 0, 0, 0, ext_attrs, local_off,
        )
        cd += nb
    cd_off = len(buf)
    eocd = struct.pack("<IHHHHIIH", 0x06054B50, 0, 0, len(entries), len(entries), len(cd), cd_off, 0)
    return bytes(buf + cd + eocd)


def make_sandbox_env(root: Path, runtime_dir: Path | None = None) -> dict[str, str]:
    home = root / "home"
    cfg = root / "config"
    cache = root / "cache"
    rt = runtime_dir or (root / "run")
    for d in (home, cfg, cache, rt):
        d.mkdir(parents=True, exist_ok=True)
    env = {
        "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
        "HOME": str(home),
        "XDG_CONFIG_HOME": str(cfg),
        "XDG_CACHE_HOME": str(cache),
        "XDG_RUNTIME_DIR": str(rt),
        "LANG": "C.UTF-8",
        "LC_ALL": "C.UTF-8",
        "SHIV_TEST_BLOCK_HOST_OPEN": "1",
    }
    if "LD_LIBRARY_PATH" in os.environ:
        env["LD_LIBRARY_PATH"] = os.environ["LD_LIBRARY_PATH"]
    return env


def make_fake_game(root: Path, cfg_dir: Path) -> Path:
    game = root / "deadlock"
    citadel = game / "game" / "citadel"
    (citadel / "addons").mkdir(parents=True, exist_ok=True)
    (citadel / "cfg").mkdir(parents=True, exist_ok=True)
    (citadel / "gameinfo.gi").write_text(MINIMAL_GAMEINFO, encoding="utf-8")
    (citadel / "steam.inf").write_text(MINIMAL_STEAM_INF, encoding="utf-8")
    (cfg_dir / "shiv").mkdir(parents=True, exist_ok=True)
    (cfg_dir / "shiv" / "settings.json").write_text(
        json.dumps({"game_path_override": str(game)}, indent=2) + "\n",
        encoding="utf-8",
    )
    return game


def png_dims_and_luma(png_path: Path, tmp_dir: Path) -> tuple[int, int, float, float]:
    raw = png_path.read_bytes()
    if raw[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError(f"{png_path}: invalid PNG signature")
    w, h = struct.unpack(">II", raw[16:24])
    webp = tmp_dir / f"{png_path.stem}.webp"
    ppm = tmp_dir / f"{png_path.stem}.ppm"
    subprocess.run(["cwebp", "-quiet", "-lossless", str(png_path), "-o", str(webp)], check=True)
    subprocess.run(["dwebp", "-quiet", str(webp), "-ppm", "-o", str(ppm)], check=True)
    data = ppm.read_bytes()
    pos = 2
    tokens: list[bytes] = []
    while len(tokens) < 3:
        while data[pos] in b" \t\r\n":
            pos += 1
        if data[pos] == ord("#"):
            while data[pos] != ord("\n"):
                pos += 1
            continue
        start = pos
        while data[pos] not in b" \t\r\n#":
            pos += 1
        tokens.append(data[start:pos])
    pos += 1
    pixels = data[pos:]
    total = 0.0
    total_sq = 0.0
    count = 0
    for i in range(0, len(pixels), 24):
        y = 0.2126 * pixels[i] + 0.7152 * pixels[i + 1] + 0.0722 * pixels[i + 2]
        total += y
        total_sq += y * y
        count += 1
    mean = total / max(count, 1)
    var = max((total_sq / max(count, 1)) - (mean * mean), 0.0)
    return w, h, mean, var ** 0.5


def check_binary_hygiene(binary: Path) -> None:
    size = binary.stat().st_size
    assert size <= MAX_BINARY_BYTES, f"binary too large: {size / (1024 * 1024):.2f} MiB > 25 MiB"
    res = subprocess.run(["readelf", "-d", str(binary)], capture_output=True, text=True, check=True)
    needed = re.findall(r"Shared library: \[([^\]]+)\]", res.stdout)
    bad = [lib for lib in needed if any(lib.startswith(p) for p in FORBIDDEN_NEEDED)]
    assert not bad, f"forbidden DT_NEEDED libraries: {bad}"
    print(f"PASS hygiene: {size / (1024 * 1024):.2f} MiB, DT_NEEDED clean ({len(needed)} libs)")


def check_headless_scenes(binary: Path, root: Path) -> None:
    env = make_sandbox_env(root / "render")
    env["LIBGL_ALWAYS_SOFTWARE"] = "1"
    shot_dir = root / "shots"
    shot_dir.mkdir(parents=True, exist_ok=True)
    lumas: dict[str, float] = {}
    with tempfile.TemporaryDirectory(prefix="shiv-e2e-luma-") as td:
        tmp_dir = Path(td)
        for scene in SMOKE_SCENES:
            out_png = shot_dir / f"{scene}.png"
            t0 = time.monotonic()
            proc = subprocess.run(
                [str(binary), "--scene", scene, "--size", f"{EXPECTED_W}x{EXPECTED_H}", "--headless-render", str(out_png), "--frames", "2"],
                env=env,
                capture_output=True,
                text=True,
                timeout=30,
            )
            dt = time.monotonic() - t0
            combined = proc.stdout + "\n" + proc.stderr
            assert proc.returncode == 0, f"{scene}: rc={proc.returncode} stderr={proc.stderr.strip()}"
            assert "MESA-EGL: warning:" not in combined, f"{scene}: unexpected MESA-EGL warning"
            assert "panic" not in combined.lower() and "segmentation fault" not in combined.lower(), f"{scene}: crash text"
            assert dt < 15.0, f"{scene}: too slow ({dt:.2f}s >= 15s)"
            w, h, mean, std = png_dims_and_luma(out_png, tmp_dir)
            assert (w, h) == (EXPECTED_W, EXPECTED_H), f"{scene}: bad size {w}x{h}"
            assert 8.0 <= mean <= 248.0, f"{scene}: bad mean luma {mean:.1f}"
            assert std >= 5.0, f"{scene}: blank/flat frame (std={std:.1f})"
            lumas[scene] = mean
    assert lumas["browse-light"] > lumas["browse-brass"], (
        f"theme polarity broken: browse-light={lumas['browse-light']:.1f} <= browse-brass={lumas['browse-brass']:.1f}"
    )
    print(f"PASS scenes: {len(SMOKE_SCENES)}/{len(SMOKE_SCENES)} rendered (zero MESA warnings, light={lumas['browse-light']:.1f} > dark={lumas['browse-brass']:.1f})")


def run_cli(binary: Path, env: dict[str, str], args: list[str]) -> subprocess.CompletedProcess[str]:
    return subprocess.run([str(binary), *args], env=env, capture_output=True, text=True, timeout=20)


def check_cli_lifecycle(binary: Path, root: Path) -> None:
    cli_root = root / "cli"
    env = make_sandbox_env(cli_root)
    game = make_fake_game(cli_root, cli_root / "config")
    fx = cli_root / "fixtures"
    fx.mkdir(parents=True, exist_ok=True)
    vpk_a = fx / "alpha.vpk"
    vpk_a.write_bytes(minimal_vpk(b"alpha"))
    zip_b = fx / "beta.zip"
    with zipfile.ZipFile(zip_b, "w") as zf:
        zf.writestr("pak01_dir.vpk", minimal_vpk(b"beta"))
    bad_trav = fx / "trav.zip"
    bad_trav.write_bytes(make_zip_bytes([("../evil.vpk", b"x", 0x81A40000)]))
    bad_sym = fx / "sym.zip"
    bad_sym.write_bytes(make_zip_bytes([("link.vpk", b"/etc/passwd", 0xA1FF0000)]))

    assert run_cli(binary, env, ["status"]).returncode == 0
    assert run_cli(binary, env, ["--not-a-real-flag"]).returncode == 2
    assert run_cli(binary, env, ["install", str(vpk_a)]).returncode == 0
    assert run_cli(binary, env, ["install", str(zip_b)]).returncode == 0
    lst = run_cli(binary, env, ["list"])
    assert lst.returncode == 0 and "alpha" in lst.stdout.lower() and "beta" in lst.stdout.lower(), lst.stdout
    assert run_cli(binary, env, ["list", "--conflicts"]).returncode == 0
    assert run_cli(binary, env, ["install", str(bad_trav)]).returncode != 0
    assert run_cli(binary, env, ["install", str(bad_sym)]).returncode != 0
    assert run_cli(binary, env, ["install", "http://evil.example/mod.vpk"]).returncode != 0

    addons = game / "game" / "citadel" / "addons"
    sidecars = sorted((addons / ".shiv").glob("*.json"))
    assert len(sidecars) == 2, f"expected 2 sidecars, got {sidecars}"
    mod_id = json.loads(sidecars[0].read_text(encoding="utf-8"))["mod_id"]
    assert run_cli(binary, env, ["disable", mod_id]).returncode == 0
    assert run_cli(binary, env, ["enable", mod_id]).returncode == 0

    code_res = run_cli(binary, env, ["profile", "export-code", "default", "--include-gameinfo"])
    assert code_res.returncode == 0 and "mp1:" in code_res.stdout, code_res.stdout
    bundle = fx / "p.modprofile.json"
    assert run_cli(binary, env, ["profile", "export-file", "default", str(bundle), "--include-gameinfo"]).returncode == 0
    assert bundle.is_file()
    assert run_cli(binary, env, ["profile", "import", str(bundle), "--name", "Cloned"]).returncode == 0
    plist = run_cli(binary, env, ["profiles", "list"])
    assert plist.returncode == 0 and "Cloned" in plist.stdout, plist.stdout
    assert run_cli(binary, env, ["profiles", "switch", "default"]).returncode == 0

    assert run_cli(binary, env, ["repair"]).returncode == 0
    assert run_cli(binary, env, ["repair", "--apply"]).returncode == 0
    assert run_cli(binary, env, ["remove", mod_id]).returncode == 0
    print("PASS cli: lifecycle, profiles, repair, and security rejections verified")


def check_single_instance_ipc(binary: Path, root: Path) -> None:
    rt = Path(tempfile.mkdtemp(prefix="shiv-ipc-"))
    try:
        sock_path = rt / "shiv-instance.sock"
        received: list[bytes] = []
        ready = threading.Event()
        srv = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        srv.bind(str(sock_path))
        srv.listen(1)
        srv.settimeout(5.0)

        def accept_one() -> None:
            ready.set()
            try:
                conn, _ = srv.accept()
                with conn:
                    conn.settimeout(3.0)
                    chunks: list[bytes] = []
                    while True:
                        data = conn.recv(4096)
                        if not data:
                            break
                        chunks.append(data)
                    received.append(b"".join(chunks))
            finally:
                srv.close()

        th = threading.Thread(target=accept_one, daemon=True)
        th.start()
        ready.wait(timeout=2.0)

        uri = "deadlock-mod-manager:https://gamebanana.com/dl/424242"
        env = make_sandbox_env(root / "ipc", runtime_dir=rt)
        t0 = time.monotonic()
        proc = subprocess.run([str(binary), uri], env=env, capture_output=True, text=True, timeout=5)
        dt = time.monotonic() - t0
        th.join(timeout=3.0)
        assert proc.returncode == 0, f"IPC forward failed rc={proc.returncode} err={proc.stderr}"
        assert dt < 3.0, f"IPC forward slow ({dt:.2f}s)"
        payload = b"".join(received).decode("utf-8", errors="replace").strip()
        assert payload == uri, f"expected {uri!r}, got {payload!r}"
        print(f"PASS ipc: single-instance AF_UNIX forwarded URI in {dt * 1000:.0f} ms")
    finally:
        for p in rt.glob("*"):
            p.unlink(missing_ok=True)
        rt.rmdir()


def main() -> int:
    parser = argparse.ArgumentParser(description="Black-box E2E smoke test for compiled Shiv binary.")
    parser.add_argument("--bin", type=Path, default=Path("target/shiv"))
    parser.add_argument("--skip-binary-hygiene", action="store_true")
    args = parser.parse_args()
    binary = args.bin.resolve()
    if not binary.is_file():
        print(f"FAIL: binary not found: {binary}", file=sys.stderr)
        return 1
    if not args.skip_binary_hygiene:
        check_binary_hygiene(binary)
    with tempfile.TemporaryDirectory(prefix="shiv-e2e-") as td:
        root = Path(td)
        check_headless_scenes(binary, root)
        check_cli_lifecycle(binary, root)
        check_single_instance_ipc(binary, root)
    print("App E2E smoke suite passed.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
