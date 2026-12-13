import io
import pathlib
import tarfile
import tempfile
import unittest

import capture_screenshots


class CaptureScreenshotsTests(unittest.TestCase):
    def test_live_repo_manifest_is_valid(self) -> None:
        self.assertEqual(capture_screenshots.validate_manifest(), [])

    def test_validate_manifest_flags_untracked_docs_screenshot(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            docs_md = root / "screenshots.md"
            docs_md.write_text("![New](./assets/shiv-brand-new.webp)\n", encoding="utf-8")
            site_index = root / "index.astro"
            site_index.write_text("", encoding="utf-8")
            errors = capture_screenshots.validate_manifest(
                docs_md=docs_md,
                site_index=site_index,
            )
            self.assertTrue(
                any("shiv-brand-new.webp" in e for e in errors),
                f"expected missing screenshot error, got: {errors}",
            )

    def test_validate_manifest_flags_missing_scene_registration(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            scenes_rs = root / "scenes.rs"
            scenes_rs.write_text(
                'pub fn scene_table() { &[("only-one", load_one)] }\n',
                encoding="utf-8",
            )
            errors = capture_screenshots.validate_manifest(scenes_rs=scenes_rs)
            self.assertTrue(
                any("not registered" in e for e in errors),
                f"expected unregistered scene error, got: {errors}",
            )

    def test_pack_and_unpack_themes_archive_round_trip(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            src = root / "src"
            canonical = src / "shiv-complock.webp"
            img = src / "themes" / "deadchaps-dark" / "shiv-complock.webp"
            img.parent.mkdir(parents=True)
            canonical.write_bytes(b"RIFF\x01\x00\x00\x00WEBP")
            img.write_bytes(b"RIFF\x00\x00\x00\x00WEBP")

            archive = root / "site-screenshots.tar.gz"
            archive2 = root / "site-screenshots-2.tar.gz"
            self.assertEqual(capture_screenshots.pack_themes_archive(src, archive), 2)
            self.assertEqual(capture_screenshots.pack_themes_archive(src, archive2), 2)
            self.assertEqual(archive.read_bytes(), archive2.read_bytes())

            dest = root / "dest"
            self.assertEqual(capture_screenshots.unpack_themes_archive(archive, dest), 2)
            self.assertEqual(
                (dest / "shiv-complock.webp").read_bytes(),
                b"RIFF\x01\x00\x00\x00WEBP",
            )
            self.assertEqual(
                (dest / "themes" / "deadchaps-dark" / "shiv-complock.webp").read_bytes(),
                b"RIFF\x00\x00\x00\x00WEBP",
            )

    def test_unpack_themes_rejects_unexpected_top_level_file(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            bad = root / "bad.tar.gz"
            with tarfile.open(bad, "w:gz") as tf:
                info = tarfile.TarInfo("evil.webp")
                data = b"nope"
                info.size = len(data)
                tf.addfile(info, io.BytesIO(data))
            with self.assertRaises(ValueError):
                capture_screenshots.unpack_themes_archive(bad, root / "out")

    def test_pack_themes_rejects_empty_directory(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            (root / "themes").mkdir()
            with self.assertRaises(ValueError):
                capture_screenshots.pack_themes_archive(root, root / "out.tar.gz")

    def test_unpack_themes_rejects_traversal_and_symlinks(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = pathlib.Path(tmp)
            bad = root / "bad.tar.gz"
            with tarfile.open(bad, "w:gz") as tf:
                info = tarfile.TarInfo("themes/../evil.webp")
                data = b"nope"
                info.size = len(data)
                tf.addfile(info, io.BytesIO(data))
            with self.assertRaises(ValueError):
                capture_screenshots.unpack_themes_archive(bad, root / "out")

            symlink_tar = root / "symlink.tar.gz"
            with tarfile.open(symlink_tar, "w:gz") as tf:
                link = tarfile.TarInfo("themes/deadchaps-dark/shiv-complock.webp")
                link.type = tarfile.SYMTYPE
                link.linkname = "/etc/passwd"
                tf.addfile(link)
            with self.assertRaises(ValueError):
                capture_screenshots.unpack_themes_archive(symlink_tar, root / "out2")


if __name__ == "__main__":
    unittest.main()
