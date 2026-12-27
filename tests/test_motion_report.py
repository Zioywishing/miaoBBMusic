"""Synthetic, offline motion_report tests. Run with python3 -B this_file.py."""
import unittest

import motion_report as motion


MS = motion.MS
T = 1_000_000_000


def callback(start, cost, painted=1):
    return {"start_ns": T + start * MS, "total_ns": cost * MS,
            "done_ns": T + (start + cost) * MS, "painted": painted}


def sample(*callbacks):
    return {"timing": {"event": "tap", "basis": "input_monotonic", "origin_ns": T},
            "native": {"action_up_ns": T, "callbacks": list(callbacks),
                       "completed_0_320ms": {"coverage": "complete"}}}


class MotionTests(unittest.TestCase):
    def test_tail_crossing_and_recovery(self):
        run = sample(callback(1, 3, 0), callback(15, 12), callback(40, 5),
                     callback(60, 5), callback(100, 5), callback(144, 8),
                     callback(156, 11), callback(170, 3), callback(190, 23),
                     callback(220, 1, 0), callback(305, 60), callback(800, 90))
        n = motion.analyze(run, 160)["native"]
        self.assertEqual(n["first"]["done_ms"], 27)
        self.assertEqual(n["painted_count"], 5)
        self.assertEqual(n["tail"]["done_ms"], 152)
        self.assertEqual(n["tail_interval_ms"], 47)
        self.assertEqual(n["crossing"]["total_ms"], 11)
        self.assertEqual(n["recovery"]["first"]["total_ms"], 3)
        self.assertEqual(n["recovery"]["peak"]["total_ms"], 23)
        self.assertEqual(n["post"]["peak"]["total_ms"], 60)
        self.assertEqual(n["post"]["painted_count"], 3)

    def test_closed_deadline_and_no_implicit_frames(self):
        run = sample(callback(153, 7), callback(160, 10))
        n = motion.analyze(run, 160)["native"]
        self.assertEqual(n["painted_count"], 1)
        self.assertEqual(n["tail_to_deadline_ms"], 0)
        self.assertIsNone(n["middle"]["max_ms"])
        self.assertIsNone(n["crossing"])
        self.assertEqual(n["recovery"]["peak"]["done_ms"], 170)
        late = motion.analyze(sample(callback(165, 12)), 160)["native"]
        self.assertEqual(late["first"]["done_ms"], 177)
        self.assertIsNone(late["tail"])
        self.assertIsNone(late["recovery"]["first"])

    def test_quiet_and_no_paint_break_chains_but_long_work_remains(self):
        run = sample(callback(10, 5), callback(17, 2, 0), callback(27, 3),
                     callback(112, 8), callback(130, 60), callback(300, 6),
                     callback(380, 20))
        n = motion.analyze(run, 320)["native"]
        self.assertEqual(n["middle"]["gaps_ms"], [70])
        self.assertEqual([g["reason"] for g in n["excluded_gaps"]],
                         ["interrupted", "quiet", "quiet"])
        self.assertIsNone(n["tail_interval_ms"])
        self.assertIsNone(n["recovery"]["peak"])
        self.assertEqual(n["post"]["peak"]["total_ms"], 20)

    def test_no_proxy_no_legacy_inference(self):
        run = sample(callback(12, 5, None))
        self.assertEqual(motion.analyze(run, 160)["native"]["status"], "no_painted_tags")
        run["timing"]["basis"] = "command_proxy"
        del run["native"]["action_up_ns"]
        self.assertEqual(motion.analyze(run, 160)["native"]["status"], "no_input")
        run["timing"]["event"] = "swipe"
        with self.assertRaises(ValueError):
            motion.analyze(run, 160)

    def test_sf_is_independent_clips_to_duration_and_rechecks_coverage(self):
        run = sample(callback(20, 6), callback(38, 5))
        run["surfaceflinger"] = {
            "input_ns": T, "refresh_period_ns": 8_333_333, "status": "observed",
            "first_valid_ns": T - 1, "last_valid_ns": T + 220 * MS,
            "presented_0_320ms": {
                "coverage": "partial",
                "present_ns": [T + i * MS for i in (5, 42, 42, 160, 220)] + [0, 2**63-1],
            },
        }
        row = motion.analyze(run, 160)
        sf = row["surfaceflinger"]
        self.assertEqual(row["refresh_hz"], 120)
        self.assertEqual(sf["status"], "bracketed")
        self.assertEqual(sf["present_count"], 3)
        self.assertEqual(sf["before_first_painted"], 1)
        self.assertEqual(sf["first_after_duration_ms"], 220)
        self.assertEqual(row["native"]["middle"]["over_1_5_periods"], {"60": 0, "120": 1})
        run["surfaceflinger"]["refresh_period_ns"] = 16_666_666
        row = motion.analyze(run, 320)
        self.assertEqual(row["refresh_hz"], 60)
        self.assertEqual(row["surfaceflinger"]["status"], "partial")
        self.assertIsNone(row["surfaceflinger"]["first_after_duration_ms"])
        run["surfaceflinger"]["input_ns"] += 1
        self.assertEqual(motion.analyze(run, 160)["surfaceflinger"]["status"], "input_mismatch")

    def test_unknown_cadence_and_missing_sf(self):
        run = sample(callback(12, 10))
        row = motion.analyze(run, 160)
        self.assertIsNone(row["refresh_hz"])
        self.assertEqual(row["surfaceflinger"]["status"], "unavailable")
        self.assertEqual(motion.analyze(run, 160, 60)["refresh_source"], "fixed_hz")


if __name__ == "__main__":
    unittest.main()
