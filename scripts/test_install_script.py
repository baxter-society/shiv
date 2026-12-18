#!/usr/bin/env python3
"""Unit tests for site/public/install.sh."""

from __future__ import annotations

import hashlib
import http.server
import os
import stat
import subprocess
import tempfile
import threading
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
INSTALL_SH = ROOT / "site" / "public" / "install.sh"


class _MockReleaseHandler(http.server.BaseHTTPRequestHandler):
    routes: dict[str, bytes] = {}

    def do_GET(self) -> None:  # noqa: N802
        body = self.routes.get(self.path)
        if body is None:
            self.send_response(404)
            self.end_headers()
            return
        self.send_response(200)
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    def log_message(self, format: str, *args: object) -> None:  # noqa: A002
        pass


def _start_server(routes: dict[str, bytes]) -> tuple[http.server.HTTPServer, str]:
    handler_cls = type(
        "_ScopedReleaseHandler",
        (_MockReleaseHandler,),
        {"routes": routes},
    )
    server = http.server.HTTPServer(("127.0.0.1", 0), handler_cls)
    port = server.server_address[1]
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server, f"http://127.0.0.1:{port}"


class InstallScriptTests(unittest.TestCase):
    def test_posix_syntax(self) -> None:
        res = subprocess.run(
            ["sh", "-n", str(INSTALL_SH)],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(res.returncode, 0, msg=res.stderr)

    def test_help_flag(self) -> None:
        res = subprocess.run(
            ["sh", str(INSTALL_SH), "--help"],
            capture_output=True,
            text=True,
            check=False,
        )
        self.assertEqual(res.returncode, 0, msg=res.stderr)
        for token in ("--version", "--appimage", "--nix", "--dir", "--uninstall"):
            self.assertIn(token, res.stdout)

    def test_linux_appimage_install_update_and_uninstall(self) -> None:
        fake_appimage = b"#!/bin/sh\necho fake-shiv \"$@\"\n"
        digest = hashlib.sha256(fake_appimage).hexdigest()
        routes = {
            "/releases/latest": b'{"tag_name": "v0.99.0"}',
            "/download/v0.99.0/Shiv-0.99.0-x86_64.AppImage": fake_appimage,
            "/download/v0.99.0/Shiv-0.99.0-x86_64.AppImage.sha256": (
                f"{digest}  Shiv-0.99.0-x86_64.AppImage\n".encode()
            ),
            "/download/v0.99.0/Shiv-0.99.0-x86_64.AppImage.minisig": b"untrusted comment: mock\n",
        }
        server, base = _start_server(routes)
        try:
            with tempfile.TemporaryDirectory() as tmp:
                tmp_path = Path(tmp)
                home = tmp_path / "home"
                data_home = tmp_path / "share"
                bin_dir = tmp_path / "bin"
                fake_bin = tmp_path / "fakebin"
                home.mkdir()
                fake_bin.mkdir()
                fake_minisign = fake_bin / "minisign"
                fake_minisign.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
                fake_minisign.chmod(0o755)

                env = os.environ.copy()
                env.update(
                    {
                        "HOME": str(home),
                        "XDG_DATA_HOME": str(data_home),
                        "PATH": f"{fake_bin}:{env.get('PATH', '')}",
                        "SHIV_INSTALL_OS": "Linux",
                        "SHIV_INSTALL_ARCH": "x86_64",
                        "SHIV_INSTALL_NIXOS": "0",
                        "SHIV_INSTALL_API_URL": f"{base}/releases/latest",
                        "SHIV_INSTALL_BASE_URL": f"{base}/download",
                    }
                )
                # Ensure minisign is not accidentally invoked from host PATH
                res = subprocess.run(
                    ["sh", str(INSTALL_SH), "--appimage", "--dir", str(bin_dir)],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(res.returncode, 0, msg=res.stderr)

                app_path = data_home / "shiv" / "Shiv.AppImage"
                wrapper_path = bin_dir / "shiv"
                desktop_path = data_home / "applications" / "shiv.desktop"
                self.assertTrue(app_path.is_file())
                self.assertTrue(wrapper_path.is_file())
                self.assertTrue(desktop_path.is_file())
                self.assertTrue(app_path.stat().st_mode & stat.S_IXUSR)
                self.assertTrue(wrapper_path.stat().st_mode & stat.S_IXUSR)

                wrapper_text = wrapper_path.read_text(encoding="utf-8")
                self.assertIn("APPIMAGE_EXTRACT_AND_RUN=1", wrapper_text)
                self.assertIn("libfuse", wrapper_text)
                self.assertIn(f'exec "{app_path}" "$@"', wrapper_text)
                self.assertIn(f'Exec="{wrapper_path}" %u', desktop_path.read_text(encoding="utf-8"))

                # Running the wrapper forwards args to the installed AppImage
                run_res = subprocess.run(
                    [str(wrapper_path), "status"],
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(run_res.returncode, 0, msg=run_res.stderr)
                self.assertIn("fake-shiv status", run_res.stdout)

                # Re-running updates cleanly in place
                res2 = subprocess.run(
                    ["sh", str(INSTALL_SH), "--appimage", "--dir", str(bin_dir)],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(res2.returncode, 0, msg=res2.stderr)

                # Uninstall removes installed artifacts
                res3 = subprocess.run(
                    ["sh", str(INSTALL_SH), "--uninstall", "--dir", str(bin_dir)],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(res3.returncode, 0, msg=res3.stderr)
                self.assertFalse(app_path.exists())
                self.assertFalse(wrapper_path.exists())
                self.assertFalse(desktop_path.exists())
        finally:
            server.shutdown()
            server.server_close()

    def test_sha256_mismatch_fails_closed_and_preserves_existing(self) -> None:
        fake_appimage = b"new-tampered-payload"
        routes = {
            "/releases/latest": b'{"tag_name": "v0.99.0"}',
            "/download/v0.99.0/Shiv-0.99.0-x86_64.AppImage": fake_appimage,
            "/download/v0.99.0/Shiv-0.99.0-x86_64.AppImage.sha256": (
                b"0000000000000000000000000000000000000000000000000000000000000000  Shiv-0.99.0-x86_64.AppImage\n"
            ),
        }
        server, base = _start_server(routes)
        try:
            with tempfile.TemporaryDirectory() as tmp:
                tmp_path = Path(tmp)
                data_home = tmp_path / "share"
                bin_dir = tmp_path / "bin"
                existing_app = data_home / "shiv" / "Shiv.AppImage"
                existing_app.parent.mkdir(parents=True)
                existing_app.write_bytes(b"original-good-binary")

                env = os.environ.copy()
                env.update(
                    {
                        "HOME": str(tmp_path),
                        "XDG_DATA_HOME": str(data_home),
                        "SHIV_INSTALL_OS": "Linux",
                        "SHIV_INSTALL_ARCH": "x86_64",
                        "SHIV_INSTALL_NIXOS": "0",
                        "SHIV_INSTALL_API_URL": f"{base}/releases/latest",
                        "SHIV_INSTALL_BASE_URL": f"{base}/download",
                    }
                )
                res = subprocess.run(
                    ["sh", str(INSTALL_SH), "--appimage", "--dir", str(bin_dir)],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertNotEqual(res.returncode, 0)
                self.assertIn("SHA-256 verification failed", res.stderr)
                self.assertEqual(existing_app.read_bytes(), b"original-good-binary")
        finally:
            server.shutdown()
            server.server_close()

    def test_nixos_detection_runs_nix_profile_install_and_upgrade(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            fake_bin = tmp_path / "fakebin"
            fake_bin.mkdir()
            log_file = tmp_path / "nix.log"
            state_file = tmp_path / "installed"
            fake_nix = fake_bin / "nix"
            fake_nix.write_text(
                f"#!/bin/sh\n"
                f"printf '%s\\n' \"$*\" >> \"{log_file}\"\n"
                f"if [ \"$1\" = \"profile\" ] && [ \"$2\" = \"list\" ]; then\n"
                f"  if [ -f \"{state_file}\" ]; then\n"
                f"    printf 'Name:               shiv\\nFlake attribute:    packages.x86_64-linux.default\\nOriginal flake URL: github:baxter-society/shiv/release\\n\\n'\n"
                f"  fi\n"
                f"  exit 0\n"
                f"fi\n"
                f"if [ \"$1\" = \"profile\" ] && [ \"$2\" = \"install\" ]; then\n"
                f"  touch \"{state_file}\"\n"
                f"fi\n"
                f"exit 0\n",
                encoding="utf-8",
            )
            fake_nix.chmod(0o755)

            env = os.environ.copy()
            env.update(
                {
                    "HOME": str(tmp_path),
                    "PATH": f"{fake_bin}:{env.get('PATH', '')}",
                    "SHIV_INSTALL_OS": "Linux",
                    "SHIV_INSTALL_NIXOS": "1",
                }
            )
            res1 = subprocess.run(
                ["sh", str(INSTALL_SH)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res1.returncode, 0, msg=res1.stderr)
            res2 = subprocess.run(
                ["sh", str(INSTALL_SH)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res2.returncode, 0, msg=res2.stderr)

            log = log_file.read_text(encoding="utf-8")
            self.assertIn(
                "profile install --accept-flake-config github:baxter-society/shiv/release",
                log,
            )
            self.assertNotIn("github:baxter-society/shiv\n", log)
            self.assertNotIn("github:baxter-society/shiv ", log)
            self.assertIn("profile upgrade --accept-flake-config shiv", log)
            self.assertNotIn("profile remove", log)

    def test_nixos_reinstalls_uncached_branch_onto_release(self) -> None:
        profiles = {
            "default-branch": (
                "Name:               shiv\n"
                "Flake attribute:    packages.x86_64-linux.default\n"
                "Original flake URL: github:baxter-society/shiv\n"
                "\n"
            ),
            "main": (
                "Name:               shiv\n"
                "Flake attribute:    packages.x86_64-linux.default\n"
                "Original flake URL: github:baxter-society/shiv/main\n"
                "\n"
            ),
            "legacy-main": (
                "0 github:baxter-society/shiv#packages.x86_64-linux.default "
                "github:baxter-society/shiv/deadbeef\n"
            ),
        }
        for label, profile_list in profiles.items():
            with self.subTest(profile=label):
                log = self._nixos_profile_log(profile_list)
                self.assertIn(
                    "profile install --accept-flake-config github:baxter-society/shiv/release",
                    log,
                )
                self.assertIn("profile remove", log)
                self.assertNotIn("profile upgrade", log)

    def test_nixos_upgrades_release_and_tag_pins_in_place(self) -> None:
        profiles = {
            "release": (
                "Name:               shiv\n"
                "Flake attribute:    packages.x86_64-linux.default\n"
                "Original flake URL: github:baxter-society/shiv/release\n"
                "Locked flake URL:   github:baxter-society/shiv/deadbeef\n"
                "\n"
            ),
            "legacy-release": (
                "0 flake:github:baxter-society/shiv/release#packages.x86_64-linux.default "
                "github:baxter-society/shiv/deadbeef\n"
            ),
            "tag": (
                "Name:               shiv\n"
                "Flake attribute:    packages.x86_64-linux.default\n"
                "Original flake URL: github:baxter-society/shiv/v0.32.2\n"
                "\n"
            ),
        }
        for label, profile_list in profiles.items():
            with self.subTest(profile=label):
                log = self._nixos_profile_log(profile_list)
                self.assertIn("profile upgrade", log)
                self.assertNotIn("profile remove", log)
                self.assertNotIn("profile install", log)

    def _nixos_profile_log(self, profile_list: str) -> str:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            fake_bin = tmp_path / "fakebin"
            fake_bin.mkdir()
            log_file = tmp_path / "nix.log"
            state_file = tmp_path / "installed"
            state_file.touch()
            fake_nix = fake_bin / "nix"
            fake_nix.write_text(
                "#!/bin/sh\n"
                f"printf '%s\\n' \"$*\" >> \"{log_file}\"\n"
                "if [ \"$1\" = \"profile\" ] && [ \"$2\" = \"list\" ]; then\n"
                "  if [ -f \"$SHIV_TEST_PROFILE_STATE\" ]; then\n"
                "    printf '%s' \"$SHIV_TEST_PROFILE_LIST\"\n"
                "  fi\n"
                "  exit 0\n"
                "fi\n"
                "exit 0\n",
                encoding="utf-8",
            )
            fake_nix.chmod(0o755)

            env = os.environ.copy()
            env.update(
                {
                    "HOME": str(tmp_path),
                    "PATH": f"{fake_bin}:{env.get('PATH', '')}",
                    "SHIV_INSTALL_OS": "Linux",
                    "SHIV_INSTALL_NIXOS": "1",
                    "SHIV_TEST_PROFILE_LIST": profile_list,
                    "SHIV_TEST_PROFILE_STATE": str(state_file),
                }
            )
            res = subprocess.run(
                ["sh", str(INSTALL_SH)],
                env=env,
                capture_output=True,
                text=True,
                check=False,
            )
            self.assertEqual(res.returncode, 0, msg=res.stderr + res.stdout)
            return log_file.read_text(encoding="utf-8")

    def test_macos_experimental_install(self) -> None:
        fake_zip = b"fake-macos-zip-bytes"
        digest = hashlib.sha256(fake_zip).hexdigest()
        routes = {
            "/releases/latest": b'{"tag_name": "v0.99.0"}',
            "/download/v0.99.0/Shiv-0.99.0-macos.zip": fake_zip,
            "/download/v0.99.0/Shiv-0.99.0-macos.zip.sha256": (
                f"{digest}  Shiv-0.99.0-macos.zip\n".encode()
            ),
            "/download/v0.99.0/Shiv-0.99.0-macos.zip.minisig": b"untrusted comment: mock\n",
        }
        server, base = _start_server(routes)
        try:
            with tempfile.TemporaryDirectory() as tmp:
                tmp_path = Path(tmp)
                fake_bin = tmp_path / "fakebin"
                fake_bin.mkdir()
                bin_dir = tmp_path / "bin"
                fake_minisign = fake_bin / "minisign"
                fake_minisign.write_text("#!/bin/sh\nexit 0\n", encoding="utf-8")
                fake_minisign.chmod(0o755)
                fake_ditto = fake_bin / "ditto"
                fake_ditto.write_text(
                    "#!/bin/sh\n"
                    "dest=\"$4\"\n"
                    "mkdir -p \"$dest/Shiv.app/Contents/MacOS\"\n"
                    "printf '#!/bin/sh\\necho macos-shiv\\n' > \"$dest/Shiv.app/Contents/MacOS/shiv\"\n"
                    "chmod 755 \"$dest/Shiv.app/Contents/MacOS/shiv\"\n",
                    encoding="utf-8",
                )
                fake_ditto.chmod(0o755)

                env = os.environ.copy()
                env.update(
                    {
                        "HOME": str(tmp_path),
                        "PATH": f"{fake_bin}:{env.get('PATH', '')}",
                        "SHIV_INSTALL_OS": "Darwin",
                        "SHIV_INSTALL_ARCH": "arm64",
                        "SHIV_INSTALL_API_URL": f"{base}/releases/latest",
                        "SHIV_INSTALL_BASE_URL": f"{base}/download",
                    }
                )
                res = subprocess.run(
                    ["sh", str(INSTALL_SH), "--dir", str(bin_dir)],
                    env=env,
                    capture_output=True,
                    text=True,
                    check=False,
                )
                self.assertEqual(res.returncode, 0, msg=res.stderr)
                self.assertIn("EXPERIMENTAL", res.stdout)
                self.assertTrue((tmp_path / "Applications" / "Shiv.app" / "Contents" / "MacOS" / "shiv").is_file())
                self.assertTrue((bin_dir / "shiv").is_symlink())
        finally:
            server.shutdown()
            server.server_close()


if __name__ == "__main__":
    unittest.main()
