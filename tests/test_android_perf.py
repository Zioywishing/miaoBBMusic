"""Offline Android timing tests. No device or capture command is used."""
import subprocess
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

import android_perf as perf


APP = "com.miaobili.lim"
PKG = APP + ".fixtures"
LAYER = PKG + "/com.miaobili.lim.MainActivity#1234"
T = 1_000_000_000
MS = perf.MS


def latency(*times):
    return "\r\n".join([LAYER, "8333333", *(f"1\t{t}\t2" for t in times)])


class ScopeTests(unittest.TestCase):
    def test_inclusive_time_and_nested_scopes(self):
        self.assertEqual(perf.scope_tree("tick_ns=1"), None)
        self.assertEqual(perf.scope_tree("tick_ns=1 lim_cut=0 L=0:Draw:1:99 L=1:Text:7:90"),
                         [[0, "Draw", 1, 99], [1, "Text", 7, 90]])

    def test_reject_truncated_corrupt_or_out_of_order_scopes(self):
        for line in ("lim_cut=1 L=0:Draw:1:8", "lim_cut=0 L=1:Draw:1:9",
                     "lim_cut=0 L=0:Draw:1:10 L=1:A:1:6 L=1:B:1:6",
                     "lim_cut=0 L=0:text!:1:8", "lim_cut=0 L=0:Draw:0:8",
                     "lim_cut=0 " + "L=0:A:1:3 "*65):
            self.assertEqual(perf.scope_tree(line), [])


class SurfaceFlingerTests(unittest.TestCase):
    def test_unique_actual_presents_in_closed_window(self):
        data = latency(T-1, T+320*MS, T, T+10*MS, T+10*MS, T+320*MS+1)
        result = perf.surfaceflinger(data, PKG, T, 2000)
        w = result["presented_0_320ms"]
        self.assertEqual(w["coverage"], "bracketed")
        self.assertEqual(w["present_ns"], [T, T+10*MS, T+320*MS])
        self.assertEqual(w["first_present_ms"], 0)
        self.assertEqual(w["interval_median_ms"], 160)
        self.assertEqual(w["interval_p95_ms"], 310)
        self.assertEqual(perf.sf_columns(result)["sf_0_320_present_count"], 3)

    def test_pending_zero_malformed_and_future(self):
        data = latency(0, -1, 2**63-1, 2**64-1) + f"\n{T} 0 {T}\n1 {T}\n1 {T} invalid"
        self.assertEqual(perf.surfaceflinger(data, PKG, T, None)["status"], "no_valid_present")
        data += f"\n1 {T+20*MS} 2\n1 {T+40*MS} 2"
        sf = perf.surfaceflinger(data, PKG, T, 1030)
        self.assertEqual(sf["valid_count"], 1)
        w = sf["presented_0_320ms"]
        self.assertEqual(w["coverage"], "partial")
        self.assertEqual(w["first_present_ms"], 20)
        self.assertIsNone(w["interval_median_ms"])
        self.assertIsNone(w["interval_p95_ms"])

    def test_empty_window_requires_coverage(self):
        early, late = T-1, T+320*MS+1
        sf = perf.surfaceflinger(latency(early, late), PKG, T, 2000)
        self.assertEqual(sf["presented_0_320ms"]["present_count"], 0)
        self.assertIsNone(sf["presented_0_320ms"]["first_present_ms"])
        for stamp in (early, late):
            sf = perf.surfaceflinger(latency(stamp), PKG, T, 2000)
            self.assertEqual(sf["status"], "no_overlap")
            self.assertIsNone(perf.sf_columns(sf)["sf_0_320_present_count"])

    def test_optional_and_unsupported(self):
        self.assertIsNone(perf.surfaceflinger("", PKG, T, 2000))
        for data, status, expected in [
            ("", "recorded", "unavailable"),
            (latency(T), "layer_changed", "layer_changed"),
            (LAYER+"\nPermission denied", None, "unsupported"),
            (latency(T).replace("8333333", "0"), None, "unsupported"),
            (latency(T).replace(PKG, APP), None, "layer_mismatch"),
            (latency(T).replace("#1234", "#1234 extra"), None, "layer_mismatch"),
        ]:
            with self.subTest(expected=expected):
                sf = perf.surfaceflinger(data, PKG, T, 2000, status)
                self.assertEqual(sf["status"], expected)
                self.assertIsNone(perf.sf_columns(sf)["sf_0_320_present_count"])

    def test_capture_layer_filter(self):
        # Only run the shell's pure string filter against synthetic stdin.
        source = Path(__file__).with_name("android_capture.sh").read_text(encoding="utf-8")
        function = source[source.index("unique_layer() {"):source.index("current_layer() {")]
        self.assertNotIn("adb", function)
        self.assertNotIn("dumpsys", function)
        other = LAYER.replace(PKG, APP)
        noise = [f"SurfaceView[{LAYER}]", LAYER+" extra", LAYER[:-4], LAYER+"a",
                 LAYER.replace(".", "x"), LAYER.replace("MainActivity", "OtherActivity")]
        for pkg, names, expected in [
            (PKG, noise+[other, LAYER], LAYER),
            (APP, noise+[other, LAYER], other),
            (PKG, noise+[other], ""),
            (PKG, [LAYER, LAYER+"5"], ""),
        ]:
            with self.subTest(pkg=pkg, expected=expected):
                process = subprocess.run(["sh", "-c", function+"\npkg=$1\nunique_layer", "test", pkg],
                                         text=True, input="\n".join(names)+"\n", capture_output=True)
                self.assertEqual(process.stdout.strip(), expected)
                self.assertEqual(process.returncode==0, bool(expected))

    def test_no_command_proxy_and_separate_renderers(self):
        files = {
            "meta":(f"package={PKG}\npid=41\nforeground_before={PKG}\nforeground_after={PKG}\n"
                    "event=tap\ncommand_uptime=0.99\nreturn_uptime=1.01\nsf_status=recorded"),
            "frames":(f"Uptime: 2000 Realtime: 2000\nGraphics info for pid 41 [{PKG}]\n"
                      "Stats since: 100 ns\nTotal frames rendered: 0"),
            "display":latency(T-1, T+40*MS, T+400*MS),
        }
        args = SimpleNamespace(package=PKG, window=None, hz=None, confirmed_foreground=None,
                               event=None, input_ns=None, command_uptime=None, return_uptime=None,
                               first_swap_ns=None, first_video_ns=None)
        with patch.object(perf, "read", lambda path, required=False: files.get(path.stem[4:], "")):
            run = perf.analyze("run", args)
            self.assertEqual(run["timing"]["basis"], "command_proxy")
            self.assertEqual(run["surfaceflinger"]["status"], "no_input")
            rows = ["input_ns=500000000", f"input_ns={T}", "tick_ns=10 paint_ns=100 bridge_ns=20",
                    f"first_swap_ns={T+10*MS}", f"start_ns={T} total_ns={15*MS} painted=1",
                    f"start_ns={T+20*MS} total_ns={5*MS} painted=0",
                    f"start_ns={T+310*MS} total_ns={10*MS} painted=1",
                    f"start_ns={T+319*MS} total_ns={2*MS} painted=1"]
            files["logcat"] = "\n".join("12-26 12:01:10.123 41 41 I MiaoBiliLIM: "+r for r in rows)
            run = perf.analyze("run", args)
            row = next(perf.csv_rows(run))
            self.assertEqual(row["frames"], 0)
            self.assertEqual(row["native_0_320_callbacks"], 3)
            self.assertEqual(row["native_0_320_painted"], 2)
            self.assertEqual(row["native_0_320_interval_p50_ms"], 305)
            self.assertEqual(row["native_0_320_paint_ms_p50"], 100/MS)
            self.assertEqual(row["tap_to_swap_ms"], 10)
            self.assertEqual(row["sf_0_320_present_count"], 1)
            self.assertEqual(row["sf_0_320_first_present_ms"], 40)
            files["logcat"] = files["logcat"].replace(" painted=1", "").replace(" painted=0", "")
            old = next(perf.csv_rows(perf.analyze("run", args)))
            self.assertIsNone(old["native_0_320_painted"])
            self.assertEqual(old["native_0_320_callbacks"], 3)


if __name__ == "__main__":
    unittest.main()
