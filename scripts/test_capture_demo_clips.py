import json
import pathlib
import tempfile
import unittest

from unittest import mock

import capture_demo_clips


class CaptureDemoClipsTests(unittest.TestCase):
    def test_clip_specs_are_valid_and_monotonic(self) -> None:
        self.assertEqual(capture_demo_clips.validate_clip_specs(), [])
        names = [c.name for c in capture_demo_clips.CLIP_SPECS]
        self.assertEqual(
            names,
            [
                "browse",
                "installed",
                "profiles",
                "complock",
                "themes",
                "repair",
                "integrations",
                "visibility",
            ],
        )

    def test_ensure_live_cache_rebuilds_underfilled_cache_with_prefetch_env(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cache_dir = pathlib.Path(tmp) / "live-cache"
            cache_dir.mkdir()
            (cache_dir / "thumbs.tsv").write_text(
                "\n".join(f"thumb-{i}.png\turl-{i}" for i in range(25)) + "\n",
                encoding="utf-8",
            )
            fake_bin = pathlib.Path(tmp) / "shiv"
            with mock.patch("capture_demo_clips.subprocess.run") as run_mock:
                result = capture_demo_clips.ensure_live_cache(
                    fake_bin,
                    cache_dir,
                    thumb_prefetch=72,
                    min_thumbs=60,
                )
            self.assertEqual(result, cache_dir)
            run_mock.assert_called_once()
            args, kwargs = run_mock.call_args
            self.assertEqual(args[0], [str(fake_bin), "--prepare-scene-cache", str(cache_dir)])
            self.assertEqual(kwargs["env"]["SHIV_SCENE_THUMB_PREFETCH"], "72")

            (cache_dir / "thumbs.tsv").write_text(
                "\n".join(f"thumb-{i}.png\turl-{i}" for i in range(65)) + "\n",
                encoding="utf-8",
            )
            with mock.patch("capture_demo_clips.subprocess.run") as run_mock:
                result = capture_demo_clips.ensure_live_cache(
                    fake_bin,
                    cache_dir,
                    thumb_prefetch=72,
                    min_thumbs=60,
                )
            self.assertEqual(result, cache_dir)
            run_mock.assert_not_called()

    def test_extract_first_rects_and_build_meta(self) -> None:
        lines = [
            json.dumps(
                {
                    "t": 0.0,
                    "n": 1,
                    "m": [
                        {"id": 1, "nm": "window-root/settings-theme-popup"},
                        {"id": 2, "nm": "settings-modes"},
                    ],
                    "e": [
                        [1, 996.0, 161.8, 145.0, 28.0, 1.0, 14.0, 0],
                        [2, 889.0, 112.2, 252.0, 28.0, 1.0, 8.0, 0],
                    ],
                }
            ),
            json.dumps(
                {
                    "t": 300.0,
                    "n": 1,
                    "m": [{"id": 3, "nm": "overlay/settings-theme-popover"}],
                    "e": [[3, 833.0, 194.0, 308.0, 392.0, 1.0, 12.0, 0]],
                }
            ),
        ]
        spec = capture_demo_clips.CLIPS_BY_NAME["themes"]
        with tempfile.TemporaryDirectory() as tmp:
            trace_path = pathlib.Path(tmp) / "trace.jsonl"
            trace_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
            meta = capture_demo_clips.build_clip_meta(spec, trace_path)

        self.assertEqual(meta["name"], "themes")
        self.assertEqual(meta["scene"], "settings-brass")
        self.assertEqual(meta["logicalSize"], [1280, 720])
        self.assertEqual(meta["rects"]["settings-theme-popup"], [996.0, 161.8, 145.0, 28.0])
        self.assertEqual(meta["rects"]["settings-theme-popover"], [833.0, 194.0, 308.0, 392.0])
        self.assertEqual(meta["rects"]["settings-modes"], [889.0, 112.2, 252.0, 28.0])


if __name__ == "__main__":
    unittest.main()
