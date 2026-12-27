"""Measure LIM's fullscreen layer on an Android device without recording media."""
import argparse
from bisect import bisect_right
from collections import Counter
import json
import math
import shlex
import statistics
import subprocess
import time


SECOND = 1_000_000_000
ACTIVITY = "com.miaobili.lim/com.miaobili.lim.MainActivity"


def shell(cmd):
    return subprocess.check_output(["adb", "shell", cmd], text=True, timeout=8)


def layer():
    layers = shell("dumpsys SurfaceFlinger --list").splitlines()
    matching = [name for name in layers if name == ACTIVITY or name.startswith(ACTIVITY + "#")]
    if len(matching) != 1:
        raise RuntimeError("Expected one LIM activity layer. Open LIM in fullscreen.")
    return matching[0]


def sample(name):
    lines = shell("dumpsys SurfaceFlinger --latency " + shlex.quote(name)).splitlines()
    if not lines or not lines[0].isdigit() or not int(lines[0]):
        raise RuntimeError("No SurfaceFlinger refresh period")
    # SurfaceFlinger reports desired, actual, ready. Pending fences use INT64_MAX.
    pts = {int(row[1]) for row in map(str.split, lines[1:]) if len(row) == 3}
    return round(SECOND / int(lines[0])), sorted(p for p in pts if 0 < p < 2**63 - 1)


def measure(seconds):
    name = layer()
    hz, history = sample(name)
    if not history:
        raise RuntimeError("SurfaceFlinger returned no presentation times")
    last = history[-1]
    rates = Counter()
    times = []
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        # Leave overlap with the preceding read of the circular history.
        time.sleep(min(.55, 64 / hz))
        hz, pts = sample(name)
        if not pts or pts[0] > last or pts[-1] < last:
            raise RuntimeError("Layer changed or timing samples were lost. Repeat the run.")
        rates[hz] += 1
        times.extend(p for p in pts if p > last)
        last = pts[-1]
    if layer() != name or len(times) < 2:
        raise RuntimeError("No continuous LIM playback detected")
    return times, rates


def report(times):
    span = times[-1] - times[0]
    gaps = sorted((b - a) / 1e6 for a, b in zip(times, times[1:]))

    def windows(seconds):
        step = seconds * SECOND
        bounds = range(times[0], times[-1] - step + 1, SECOND)
        return [round((bisect_right(times, t + step) - bisect_right(times, t)) / seconds, 2)
                for t in bounds]

    ten = windows(10)
    return dict(seconds=round(span / SECOND, 3), updates=len(times),
                fps=round(len(gaps) * SECOND / span, 2),
                per_minute_fps=windows(60)[::60], worst_10s_fps=min(ten, default=None),
                median_ms=round(statistics.median(gaps), 2),
                p95_ms=round(gaps[math.ceil(.95 * len(gaps)) - 1], 2),
                max_ms=round(max(gaps), 2), over_100ms=sum(g > 100 for g in gaps))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--seconds", type=int, default=185)
    args = parser.parse_args()
    if args.seconds < 1:
        parser.error("--seconds must be positive")
    times, rates = measure(args.seconds)
    print(json.dumps(dict(report(times), refresh_samples=rates), indent=2))
