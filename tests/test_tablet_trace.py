"""Offline tests for the tablet trace reader."""
import unittest

from tablet.touch_trace import runs


COST = "tick_ns=25 paint_ns=100 bridge_ns=10 lim_cut=0 L=0:Draw:1:100 L=1:Text:4:74"
END = "frameTimeNs=102 start_ns=109 native_ns=140 total_ns=150 painted=1"


class TouchTraceTests(unittest.TestCase):
    def test_two_inputs_preserve_scopes_and_clip_unrelated_content(self):
        first, second = runs(["input_ns=100", "unrelated", COST, END, "input_ns=109",
                              COST, END.replace("painted=1", "painted=0")])
        self.assertEqual(first[0]["scopes"], [(0, "Draw", 1, 100), (1, "Text", 4, 74)])
        self.assertEqual(first[0]["done_offset_ms"], 159 / 1e6)
        self.assertFalse(second[0]["painted"])
        self.assertNotIn("unrelated", str(first))

    def test_orphans_never_cross_an_input(self):
        self.assertEqual(runs([COST, "input_ns=100", END, COST, "input_ns=109", END]),
                         [[], []])
        self.assertEqual(runs(["input_ns=121", COST, END]), [[]])
        self.assertEqual(len(runs(["input_ns=100", COST, END, END])[0]), 1)

    def test_coarse_phase_costs_survive_cut(self):
        row = runs(["input_ns=100", COST.replace("lim_cut=0", "lim_cut=1"), END])[0][0]
        self.assertNotIn("scopes", row)
        self.assertEqual(row["paint_ns"], 100)

    def test_restart_is_rejected(self):
        with self.assertRaises(ValueError):
            runs(["input_ns=100", "input_ns=1"])


if __name__ == "__main__":
    unittest.main()
