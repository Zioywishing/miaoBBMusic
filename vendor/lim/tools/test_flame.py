import unittest

import flame


class TestFlame(unittest.TestCase):
    def setUp(self):
        self.callback = {
            "total_ns": 100, "native_ns": 93, "painted": True, "done_offset_ms": 6,
            "scopes": [[0, "FrameUpdate", 1, 85], [1, "Text", 20, 27],
                       [1, "Layout", 1, 40], [3, "Measure", 2, 11]],
        }

    def test_inclusive_to_self_and_folded(self):
        frames = flame.load_run({"callbacks": [self.callback] * 2}, "test")["frames"]
        self.assertEqual([n[-1] for n in frames[0]["nodes"]], [7, 8, 18, 27, 29, 11])
        result = flame.folded(frames)
        self.assertIn("Frame;Native;FrameUpdate;Layout;Measure 22\n", result)
        self.assertEqual(sum(int(x.split()[-1]) for x in result.splitlines()), 200)

    def test_uninstrumented_frames_never_become_zero_time_samples(self):
        with self.assertRaisesRegex(ValueError, "no valid scopes"):
            flame.load_run({"callbacks": [{"total_ns": 10}]}, "x")
        run = flame.load_run({"native": {"callbacks": [{}, self.callback]},
                              "surfaceflinger": {"refresh_period_ns": 8333333}}, "x")
        self.assertEqual((run["hz"], run["count"], len(run["frames"])), (120, 2, 1))

    def test_invalid_parent_counts_and_spans(self):
        for change in ({"native_ns": 101}, {"scopes": [[1, "A", 1, 1]]},
                       {"scopes": [[0, "A", 0, 1]]}, {"scopes": [[0, "A", 1, -1]]},
                       {"scopes": [[0, "A", 2, 70], [0, "B", 1, 30]]},
                       {"scopes": [[0, "bad;label", 1, 1]]},
                       {"scopes": [[0, "A", 1, 1]] * 65}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                flame.pack({**self.callback, **change})

    def test_missing_tree_keeps_measured_phases_on_the_slowest_frame(self):
        slow = dict(total_ns=200, native_ns=190, tick_ns=10, paint_ns=160, bridge_ns=5)
        run = flame.load_run({"callbacks": [self.callback, slow]}, "test")
        self.assertEqual(len(run["frames"]), 2)
        self.assertTrue(run["frames"][1]["coarse"])
        self.assertEqual(run["frames"][1]["nodes"][3][1:], ["Paint", 1, 160, 160])
        self.assertFalse(run["frames"][0]["coarse"])

    def test_html_payload_is_inert(self):
        title = "</script><img src=x onerror=alert(1)>"
        html = flame.render([flame.load_run({"callbacks": [self.callback]}, title)])
        self.assertNotIn(title, html)
        self.assertIn(r"\u003c/script>", html)
        self.assertNotIn("/*RUNS*/", html)


if __name__ == "__main__":
    unittest.main()
