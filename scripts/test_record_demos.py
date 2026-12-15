import json
import pathlib
import tempfile
import unittest

import record_demos


class RecordDemosTests(unittest.TestCase):
    def test_trace_index_parses_frames_and_matches_keys(self) -> None:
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
                        [1, 800.0, 220.0, 140.0, 32.0, 1.0, 14.0, 0],
                        [2, 740.0, 160.0, 252.0, 32.0, 1.0, 8.0, 0],
                    ],
                }
            ),
            json.dumps(
                {
                    "t": 1250.0,
                    "n": 1,
                    "m": [{"id": 3, "nm": "overlay/settings-theme-popover"}],
                    "e": [[3, 640.0, 256.0, 308.0, 392.0, 1.0, 12.0, 0]],
                }
            ),
            json.dumps(
                {
                    "t": 5050.0,
                    "n": 1,
                    "g": [3],
                }
            ),
        ]
        with tempfile.TemporaryDirectory() as tmp:
            trace_path = pathlib.Path(tmp) / "trace.jsonl"
            trace_path.write_text("\n".join(lines) + "\n", encoding="utf-8")
            idx = record_demos.TraceIndex.from_jsonl(trace_path)

        self.assertEqual(idx.rect_at("settings-theme-popup", 0.5), (800.0, 220.0, 140.0, 32.0))
        self.assertEqual(idx.rect_at("settings-modes", 0.5), (740.0, 160.0, 252.0, 32.0))
        self.assertIsNone(idx.rect_at("settings-theme-popover", 0.5))
        self.assertEqual(
            idx.first_rect("settings-theme-popover", after_t=1.20),
            (640.0, 256.0, 308.0, 392.0),
        )
        self.assertIsNone(idx.rect_at("settings-theme-popover", 5.20))

    def test_camera_track_and_focus_framing(self) -> None:
        track = record_demos.CameraTrack(
            keyframes=[
                record_demos.CameraKeyframe(0.0, 960.0, 540.0, 1.0),
                record_demos.CameraKeyframe(1.0, 1200.0, 620.0, 1.5, ease="quint"),
            ]
        )
        self.assertEqual(track.sample(-0.2), (960.0, 540.0, 1.0))
        self.assertEqual(track.sample(0.5), (1080.0, 580.0, 1.25))
        self.assertEqual(track.sample(1.5), (1200.0, 620.0, 1.5))

        cx, cy, zoom = record_demos.focus_camera_on_rect(
            (640.0, 256.0, 308.0, 392.0),
            logical_size=(1280, 720),
            win_rect=record_demos.BASE_WIN_RECT,
            zoom=1.54,
            screen_y_bias=0.585,
        )
        self.assertAlmostEqual(zoom, 1.54)
        self.assertGreaterEqual(cx, record_demos.BASE_WIN_RECT[0])
        self.assertLessEqual(cx, record_demos.BASE_WIN_RECT[0] + record_demos.BASE_WIN_RECT[2])
        self.assertGreaterEqual(cy, record_demos.BASE_WIN_RECT[1])
        self.assertLessEqual(cy, record_demos.BASE_WIN_RECT[1] + record_demos.BASE_WIN_RECT[3])

    def test_beat_alpha_and_offset_envelope(self) -> None:
        a_before, _ = record_demos.beat_alpha_and_offset(0.10, 0.20, 2.00)
        self.assertEqual(a_before, 0.0)

        a_mid, off_mid = record_demos.beat_alpha_and_offset(1.00, 0.20, 2.00)
        self.assertEqual(a_mid, 1.0)
        self.assertEqual(off_mid, 0.0)

        a_in, off_in = record_demos.beat_alpha_and_offset(0.30, 0.20, 2.00, fade_in=0.20)
        self.assertGreater(a_in, 0.0)
        self.assertLess(a_in, 1.0)
        self.assertGreater(off_in, 0.0)

        a_after, _ = record_demos.beat_alpha_and_offset(2.10, 0.20, 2.00)
        self.assertEqual(a_after, 0.0)

    def test_theme_switch_demo_manifest_is_valid(self) -> None:
        spec = record_demos.DEMOS["theme-switch"]
        self.assertEqual(record_demos.validate_demo_spec(spec), [])
        self.assertEqual(spec.scene, "settings-brass")
        taps = [ev.get("key") for ev in spec.script_events if ev.get("type") == "tap"]
        self.assertIn("settings-theme-popup", taps)
        self.assertIn("settings-modes-seg-2", taps)
        self.assertIn("settings-modes-seg-1", taps)


if __name__ == "__main__":
    unittest.main()
