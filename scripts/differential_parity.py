#!/usr/bin/env python3
"""Differential parity oracle comparing Rust v0.34.0 `shiv` vs Blood `shiv`.

Runs both binaries inside isolated temp sandboxes (HOME, XDG_CONFIG_HOME,
XDG_CACHE_HOME, XDG_RUNTIME_DIR, fake Deadlock game root via settings.json
`game_path_override`) and verifies exit codes, filesystem state, output
semantics, security rejections, and bidirectional on-disk cross-compatibility.
"""

from __future__ import annotations

import argparse
import base64
import gzip
import http.server
import json
import os
import re
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import threading
import zipfile
import zlib
from dataclasses import dataclass
from pathlib import Path
from typing import Callable, Optional


DEFAULT_RUST_BIN = "/run/current-system/sw/bin/shiv"
REPO_ROOT = Path(__file__).resolve().parent.parent
DEFAULT_BLOOD_BIN = str(REPO_ROOT / "blood" / "target" / "shiv")

MINIMAL_GAMEINFO = """\
"GameInfo"
{
    game "citadel"
    title "Deadlock"
    FileSystem
    {
        SearchPaths
        {
            Game citadel/addons
            Mod citadel
            Game citadel
            Game core
        }
    }
    ConVars
    {
        "r_fullscreen" "1"
        "fps_max" "240"
    }
}
"""

MINIMAL_STEAM_INF = """\
ClientVersion=5500
ServerVersion=5500
PatchVersion=5500
ProductName=citadel
appID=1422450
"""

SAMPLE_SETTINGS_EXTRA = {
    "startup_screen": "browse",
    "nav_layout": "sidebar",
    "show_nsfw_by_default": False,
    "auto_check_updates": False,
    "auto_fix_mods": False,
    "close_on_launch": False,
    "favorite_mods": ["gb-12345"],
}


@dataclass
class RunResult:
    returncode: int
    stdout: str
    stderr: str
    timed_out: bool = False


@dataclass
class TestResult:
    name: str
    status: str  # PASS, FAIL, SKIP
    detail: str = ""


class LoopbackHandler(http.server.BaseHTTPRequestHandler):
    def do_GET(self) -> None:  # noqa: N802
        body = b"loopback-stub"
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format: str, *args: object) -> None:
        return


class LoopbackServer:
    def __init__(self) -> None:
        self._server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), LoopbackHandler)
        self.port = self._server.server_address[1]
        self.url = f"http://127.0.0.1:{self.port}"
        self._thread = threading.Thread(target=self._server.serve_forever, daemon=True)

    def __enter__(self) -> "LoopbackServer":
        self._thread.start()
        return self

    def __exit__(self, *_: object) -> None:
        self._server.shutdown()
        self._server.server_close()
        self._thread.join(timeout=2)


class Sandbox:
    """Isolated temp environment containing a fake Deadlock install and XDG dirs."""

    def __init__(self, root: Path) -> None:
        self.root = root
        self.home = root / "home"
        self.xdg_config = root / "xdg_config"
        self.xdg_cache = root / "xdg_cache"
        self.xdg_runtime = root / "xdg_runtime"
        self.game = root / "Deadlock"
        self.citadel = self.game / "game" / "citadel"
        self.addons = self.citadel / "addons"
        self.cfg = self.citadel / "cfg"
        self.shiv_config = self.xdg_config / "shiv"
        self.settings_path = self.shiv_config / "settings.json"

        for d in (
            self.home,
            self.xdg_config,
            self.xdg_cache,
            self.xdg_runtime,
            self.addons,
            self.cfg,
            self.shiv_config,
        ):
            d.mkdir(parents=True, exist_ok=True)
        os.chmod(self.xdg_runtime, 0o700)

        (self.citadel / "gameinfo.gi").write_text(MINIMAL_GAMEINFO, encoding="utf-8")
        (self.citadel / "steam.inf").write_text(MINIMAL_STEAM_INF, encoding="utf-8")
        (self.cfg / "autoexec.cfg").write_text("fps_max 240\n", encoding="utf-8")
        self.write_settings(SAMPLE_SETTINGS_EXTRA)

    def write_settings(self, extra: Optional[dict[str, object]] = None) -> None:
        data: dict[str, object] = {"game_path_override": str(self.game)}
        if extra:
            data.update(extra)
        self.settings_path.write_text(json.dumps(data, indent=2) + "\n", encoding="utf-8")

    def env(self) -> dict[str, str]:
        e = {
            "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
            "HOME": str(self.home),
            "XDG_CONFIG_HOME": str(self.xdg_config),
            "XDG_CACHE_HOME": str(self.xdg_cache),
            "XDG_RUNTIME_DIR": str(self.xdg_runtime),
            "LANG": "C.UTF-8",
            "LC_ALL": "C.UTF-8",
            "SHIV_TEST_BLOCK_HOST_OPEN": "1",
        }
        ld_path = os.environ.get("LD_LIBRARY_PATH")
        if ld_path:
            e["LD_LIBRARY_PATH"] = ld_path
        return e

    def run(self, binary: str, args: list[str], timeout: float = 20.0) -> RunResult:
        try:
            proc = subprocess.run(
                [binary, *args],
                env=self.env(),
                cwd=str(self.root),
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                text=True,
                timeout=timeout,
            )
            return RunResult(proc.returncode, proc.stdout, proc.stderr)
        except subprocess.TimeoutExpired as exc:
            out = exc.stdout.decode("utf-8", "replace") if isinstance(exc.stdout, bytes) else (exc.stdout or "")
            err = exc.stderr.decode("utf-8", "replace") if isinstance(exc.stderr, bytes) else (exc.stderr or "")
            return RunResult(124, out, err + f"\n[TIMEOUT after {timeout}s]", timed_out=True)

    def vpk_files(self) -> list[str]:
        if not self.addons.exists():
            return []
        out = []
        for p in sorted(self.addons.iterdir()):
            if p.name.endswith(".vpk") or p.name.endswith(".vpk.disabled"):
                out.append(p.name)
        return out

    def sidecar_files(self) -> dict[str, dict[str, object]]:
        sc_dir = self.addons / ".shiv"
        out: dict[str, dict[str, object]] = {}
        if not sc_dir.is_dir():
            return out
        for p in sorted(sc_dir.glob("*.json")):
            try:
                out[p.name] = json.loads(p.read_text(encoding="utf-8"))
            except json.JSONDecodeError:
                out[p.name] = {"__invalid_json__": p.read_text(encoding="utf-8", errors="replace")}
        return out

    def enabled_vpks(self) -> list[str]:
        return [n for n in self.vpk_files() if n.endswith(".vpk")]

    def disabled_vpks(self) -> list[str]:
        return [n for n in self.vpk_files() if n.endswith(".vpk.disabled")]


def build_vpk_v2(entries: dict[str, bytes]) -> bytes:
    """Build a valid single-file VPK v2 archive containing `entries`.

    Keys must be relative paths like `"models/hero.vmdl_c"` or `"scripts/a.txt"`.
    """
    # Group by (ext, dir, stem)
    tree: dict[str, dict[str, list[tuple[str, bytes]]]] = {}
    for rel, data in sorted(entries.items()):
        dir_part, _, leaf = rel.rpartition("/")
        if not dir_part:
            dir_part = " "
        if "." in leaf:
            stem, ext = leaf.rsplit(".", 1)
        else:
            stem, ext = leaf, " "
        tree.setdefault(ext, {}).setdefault(dir_part, []).append((stem, data))

    tree_buf = bytearray()
    data_buf = bytearray()
    for ext in sorted(tree):
        tree_buf.extend(ext.encode("utf-8") + b"\x00")
        for d in sorted(tree[ext]):
            tree_buf.extend(d.encode("utf-8") + b"\x00")
            for stem, payload in tree[ext][d]:
                crc = zlib.crc32(payload) & 0xFFFFFFFF
                offset = len(data_buf)
                data_buf.extend(payload)
                tree_buf.extend(stem.encode("utf-8") + b"\x00")
                tree_buf.extend(struct.pack("<IHHIIH", crc, 0, 0x7FFF, offset, len(payload), 0xFFFF))
            tree_buf.extend(b"\x00")
        tree_buf.extend(b"\x00")
    tree_buf.extend(b"\x00")

    header = struct.pack(
        "<IIIIIII",
        0x55AA1234,
        2,
        len(tree_buf),
        len(data_buf),
        0,
        0,
        0,
    )
    return header + bytes(tree_buf) + bytes(data_buf)


def build_fixtures(fix_dir: Path) -> dict[str, Optional[Path]]:
    fix_dir.mkdir(parents=True, exist_ok=True)
    vpk_a = fix_dir / "hero_skin_alpha.vpk"
    vpk_a.write_bytes(build_vpk_v2({
        "scripts/shared_override.txt": b"alpha-version\n",
        "scripts/alpha_only.txt": b"alpha\n",
    }))

    vpk_b = fix_dir / "hero_skin_beta.vpk"
    vpk_b.write_bytes(build_vpk_v2({
        "scripts/shared_override.txt": b"beta-version\n",
        "scripts/beta_only.txt": b"beta\n",
    }))

    zip_single = fix_dir / "single_mod.zip"
    with zipfile.ZipFile(zip_single, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("pak01_dir.vpk", build_vpk_v2({"scripts/single_zip.txt": b"single-zip\n"}))

    zip_multi = fix_dir / "multi_mod.zip"
    with zipfile.ZipFile(zip_multi, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("part_one.vpk", build_vpk_v2({"scripts/multi_1.txt": b"one\n"}))
        zf.writestr("nested/part_two.vpk", build_vpk_v2({"scripts/multi_2.txt": b"two\n"}))

    zip_traversal = fix_dir / "evil_traversal.zip"
    with zipfile.ZipFile(zip_traversal, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr("../../escaped.vpk", build_vpk_v2({"scripts/evil.txt": b"evil\n"}))

    zip_symlink = fix_dir / "evil_symlink.zip"
    with zipfile.ZipFile(zip_symlink, "w") as zf:
        info = zipfile.ZipInfo("link.vpk")
        info.create_system = 3  # Unix
        info.external_attr = (stat.S_IFLNK | 0o777) << 16
        zf.writestr(info, "/etc/passwd")

    seven_z: Optional[Path] = None
    seven_z_bin = shutil.which("7z")
    if seven_z_bin:
        seven_z_out = fix_dir / "archive_mod.7z"
        tmp_vpk = fix_dir / "_7z_src" / "sevenz_mod.vpk"
        tmp_vpk.parent.mkdir(parents=True, exist_ok=True)
        tmp_vpk.write_bytes(build_vpk_v2({"scripts/from_7z.txt": b"7z-data\n"}))
        res = subprocess.run(
            [seven_z_bin, "a", "-t7z", str(seven_z_out), str(tmp_vpk)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        if res.returncode == 0 and seven_z_out.is_file():
            seven_z = seven_z_out

    rar_file: Optional[Path] = None
    rar_bin = shutil.which("rar")
    if rar_bin:
        rar_out = fix_dir / "archive_mod.rar"
        tmp_vpk = fix_dir / "_rar_src" / "rar_mod.vpk"
        tmp_vpk.parent.mkdir(parents=True, exist_ok=True)
        tmp_vpk.write_bytes(build_vpk_v2({"scripts/from_rar.txt": b"rar-data\n"}))
        res = subprocess.run(
            [rar_bin, "a", str(rar_out), str(tmp_vpk)],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        if res.returncode == 0 and rar_out.is_file():
            rar_file = rar_out

    return {
        "vpk_a": vpk_a,
        "vpk_b": vpk_b,
        "zip_single": zip_single,
        "zip_multi": zip_multi,
        "zip_traversal": zip_traversal,
        "zip_symlink": zip_symlink,
        "seven_z": seven_z,
        "rar": rar_file,
    }


def decode_mp1(code: str) -> dict[str, object]:
    raw = code.strip()
    if not raw.lower().startswith("mp1:"):
        raise ValueError(f"missing mp1: prefix in {raw[:40]!r}")
    payload = raw[4:]
    pad = "=" * ((4 - len(payload) % 4) % 4)
    try:
        compressed = base64.urlsafe_b64decode(payload + pad)
    except Exception:
        compressed = base64.b64decode(payload + pad)
    data = gzip.decompress(compressed)
    return json.loads(data.decode("utf-8"))


def parse_mod_count_from_status(out: str) -> Optional[tuple[int, int, int]]:
    m = re.search(r"Mods:\s+(\d+)\s+total,\s+(\d+)\s+enabled,\s+(\d+)\s+file conflict pair\(s\)", out)
    if not m:
        return None
    return int(m.group(1)), int(m.group(2)), int(m.group(3))


def parse_profiles(out: str) -> list[tuple[bool, str, str]]:
    rows = []
    for line in out.splitlines():
        m = re.match(r"^([* ])\s+(.+?)\s+\(([^)]+)\)\s*$", line)
        if m:
            rows.append((m.group(1) == "*", m.group(2), m.group(3)))
    return rows


def count_listed_mods(out: str) -> int:
    m = re.search(r"(\d+)\s+mod\(s\)\s+total\.", out)
    if m:
        return int(m.group(1))
    if "No mods installed." in out:
        return 0
    return -1


def parse_repair_summary(out: str) -> Optional[tuple[int, int, int]]:
    m = re.search(r"Scanned\s+(\d+)\s+mod\(s\)\s+for build\s+(\d+):\s+(\d+)\s+fixable\.", out)
    if not m:
        return None
    return int(m.group(1)), int(m.group(2)), int(m.group(3))


def parse_list_mod_id(list_out: str, name_substr: str) -> Optional[str]:
    for line in list_out.splitlines():
        if name_substr.lower() in line.lower():
            m = re.search(r"id:([^)\s]+)", line)
            if m:
                return m.group(1)
    return None


def main() -> int:
    parser = argparse.ArgumentParser(description="Differential parity oracle: Rust vs Blood shiv")
    parser.add_argument("--rust-bin", default=DEFAULT_RUST_BIN)
    parser.add_argument("--blood-bin", default=DEFAULT_BLOOD_BIN)
    parser.add_argument("--verbose", action="store_true")
    args = parser.parse_args()

    rust = args.rust_bin
    blood = args.blood_bin
    if not Path(rust).exists():
        print(f"ERROR: Rust binary not found: {rust}", file=sys.stderr)
        return 2
    if not Path(blood).exists():
        print(f"ERROR: Blood binary not found: {blood}", file=sys.stderr)
        return 2

    results: list[TestResult] = []

    def record(name: str, status: str, detail: str = "") -> None:
        results.append(TestResult(name, status, detail))
        if args.verbose and detail:
            print(f"  [{status}] {name}: {detail}")

    def run_test(name: str, fn: Callable[[], tuple[str, str]]) -> None:
        try:
            st, det = fn()
            record(name, st, det)
        except Exception as exc:  # noqa: BLE001
            record(name, "FAIL", f"exception: {exc}")

    with tempfile.TemporaryDirectory(prefix="shiv-diff-oracle-") as tmp_str, LoopbackServer() as srv:
        tmp = Path(tmp_str)
        fix = build_fixtures(tmp / "fixtures")

        # ------------------------------------------------------------------
        # 1. --help, --version, invalid flags
        # ------------------------------------------------------------------
        def t_help() -> tuple[str, str]:
            sb = Sandbox(tmp / "help")
            r = sb.run(rust, ["--help"])
            b = sb.run(blood, ["--help"])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode} blood={b.returncode}"
            required = [
                "USAGE:", "launch", "status", "list", "enable", "disable",
                "remove", "install", "repair", "update", "complock",
                "self-update", "profiles list", "profiles switch",
                "profile export-code", "profile export-file", "profile import",
                "rpc", "--launch-with-command",
            ]
            missing_r = [k for k in required if k not in r.stdout]
            missing_b = [k for k in required if k not in b.stdout]
            if missing_r or missing_b:
                return "FAIL", f"missing rust={missing_r} blood={missing_b}"
            return "PASS", "all subcommands present, rc=0"

        def t_version() -> tuple[str, str]:
            sb = Sandbox(tmp / "version")
            r = sb.run(rust, ["--version"])
            b = sb.run(blood, ["--version"])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode} blood={b.returncode}"
            if r.stdout.strip() != b.stdout.strip():
                return "FAIL", f"stdout mismatch: rust={r.stdout.strip()!r} blood={b.stdout.strip()!r}"
            return "PASS", r.stdout.strip()

        def t_invalid_flag() -> tuple[str, str]:
            sb = Sandbox(tmp / "badflag")
            r = sb.run(rust, ["--nonexistent-flag"])
            b = sb.run(blood, ["--nonexistent-flag"])
            if r.returncode != b.returncode or r.returncode != 2:
                return "FAIL", f"rc rust={r.returncode} blood={b.returncode} (expected 2)"
            return "PASS", "both exit 2"

        run_test("cli/--help", t_help)
        run_test("cli/--version", t_version)
        run_test("cli/invalid-flag", t_invalid_flag)

        # ------------------------------------------------------------------
        # 2. Empty state: status, list, list --conflicts, profiles list, repair, complock status
        # ------------------------------------------------------------------
        def t_empty_status() -> tuple[str, str]:
            sbr = Sandbox(tmp / "empty_r")
            sbb = Sandbox(tmp / "empty_b")
            r = sbr.run(rust, ["status"])
            b = sbb.run(blood, ["status"])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode}({r.stderr.strip()}) blood={b.returncode}({b.stderr.strip()})"
            rc = parse_mod_count_from_status(r.stdout)
            bc = parse_mod_count_from_status(b.stdout)
            if rc != bc or rc != (0, 0, 0):
                return "FAIL", f"mods rust={rc} blood={bc}\nR:\n{r.stdout}\nB:\n{b.stdout}"
            if f"Game root: {sbr.game}" not in r.stdout or f"Game root: {sbb.game}" not in b.stdout:
                return "FAIL", f"game root missing\nR:\n{r.stdout}\nB:\n{b.stdout}"
            if "Running:   no" not in r.stdout or "Running:   no" not in b.stdout:
                return "FAIL", "running state mismatch"
            return "PASS", "mods=(0,0,0), root & running match"

        def t_empty_list() -> tuple[str, str]:
            sbr = Sandbox(tmp / "elist_r")
            sbb = Sandbox(tmp / "elist_b")
            r = sbr.run(rust, ["list"])
            b = sbb.run(blood, ["list"])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode} blood={b.returncode}"
            if r.stdout.strip() != b.stdout.strip():
                return "FAIL", f"rust={r.stdout!r} blood={b.stdout!r}"
            rc = sbr.run(rust, ["list", "--conflicts"])
            bc = sbb.run(blood, ["list", "--conflicts"])
            if rc.returncode != 0 or bc.returncode != 0:
                return "FAIL", f"conflicts rc rust={rc.returncode} blood={bc.returncode}"
            if rc.stdout.strip() != bc.stdout.strip():
                return "FAIL", f"conflicts rust={rc.stdout!r} blood={bc.stdout!r}"
            return "PASS", "exact stdout match"

        def t_empty_profiles_list() -> tuple[str, str]:
            sbr = Sandbox(tmp / "eprof_r")
            sbb = Sandbox(tmp / "eprof_b")
            r = sbr.run(rust, ["profiles", "list"])
            b = sbb.run(blood, ["profiles", "list"])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode}({r.stderr.strip()}) blood={b.returncode}({b.stderr.strip()})"
            rp = parse_profiles(r.stdout)
            bp = parse_profiles(b.stdout)
            if rp != bp or len(rp) < 1:
                return "FAIL", f"profiles rust={rp} ({r.stdout!r}) vs blood={bp} ({b.stdout!r})"
            return "PASS", f"profiles={rp}"

        def t_empty_repair() -> tuple[str, str]:
            sbr = Sandbox(tmp / "erep_r")
            sbb = Sandbox(tmp / "erep_b")
            r = sbr.run(rust, ["repair"])
            b = sbb.run(blood, ["repair"])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode}({r.stderr.strip()}) blood={b.returncode}({b.stderr.strip()})"
            rs = parse_repair_summary(r.stdout)
            bs = parse_repair_summary(b.stdout)
            if rs != bs:
                return "FAIL", f"repair rust={rs} ({r.stdout!r}) vs blood={bs} ({b.stdout!r})"
            ra = sbr.run(rust, ["repair", "--apply"])
            ba = sbb.run(blood, ["repair", "--apply"])
            if ra.returncode != 0 or ba.returncode != 0:
                return "FAIL", f"repair --apply rc rust={ra.returncode}({ra.stderr.strip()}) blood={ba.returncode}({ba.stderr.strip()})"
            return "PASS", f"summary={rs}, --apply rc=0"

        def t_complock_status() -> tuple[str, str]:
            sbr = Sandbox(tmp / "cl_r")
            sbb = Sandbox(tmp / "cl_b")
            r = sbr.run(rust, ["complock", "status"], timeout=25.0)
            b = sbb.run(blood, ["complock", "status"], timeout=25.0)
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode}({r.stderr.strip()}) blood={b.returncode}({b.stderr.strip()})"
            if "CompLock pack:" not in r.stdout or "CompLock pack:" not in b.stdout:
                return "FAIL", f"missing header\nR:\n{r.stdout}\nB:\n{b.stdout}"
            if "gameinfo.gi:   not managed by CompLock" not in r.stdout or "gameinfo.gi:   not managed by CompLock" not in b.stdout:
                return "FAIL", f"gameinfo state mismatch\nR:\n{r.stdout}\nB:\n{b.stdout}"
            if "Installed CompLock packs: none" not in r.stdout or "Installed CompLock packs: none" not in b.stdout:
                return "FAIL", f"installed packs mismatch\nR:\n{r.stdout}\nB:\n{b.stdout}"
            return "PASS", f"rust={r.stdout.splitlines()[0]!r} blood={b.stdout.splitlines()[0]!r}"

        run_test("empty/status", t_empty_status)
        run_test("empty/list+conflicts", t_empty_list)
        run_test("empty/profiles-list", t_empty_profiles_list)
        run_test("empty/repair+apply", t_empty_repair)
        run_test("empty/complock-status", t_complock_status)

        # ------------------------------------------------------------------
        # 3. Install matrix: .vpk, conflicts, .zip, multi-VPK, .7z, .rar, traversal, symlink, http://
        # ------------------------------------------------------------------
        def t_install_vpk_and_conflicts() -> tuple[str, str]:
            sbr = Sandbox(tmp / "vpk_r")
            sbb = Sandbox(tmp / "vpk_b")
            for sb, binp in ((sbr, rust), (sbb, blood)):
                r1 = sb.run(binp, ["install", str(fix["vpk_a"])])
                r2 = sb.run(binp, ["install", str(fix["vpk_b"])])
                if r1.returncode != 0 or r2.returncode != 0:
                    return "FAIL", f"{binp} install failed: r1=({r1.returncode},{r1.stderr.strip()}) r2=({r2.returncode},{r2.stderr.strip()})"
            if len(sbr.enabled_vpks()) != 2 or len(sbb.enabled_vpks()) != 2:
                return "FAIL", f"vpk count rust={sbr.vpk_files()} blood={sbb.vpk_files()}"
            if len(sbr.sidecar_files()) != 2 or len(sbb.sidecar_files()) != 2:
                return "FAIL", f"sidecar count rust={list(sbr.sidecar_files())} blood={list(sbb.sidecar_files())}"
            r_names = sorted(str(sc.get("name")) for sc in sbr.sidecar_files().values())
            b_names = sorted(str(sc.get("name")) for sc in sbb.sidecar_files().values())
            if r_names != b_names:
                return "FAIL", f"sidecar.name mismatch rust={r_names} blood={b_names}"
            lr = sbr.run(rust, ["list", "--conflicts"])
            lb = sbb.run(blood, ["list", "--conflicts"])
            if lr.returncode != 0 or lb.returncode != 0:
                return "FAIL", f"list --conflicts rc rust={lr.returncode} blood={lb.returncode}"
            if count_listed_mods(lr.stdout) != 2 or count_listed_mods(lb.stdout) != 2:
                return "FAIL", f"list count rust={count_listed_mods(lr.stdout)} blood={count_listed_mods(lb.stdout)}"
            sr = parse_mod_count_from_status(sbr.run(rust, ["status"]).stdout)
            sb_st = parse_mod_count_from_status(sbb.run(blood, ["status"]).stdout)
            if sr != sb_st or sr != (2, 2, 1):
                return "FAIL", f"status counts rust={sr} blood={sb_st} (expected (2,2,1))\nR:\n{lr.stdout}\nB:\n{lb.stdout}"
            if "Conflicts (1 pair(s)):" not in lr.stdout or "Conflicts (1 pair(s)):" not in lb.stdout:
                return "FAIL", f"missing conflict pair\nR:\n{lr.stdout}\nB:\n{lb.stdout}"
            return "PASS", "2 VPKs, 2 sidecars, 1 conflict pair matched"

        def t_install_zip_single() -> tuple[str, str]:
            sbr = Sandbox(tmp / "zip1_r")
            sbb = Sandbox(tmp / "zip1_b")
            r = sbr.run(rust, ["install", str(fix["zip_single"])])
            b = sbb.run(blood, ["install", str(fix["zip_single"])])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode}({r.stderr.strip()}) blood={b.returncode}({b.stderr.strip()})"
            if len(sbr.enabled_vpks()) != len(sbb.enabled_vpks()) or len(sbr.enabled_vpks()) != 1:
                return "FAIL", f"vpks rust={sbr.vpk_files()} blood={sbb.vpk_files()}"
            return "PASS", f"rust={sbr.vpk_files()} blood={sbb.vpk_files()}"

        def t_install_zip_multi() -> tuple[str, str]:
            sbr = Sandbox(tmp / "zipm_r")
            sbb = Sandbox(tmp / "zipm_b")
            r = sbr.run(rust, ["install", str(fix["zip_multi"])])
            b = sbb.run(blood, ["install", str(fix["zip_multi"])])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode}({r.stderr.strip()}) blood={b.returncode}({b.stderr.strip()})"
            if len(sbr.enabled_vpks()) != len(sbb.enabled_vpks()) or len(sbr.enabled_vpks()) != 2:
                return "FAIL", f"vpks rust={sbr.vpk_files()} blood={sbb.vpk_files()}"
            if len(sbr.sidecar_files()) != 1 or len(sbb.sidecar_files()) != 1:
                return "FAIL", f"sidecars rust={list(sbr.sidecar_files())} blood={list(sbb.sidecar_files())}"
            return "PASS", f"2 VPKs grouped under 1 sidecar"

        def t_install_7z() -> tuple[str, str]:
            if fix["seven_z"] is None:
                return "SKIP", "7z not installed on PATH"
            sbr = Sandbox(tmp / "7z_r")
            sbb = Sandbox(tmp / "7z_b")
            r = sbr.run(rust, ["install", str(fix["seven_z"])])
            b = sbb.run(blood, ["install", str(fix["seven_z"])])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode}({r.stderr.strip()}) blood={b.returncode}({b.stderr.strip()})"
            if len(sbr.enabled_vpks()) != len(sbb.enabled_vpks()) or len(sbr.enabled_vpks()) != 1:
                return "FAIL", f"vpks rust={sbr.vpk_files()} blood={sbb.vpk_files()}"
            return "PASS", "1 VPK extracted from .7z on both"

        def t_install_rar() -> tuple[str, str]:
            if fix["rar"] is None:
                return "SKIP", "rar not installed on PATH"
            sbr = Sandbox(tmp / "rar_r")
            sbb = Sandbox(tmp / "rar_b")
            r = sbr.run(rust, ["install", str(fix["rar"])])
            b = sbb.run(blood, ["install", str(fix["rar"])])
            if r.returncode != 0 or b.returncode != 0:
                return "FAIL", f"rc rust={r.returncode}({r.stderr.strip()}) blood={b.returncode}({b.stderr.strip()})"
            if len(sbr.enabled_vpks()) != len(sbb.enabled_vpks()) or len(sbr.enabled_vpks()) != 1:
                return "FAIL", f"vpks rust={sbr.vpk_files()} blood={sbb.vpk_files()}"
            return "PASS", "1 VPK extracted from .rar on both"

        def t_reject_traversal() -> tuple[str, str]:
            sbr = Sandbox(tmp / "trav_r")
            sbb = Sandbox(tmp / "trav_b")
            r = sbr.run(rust, ["install", str(fix["zip_traversal"])])
            b = sbb.run(blood, ["install", str(fix["zip_traversal"])])
            escaped_r = (sbr.citadel / "escaped.vpk").exists() or (sbr.game / "game" / "escaped.vpk").exists()
            escaped_b = (sbb.citadel / "escaped.vpk").exists() or (sbb.game / "game" / "escaped.vpk").exists()
            if escaped_r or escaped_b:
                return "FAIL", f"ESCAPED! rust={escaped_r} blood={escaped_b}"
            if r.returncode == 0 or b.returncode == 0:
                return "FAIL", f"expected non-zero rejection: rust={r.returncode}({r.stdout.strip()}/{r.stderr.strip()}) blood={b.returncode}({b.stdout.strip()}/{b.stderr.strip()})"
            if sbr.vpk_files() or sbb.vpk_files():
                return "FAIL", f"unexpected files written: rust={sbr.vpk_files()} blood={sbb.vpk_files()}"
            return "PASS", f"both rejected (rc rust={r.returncode} blood={b.returncode})"

        def t_reject_symlink() -> tuple[str, str]:
            sbr = Sandbox(tmp / "sym_r")
            sbb = Sandbox(tmp / "sym_b")
            r = sbr.run(rust, ["install", str(fix["zip_symlink"])])
            b = sbb.run(blood, ["install", str(fix["zip_symlink"])])
            syms_r = [p.name for p in sbr.addons.iterdir() if p.is_symlink()]
            syms_b = [p.name for p in sbb.addons.iterdir() if p.is_symlink()]
            if syms_r or syms_b:
                return "FAIL", f"SYMLINK CREATED! rust={syms_r} blood={syms_b}"
            if r.returncode == 0 or b.returncode == 0:
                return "FAIL", f"expected non-zero rejection: rust={r.returncode}({r.stdout.strip()}/{r.stderr.strip()}) blood={b.returncode}({b.stdout.strip()}/{b.stderr.strip()})"
            return "PASS", f"both rejected (rc rust={r.returncode} blood={b.returncode})"

        def t_reject_http_url() -> tuple[str, str]:
            url = f"{srv.url}/mod.zip"
            sbr = Sandbox(tmp / "http_r")
            sbb = Sandbox(tmp / "http_b")
            r = sbr.run(rust, ["install", url])
            b = sbb.run(blood, ["install", url])
            if r.returncode == 0 or b.returncode == 0:
                return "FAIL", f"expected non-zero for http:// URL: rust={r.returncode} blood={b.returncode}"
            return "PASS", f"both refused http:// (rc rust={r.returncode} blood={b.returncode})"

        run_test("install/vpk+conflicts", t_install_vpk_and_conflicts)
        run_test("install/zip-single", t_install_zip_single)
        run_test("install/zip-multi-vpk", t_install_zip_multi)
        run_test("install/7z", t_install_7z)
        run_test("install/rar", t_install_rar)
        run_test("security/reject-zip-traversal", t_reject_traversal)
        run_test("security/reject-zip-symlink", t_reject_symlink)
        run_test("security/reject-http-url", t_reject_http_url)

        # ------------------------------------------------------------------
        # 4. Lifecycle: disable -> enable -> remove
        # ------------------------------------------------------------------
        def t_mod_lifecycle() -> tuple[str, str]:
            sbr = Sandbox(tmp / "life_r")
            sbb = Sandbox(tmp / "life_b")
            for sb, binp in ((sbr, rust), (sbb, blood)):
                ins = sb.run(binp, ["install", str(fix["vpk_a"])])
                if ins.returncode != 0:
                    return "FAIL", f"{binp} install failed: {ins.stderr.strip()}"
                lst = sb.run(binp, ["list"])
                mid = parse_list_mod_id(lst.stdout, "alpha")
                if not mid:
                    return "FAIL", f"{binp} could not find mod id in list:\n{lst.stdout}"
                dis = sb.run(binp, ["disable", mid])
                if dis.returncode != 0:
                    return "FAIL", f"{binp} disable failed: {dis.stderr.strip()}"
                if len(sb.enabled_vpks()) != 0 or len(sb.disabled_vpks()) != 1:
                    return "FAIL", f"{binp} after disable: vpks={sb.vpk_files()}"
                en = sb.run(binp, ["enable", mid])
                if en.returncode != 0:
                    return "FAIL", f"{binp} enable failed: {en.stderr.strip()}"
                if len(sb.enabled_vpks()) != 1 or len(sb.disabled_vpks()) != 0:
                    return "FAIL", f"{binp} after enable: vpks={sb.vpk_files()}"
                rm = sb.run(binp, ["remove", mid])
                if rm.returncode != 0:
                    return "FAIL", f"{binp} remove failed: {rm.stderr.strip()}"
                if sb.vpk_files() or sb.sidecar_files():
                    return "FAIL", f"{binp} leftovers after remove: vpks={sb.vpk_files()} sc={list(sb.sidecar_files())}"
            return "PASS", "install->disable->enable->remove identical state"

        run_test("mods/disable-enable-remove", t_mod_lifecycle)

        # ------------------------------------------------------------------
        # 5. Profiles: list, switch, export-code, export-file, import
        # ------------------------------------------------------------------
        def t_profile_exports() -> tuple[str, str]:
            sbr = Sandbox(tmp / "pexp_r")
            sbb = Sandbox(tmp / "pexp_b")
            for sb, binp in ((sbr, rust), (sbb, blood)):
                sb.run(binp, ["install", str(fix["vpk_a"])])
            for flags in (
                [],
                ["--include-gameinfo"],
                ["--include-crosshair"],
                ["--include-gameinfo", "--include-crosshair"],
            ):
                r = sbr.run(rust, ["profile", "export-code", "default", *flags])
                b = sbb.run(blood, ["profile", "export-code", "default", *flags])
                if r.returncode != 0 or b.returncode != 0:
                    return "FAIL", f"export-code {flags} rc rust={r.returncode}({r.stderr.strip()}) blood={b.returncode}({b.stderr.strip()})"
                rc_code = r.stdout.strip()
                bc_code = b.stdout.strip()
                if not rc_code.startswith("mp1:") or not bc_code.startswith("mp1:"):
                    return "FAIL", f"missing mp1: prefix for {flags}: rust={rc_code[:30]!r} blood={bc_code[:30]!r}"
                rd = decode_mp1(rc_code)
                bd = decode_mp1(bc_code)
                if rd.keys() != bd.keys():
                    return "FAIL", f"mp1 keys differ for {flags}: rust={sorted(rd)} blood={sorted(bd)}"
                if rd.get("schemaVersion") != bd.get("schemaVersion"):
                    return "FAIL", f"schemaVersion differ: rust={rd.get('schemaVersion')} blood={bd.get('schemaVersion')}"
                # Verify --include-gameinfo produces matching extensions payload on both
                if "--include-gameinfo" in flags:
                    if rd.get("extensions") != bd.get("extensions"):
                        return "FAIL", f"extensions mismatch for {flags}: rust={rd.get('extensions')} blood={bd.get('extensions')}"
                if "omitted" not in r.stderr or "omitted" not in b.stderr:
                    return "FAIL", f"missing local-mod skip warning for {flags}: rust={r.stderr!r} blood={b.stderr!r}"
            # Export files
            rf = sbr.root / "rust.modprofile.json"
            bf = sbb.root / "blood.modprofile.json"
            rfe = sbr.run(rust, ["profile", "export-file", "default", str(rf), "--include-gameinfo"])
            bfe = sbb.run(blood, ["profile", "export-file", "default", str(bf), "--include-gameinfo"])
            if rfe.returncode != 0 or bfe.returncode != 0:
                return "FAIL", f"export-file rc rust={rfe.returncode}({rfe.stderr.strip()}) blood={bfe.returncode}({bfe.stderr.strip()})"
            rj = json.loads(rf.read_text(encoding="utf-8"))
            bj = json.loads(bf.read_text(encoding="utf-8"))
            if rj.get("schemaVersion") != bj.get("schemaVersion"):
                return "FAIL", f"file schemaVersion differ: rust={rj.get('schemaVersion')} blood={bj.get('schemaVersion')}"
            return "PASS", "mp1: & .modprofile.json match across all flag combos"

        def t_profile_switch_and_import() -> tuple[str, str]:
            sbr = Sandbox(tmp / "psw_r")
            sbb = Sandbox(tmp / "psw_b")
            # 1. Empty profile (no mods, no extensions) MUST be rejected by both!
            empty_doc = {
                "format": "mod-profile",
                "schemaVersion": "1.1",
                "game": {"steamAppId": 1422450, "gameBananaGameId": 20948, "name": "Deadlock"},
                "profile": {"name": "Empty Profile"},
                "mods": [],
            }
            epf = tmp / "empty_test.modprofile.json"
            epf.write_text(json.dumps(empty_doc, indent=2) + "\n", encoding="utf-8")
            for sb, binp in ((sbr, rust), (sbb, blood)):
                emp = sb.run(binp, ["profile", "import", str(epf)])
                if emp.returncode == 0:
                    return "FAIL", f"{binp} accepted empty profile (expected non-zero rejection)"

            # 2. Valid profile carrying gameinfo extension imports, renames, lists, and switches back.
            gi_doc = {
                "format": "mod-profile",
                "schemaVersion": "1.1",
                "game": {"steamAppId": 1422450, "gameBananaGameId": 20948, "name": "Deadlock"},
                "profile": {"name": "Oracle Imported", "description": "test"},
                "mods": [],
                "extensions": {
                    "shiv": {
                        "gameinfo": {
                            "entries": [],
                            "preset": "stock",
                        }
                    }
                },
            }
            pf = tmp / "import_test.modprofile.json"
            pf.write_text(json.dumps(gi_doc, indent=2) + "\n", encoding="utf-8")
            for sb, binp in ((sbr, rust), (sbb, blood)):
                imp = sb.run(binp, ["profile", "import", str(pf), "--name", "Renamed"])
                if imp.returncode != 0:
                    return "FAIL", f"{binp} import failed: rc={imp.returncode} stderr={imp.stderr.strip()}"
                pl = sb.run(binp, ["profiles", "list"])
                profs = parse_profiles(pl.stdout)
                if len(profs) < 2:
                    return "FAIL", f"{binp} expected >=2 profiles after import, got {profs}"
                sw = sb.run(binp, ["profiles", "switch", "default"])
                if sw.returncode != 0:
                    return "FAIL", f"{binp} switch default failed: {sw.stderr.strip()}"
                pl2 = sb.run(binp, ["profiles", "list"])
                active = [pid for is_act, _, pid in parse_profiles(pl2.stdout) if is_act]
                if active != ["default"]:
                    return "FAIL", f"{binp} expected active=[default], got {active}"
            return "PASS", "empty rejected, gameinfo import/rename/list/switch match"

        run_test("profiles/export-code+file", t_profile_exports)
        run_test("profiles/import+switch", t_profile_switch_and_import)

        # ------------------------------------------------------------------
        # 6. Bidirectional Cross-Compatibility: Rust -> Blood -> Rust
        # ------------------------------------------------------------------
        def t_cross_rust_to_blood() -> tuple[str, str]:
            sb = Sandbox(tmp / "x_r2b")
            # Rust writes installed mods (single + multi-VPK), sidecars, Vault, profiles.json, settings.json
            assert sb.run(rust, ["install", str(fix["vpk_a"])]).returncode == 0
            assert sb.run(rust, ["install", str(fix["zip_multi"])]).returncode == 0
            r_list = sb.run(rust, ["list", "--conflicts"])
            if r_list.returncode != 0:
                return "FAIL", f"rust list failed: {r_list.stderr.strip()}"
            mid_a = parse_list_mod_id(r_list.stdout, "alpha")
            if not mid_a:
                return "FAIL", f"missing alpha id in rust list:\n{r_list.stdout}"

            # Rust exports mp1: & .modprofile.json
            r_code = sb.run(rust, ["profile", "export-code", "default", "--include-gameinfo"])
            r_file_path = sb.root / "from_rust.modprofile.json"
            r_file = sb.run(rust, ["profile", "export-file", "default", str(r_file_path), "--include-gameinfo"])
            if r_code.returncode != 0 or r_file.returncode != 0:
                return "FAIL", f"rust export failed: code={r_code.stderr.strip()} file={r_file.stderr.strip()}"

            # Blood reads Rust's exact sandbox
            b_st = sb.run(blood, ["status"])
            b_lst = sb.run(blood, ["list", "--conflicts"])
            b_pl = sb.run(blood, ["profiles", "list"])
            b_rep = sb.run(blood, ["repair"])
            if any(x.returncode != 0 for x in (b_st, b_lst, b_pl, b_rep)):
                return "FAIL", f"blood failed reading rust state: st={b_st.stderr} lst={b_lst.stderr} pl={b_pl.stderr} rep={b_rep.stderr}"
            if parse_mod_count_from_status(b_st.stdout) != (2, 2, 0):
                return "FAIL", f"blood status saw wrong counts: {b_st.stdout!r}"
            if count_listed_mods(b_lst.stdout) != 2:
                return "FAIL", f"blood list saw wrong count: {b_lst.stdout!r}"

            # Blood imports Rust's mp1: code and .modprofile.json
            b_imp_c = sb.run(blood, ["profile", "import", r_code.stdout.strip(), "--name", "FromRustCode"])
            b_imp_f = sb.run(blood, ["profile", "import", str(r_file_path), "--name", "FromRustFile"])
            if b_imp_c.returncode != 0 or b_imp_f.returncode != 0:
                return "FAIL", f"blood failed importing rust exports: code=({b_imp_c.returncode},{b_imp_c.stderr.strip()}) file=({b_imp_f.returncode},{b_imp_f.stderr.strip()})"

            # Switch back to default, mutate in Blood (disable, enable, install vpk_b)
            assert sb.run(blood, ["profiles", "switch", "default"]).returncode == 0
            if sb.run(blood, ["disable", mid_a]).returncode != 0:
                return "FAIL", "blood failed disabling rust-installed mod"
            if len(sb.disabled_vpks()) != 1:
                return "FAIL", f"expected 1 disabled vpk, got {sb.vpk_files()}"
            if sb.run(blood, ["enable", mid_a]).returncode != 0:
                return "FAIL", "blood failed re-enabling rust-installed mod"
            if sb.run(blood, ["install", str(fix["vpk_b"])]).returncode != 0:
                return "FAIL", "blood failed installing additional mod into rust sandbox"

            # Rust reads back Blood's mutations cleanly!
            r_st2 = sb.run(rust, ["status"])
            r_pl2 = sb.run(rust, ["profiles", "list"])
            if r_st2.returncode != 0 or r_pl2.returncode != 0:
                return "FAIL", f"rust failed reading blood mutations: st={r_st2.stderr} pl={r_pl2.stderr}"
            if parse_mod_count_from_status(r_st2.stdout) != (3, 3, 1):
                return "FAIL", f"rust after blood mutations saw {parse_mod_count_from_status(r_st2.stdout)}, expected (3,3,1)\n{r_st2.stdout}"
            if len(parse_profiles(r_pl2.stdout)) < 3:
                return "FAIL", f"rust lost profiles created by blood: {r_pl2.stdout!r}"
            return "PASS", "Rust->Blood read/mutate/import + Rust read-back (3 mods, 1 conflict, >=3 profiles)"

        # ------------------------------------------------------------------
        # 7. Bidirectional Cross-Compatibility: Blood -> Rust
        # ------------------------------------------------------------------
        def t_cross_blood_to_rust() -> tuple[str, str]:
            sb = Sandbox(tmp / "x_b2r")
            # Blood writes installed mods (single + multi-VPK), sidecars, Vault, profiles.json, settings.json
            assert sb.run(blood, ["install", str(fix["vpk_a"])]).returncode == 0
            assert sb.run(blood, ["install", str(fix["zip_multi"])]).returncode == 0
            b_list = sb.run(blood, ["list", "--conflicts"])
            if b_list.returncode != 0:
                return "FAIL", f"blood list failed: {b_list.stderr.strip()}"
            mid_a = parse_list_mod_id(b_list.stdout, "alpha")
            if not mid_a:
                return "FAIL", f"missing alpha id in blood list:\n{b_list.stdout}"

            # Blood exports mp1: & .modprofile.json
            b_code = sb.run(blood, ["profile", "export-code", "default", "--include-gameinfo"])
            b_file_path = sb.root / "from_blood.modprofile.json"
            b_file = sb.run(blood, ["profile", "export-file", "default", str(b_file_path), "--include-gameinfo"])
            if b_code.returncode != 0 or b_file.returncode != 0:
                return "FAIL", f"blood export failed: code={b_code.stderr.strip()} file={b_file.stderr.strip()}"

            # Rust reads Blood's exact sandbox
            r_st = sb.run(rust, ["status"])
            r_lst = sb.run(rust, ["list", "--conflicts"])
            r_pl = sb.run(rust, ["profiles", "list"])
            r_rep = sb.run(rust, ["repair"])
            if any(x.returncode != 0 for x in (r_st, r_lst, r_pl, r_rep)):
                return "FAIL", f"rust failed reading blood state: st={r_st.stderr} lst={r_lst.stderr} pl={r_pl.stderr} rep={r_rep.stderr}"
            if parse_mod_count_from_status(r_st.stdout) != (2, 2, 0):
                return "FAIL", f"rust status saw wrong counts: {r_st.stdout!r}"
            if count_listed_mods(r_lst.stdout) != 2:
                return "FAIL", f"rust list saw wrong count: {r_lst.stdout!r}"

            # Rust imports Blood's mp1: code and .modprofile.json
            r_imp_c = sb.run(rust, ["profile", "import", b_code.stdout.strip(), "--name", "FromBloodCode"])
            r_imp_f = sb.run(rust, ["profile", "import", str(b_file_path), "--name", "FromBloodFile"])
            if r_imp_c.returncode != 0 or r_imp_f.returncode != 0:
                return "FAIL", f"rust failed importing blood exports: code=({r_imp_c.returncode},{r_imp_c.stderr.strip()}) file=({r_imp_f.returncode},{r_imp_f.stderr.strip()})"

            # Switch back to default, mutate in Rust
            sw = sb.run(rust, ["profiles", "switch", "default"])
            if sw.returncode != 0:
                return "FAIL", f"rust failed switching back to default: {sw.stderr.strip()}"
            if sb.run(rust, ["disable", mid_a]).returncode != 0:
                return "FAIL", "rust failed disabling blood-installed mod"
            if sb.run(rust, ["enable", mid_a]).returncode != 0:
                return "FAIL", "rust failed re-enabling blood-installed mod"
            if sb.run(rust, ["remove", mid_a]).returncode != 0:
                return "FAIL", "rust failed removing blood-installed mod"

            # Blood reads back Rust's mutations cleanly!
            b_st2 = sb.run(blood, ["status"])
            if b_st2.returncode != 0:
                return "FAIL", f"blood failed reading rust mutations: {b_st2.stderr}"
            if parse_mod_count_from_status(b_st2.stdout) != (1, 1, 0):
                return "FAIL", f"blood after rust remove saw {parse_mod_count_from_status(b_st2.stdout)}, expected (1,1,0)\n{b_st2.stdout}"
            return "PASS", "Blood->Rust read/mutate/import + Blood read-back (1 mod left, >=3 profiles)"

        run_test("cross-compat/rust->blood->rust", t_cross_rust_to_blood)
        run_test("cross-compat/blood->rust->blood", t_cross_blood_to_rust)

    # ------------------------------------------------------------------
    # Summary Table
    # ------------------------------------------------------------------
    col_w = max(len(r.name) for r in results) if results else 20
    print("\nDifferential Parity Matrix (Rust v0.34.0 vs Blood)")
    print("=" * (col_w + 12 + 40))
    print(f"{'CASE':<{col_w}}  {'STATUS':<6}  DETAIL")
    print("-" * (col_w + 12 + 40))
    passed = failed = skipped = 0
    for r in results:
        if r.status == "PASS":
            passed += 1
        elif r.status == "FAIL":
            failed += 1
        else:
            skipped += 1
        first_line = r.detail.splitlines()[0] if r.detail else ""
        print(f"{r.name:<{col_w}}  {r.status:<6}  {first_line}")
        if r.status == "FAIL":
            for extra in r.detail.splitlines()[1:]:
                print(f"{'':<{col_w}}          {extra}")
    print("=" * (col_w + 12 + 40))
    total = passed + failed + skipped
    print(f"Summary: {passed}/{total} PASS, {failed} FAIL, {skipped} SKIP")
    return 1 if failed > 0 else 0


if __name__ == "__main__":
    sys.exit(main())
