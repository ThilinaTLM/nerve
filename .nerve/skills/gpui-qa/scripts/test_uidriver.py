#!/usr/bin/env python3
"""Tests for the pure parts of uidriver (tree model, selectors, audit rules)."""

import argparse
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from uidriver import (  # noqa: E402
    PROFILES, DriverError, Rect, Session, audit, build_tree, distinct_times, format_tree, image_diff,
    lab_args, motion_bursts, parse_selector)
import perftrace  # noqa: E402

VIEWPORT = Rect(0, 0, 400, 300)


def node(role, name="", bounds=None, states=("enabled", "focusable"), children=()):
    return {"role": role, "name": name, "bounds": bounds, "states": list(states), "children": list(children)}


def snap(*children, viewport=VIEWPORT, scale=1.0):
    return build_tree({"children": list(children)}, viewport, scale)


def rules(findings):
    return sorted((f["rule"], f["ref"]) for f in findings)


class TreeTests(unittest.TestCase):
    def test_refs_paths_and_duplicate_siblings(self):
        s = snap(node("panel", "", [0, 0, 400, 300], children=[
            node("button", "Play", [0, 0, 50, 50]), node("button", "Play", [60, 0, 50, 50])]))
        self.assertEqual([n.ref for n in s.nodes], ["e1", "e2", "e3"])
        self.assertNotEqual(s.nodes[1].path, s.nodes[2].path)
        self.assertEqual(s.nodes[2].path[-1], ("button", "Play", 1))
        self.assertIs(s.nodes[1].parent, s.nodes[0])

    def test_visible_rect_is_clipped_by_ancestors_and_window(self):
        s = snap(node("panel", "", [0, 50, 400, 100], children=[
            node("button", "Half", [0, 125, 40, 50]), node("button", "Below", [0, 200, 40, 40])]),
            node("button", "Edge", [380, 0, 40, 20]))
        half, below, edge = s.nodes[1], s.nodes[2], s.nodes[3]
        self.assertEqual(half.visible, Rect(0, 125, 40, 25))
        self.assertTrue(below.visible.empty)
        self.assertEqual(edge.visible, Rect(380, 0, 20, 20))

    def test_unknown_bounds_are_none(self):
        s = snap(node("frame", "Window", [-1, -1, -1, -1]))
        self.assertIsNone(s.nodes[0].bounds)
        self.assertIsNone(s.nodes[0].visible)

    def test_signature_changes_with_layout(self):
        a = snap(node("button", "A", [0, 0, 10, 10]))
        b = snap(node("button", "A", [0, 1, 10, 10]))
        self.assertNotEqual(a.signature(), b.signature())
        self.assertEqual(a.signature(), snap(node("button", "A", [0, 0, 10, 10])).signature())

    def test_format_marks_hidden_and_unfocusable(self):
        s = snap(node("panel", "", [0, 0, 400, 100], children=[
            node("button", "Gone", [0, 200, 10, 10]), node("page tab", "Tab", [0, 0, 10, 10], states=("enabled",))]))
        text = format_tree(s, interactive_only=True)
        self.assertIn("e2 button 'Gone' [0, 200, 10, 10] [hidden]", text)
        self.assertIn("[not-focusable]", text)


class SelectorTests(unittest.TestCase):
    def setUp(self):
        self.s = snap(node("button", "Open Settings", [0, 0, 10, 10]), node("entry", "Search", [0, 0, 10, 10]))

    def test_forms(self):
        self.assertEqual([n.ref for n in self.s.find("button")], ["e1"])
        self.assertEqual([n.ref for n in self.s.find("button:settings")], ["e1"])
        self.assertEqual([n.ref for n in self.s.find("button=Settings")], [])
        self.assertEqual([n.ref for n in self.s.find(":search")], ["e2"])
        self.assertEqual([n.ref for n in self.s.find("~^Open")], ["e1"])
        self.assertEqual([n.ref for n in self.s.find("page tab")], [])

    def test_rejects_garbage(self):
        with self.assertRaises(DriverError):
            parse_selector("Button!")

    def test_session_names_are_validated(self):
        with self.assertRaises(DriverError):
            Session.path("../escape")
        self.assertEqual(Session.path("phone-1").name, "phone-1.json")


class AuditTests(unittest.TestCase):
    def test_unlabeled_interactive_only(self):
        s = snap(node("button", "", [0, 0, 50, 50]), node("panel", "", [0, 60, 50, 50]))
        self.assertEqual(rules(audit(s)), [("unlabeled", "e1")])

    def test_unnamed_group_of_controls(self):
        s = snap(node("page tab list", "", [0, 0, 200, 60], children=[
            node("page tab", "Movies", [0, 0, 100, 60])]),
            node("list", "", [0, 70, 200, 60]))
        self.assertEqual(rules(audit(s)), [("unlabeled", "e1")])

    def test_overlap_ignores_nesting_and_focus_rings(self):
        s = snap(
            node("button", "Card", [0, 0, 100, 100], children=[node("button", "Inner", [60, 0, 40, 40])]),
            # Hosts touching within their ring insets are fine.
            node("button", "A", [110, 0, 40, 40]), node("button", "B", [144, 0, 40, 40]),
            # A real collision.
            node("entry", "Search", [200, 0, 120, 40]), node("button", "Tab", [290, 0, 60, 40]))
        self.assertEqual([(f["rule"], f["name"], f["other"]["name"]) for f in audit(s)],
                         [("overlap", "Search", "Tab")])

    def test_small_targets_use_logical_pixels(self):
        # At scale 2, 48 physical px is 24 logical (the minimum); 40 is 20.
        s = snap(node("button", "Ok", [0, 0, 48, 48]), node("button", "Tiny", [100, 0, 40, 40]),
                 viewport=Rect(0, 0, 800, 600), scale=2.0)
        self.assertEqual(rules(audit(s, "desktop")), [("small-target", "e2")])
        self.assertTrue(all(spec["min_target"] == 24 for spec in PROFILES.values()))

    def test_cut_off_by_window_but_not_by_scroll_container(self):
        s = snap(
            node("button", "Wide header", [300, 0, 160, 40]),
            node("button", "Below the fold", [0, 280, 40, 40]),
            node("scroll pane", "", [0, 50, 400, 200], children=[node("button", "Row item", [350, 60, 100, 100])]))
        self.assertEqual([(f["rule"], f["name"]) for f in audit(s)], [("cut-off", "Wide header")])


class DiffTests(unittest.TestCase):
    def test_changed_pixels_bounds_and_size_mismatch(self):
        from PIL import Image
        with tempfile.TemporaryDirectory() as tmp:
            a, b, c = (Path(tmp) / n for n in ("a.png", "b.png", "c.png"))
            Image.new("RGB", (20, 10), (0, 0, 0)).save(a)
            img = Image.new("RGB", (20, 10), (0, 0, 0))
            for x in (3, 4):
                img.putpixel((x, 5), (9, 9, 9))
            img.save(b)
            Image.new("RGB", (10, 10)).save(c)
            self.assertEqual(image_diff(a, a)["changed_pixels"], 0)
            result = image_diff(a, b, Path(tmp) / "marked.png")
            self.assertEqual((result["changed_pixels"], result["bounds"]), (2, [3, 5, 2, 1]))
            self.assertTrue(Path(result["image"]).exists())
            self.assertEqual(image_diff(a, b, threshold=9)["changed_pixels"], 0)
            self.assertFalse(image_diff(a, c)["same_size"])


class FrameRateTests(unittest.TestCase):
    def test_compression_noise_is_not_a_distinct_frame(self):
        diffs = [(0.0, 3), (1 / 60, 40), (2 / 60, 12), (3 / 60, 13)]
        self.assertEqual(distinct_times(diffs), [1 / 60, 3 / 60])

    def test_bursts_split_on_stillness_and_report_rate(self):
        at_60 = [0.5 + i / 60 for i in range(13)]  # 200 ms of motion at 60 fps
        at_30 = [2.0 + i / 30 for i in range(7)]   # 200 ms at the inactive-window cap
        bursts = motion_bursts(at_60 + at_30 + [4.0])
        self.assertEqual([b["frames"] for b in bursts], [13, 7, 1])
        self.assertEqual([b["rate"] for b in bursts], [60.0, 30.0, None])
        self.assertEqual(bursts[0]["ms"], 200)

    def test_no_motion_is_no_burst(self):
        self.assertEqual(motion_bursts([]), [])


class LabArgsTests(unittest.TestCase):
    def test_only_chosen_flags_reach_the_lab(self):
        args = argparse.Namespace(option="all", state=None, lab_size="panel", alone=True)
        self.assertEqual(lab_args(args), ["--option", "all", "--size", "panel", "--alone"])


class PerfTraceTests(unittest.TestCase):
    RUN = [
        {"k": "start", "pid": 1},
        {"k": "draw", "t": 100, "ms": 2.0, "rl": 1.0, "pp": 0.5, "pt": 0.5, "inv": 2},
        {"k": "draw", "t": 200, "ms": 20.0, "rl": 15.0, "pp": 3.0, "pt": 2.0, "inv": 4, "ri": 16.6},
        {"k": "view", "t": 201, "n": "TranscriptView", "p": "request_layout", "ms": 12.0},
        {"k": "task", "t": 300, "loc": "nerve-app/src/hub.rs:540", "ms": 3.0},
        {"k": "tick", "t": 350, "polls": 10, "poll_ms": 1.0,
         "r": {"Workspace": 2, "StatusBar": 2, "TranscriptView": 1}, "c": {"client.stream": 4}},
    ]

    def write(self, records, extra=""):
        f = tempfile.NamedTemporaryFile("w", suffix=".jsonl", delete=False)
        f.write("\n".join(json.dumps(r) for r in records) + "\n" + extra)
        f.close()
        return Path(f.name)

    def test_read_keeps_the_last_run_and_skips_a_partial_line(self):
        path = self.write([{"k": "start"}, {"k": "draw", "t": 1, "ms": 1}] + self.RUN, '{"k": "dr')
        records = perftrace.read(path)
        self.assertEqual(len(records), len(self.RUN))

    def test_summary_counts_late_draws_renders_per_draw_and_groups_slow_work(self):
        s = perftrace.summarize(perftrace.read(self.write(self.RUN)), seconds=1.0)
        self.assertEqual((s["draws"], s["late"]), (2, 1))
        self.assertEqual(s["renders"]["Workspace"], 2)
        self.assertEqual(s["slow_work"][0]["name"], "task nerve-app/src/hub.rs:540")
        self.assertAlmostEqual(s["main_busy"], 0.03)  # (2 + 20 + 3 + 1) ms of 1 s
        text = perftrace.format_summary(s)
        self.assertIn("renders/draw  Workspace 1.00  StatusBar 1.00  TranscriptView 0.50", text)
        self.assertIn("client.stream 4.0", text)

    def test_window_and_timeline_slice_by_app_time(self):
        records = perftrace.read(self.write(self.RUN))
        self.assertEqual([r["t"] for r in perftrace.window(records, last_s=0.1)], [300, 350])
        lines = perftrace.timeline(records, 0.2).splitlines()
        self.assertEqual(len(lines), 2)
        self.assertIn("late   1", lines[0])

    def test_cpu_report_rows_and_threads(self):
        symbols = ("# Samples: 2K of event 'cpu-clock'\n"
                   "    12.50%  nerve-gpui         [.] taffy::compute::flexbox::compute   -   -\n"
                   "     3.00%  libnvidia-glcore.so  [.] 0x0000000000a00844\n"
                   "     2.00%  libnvidia-glcore.so  [.] 0x0000000000a0f562\n")
        lines = perftrace.format_cpu(symbols).splitlines()
        self.assertEqual(lines[1:], [" 12.50%  taffy::compute::flexbox::compute",
                                     "  5.00%  [libnvidia-glcore.so] (no symbols)"])
        threads = "    78.10%   745:nerve-gpui     \n    12.12%   658:nerve-gpui\n"
        self.assertEqual(perftrace.format_threads(threads, 658), "threads  nerve-gpui 745 78.10%  main 12.12%")

if __name__ == "__main__":
    unittest.main()
