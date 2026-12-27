"""Convert filtered LIM logcat into separate gesture runs for tools/flame.py.

Use a single foreground process. Only metadata from the native frame timer is
kept, no app content, input coordinates, text, package URL, or raw log lines.
"""
import argparse
import json
from pathlib import Path
import re

SCOPE = re.compile(r"\bL=(\d+):([A-Za-z0-9_-]{1,40}):(\d+):(\d+)")
NAMES = "input_ns frameTimeNs start_ns native_ns total_ns tick_ns paint_ns bridge_ns painted lim_cut".split()
NUMBER = re.compile(r"\b(" + "|".join(NAMES) + r")=(\d+)\b")


def runs(lines):
    markers, scopes = [], None
    for line in lines:
        row = {k: int(v) for k, v in NUMBER.findall(line)}
        if "input_ns" in row:
            if markers and row["input_ns"] < markers[-1]["at"]:
                raise ValueError("Input timestamps must be monotonic")
            markers.append({"at": row["input_ns"], "callbacks": []})
            scopes = None
        elif "tick_ns" in row:
            scopes = {key: row[key] for key in ("tick_ns", "paint_ns", "bridge_ns") if key in row}
            if not row.get("lim_cut"):
                scopes["scopes"] = [(int(p), name, int(n), int(ns)) for p, name, n, ns in SCOPE.findall(line)]
        elif "frameTimeNs" in row:
            frame, scopes = scopes, None
            if not markers or frame is None or not row.get("total_ns") or "start_ns" not in row:
                continue
            start = row["start_ns"] - markers[-1]["at"]
            if start < 0:
                continue
            frame.update(done_offset_ms=(start + row["total_ns"]) / 1e6,
                         total_ns=row["total_ns"], native_ns=row.get("native_ns"),
                         painted=bool(row.get("painted", 1)))
            markers[-1]["callbacks"].append(frame)
    return [m["callbacks"] for m in markers]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("log", type=Path, help="logcat -v raw from one MiaoBiliLIM PID")
    parser.add_argument("-o", "--output", type=Path, required=True)
    parser.add_argument("--last", type=int, help="read the last N inputs")
    parser.add_argument("--labels", nargs="+", help="labels for those inputs in capture order")
    args = parser.parse_args()
    elements = runs(args.log.read_text().splitlines())
    if args.last is not None:
        if not 0 < args.last <= len(elements):
            parser.error("incomplete capture")
        elements = elements[-args.last:]
    if not elements or any(not group for group in elements):
        parser.error("capture lacks timed callbacks for one or more inputs")
    labels = args.labels or [f"touch-{i+1:02}" for i in range(len(elements))]
    if len(labels) != len(elements):
        parser.error("label count must match the number of selected inputs")
    args.output.write_text(json.dumps({"runs": [
        {"prefix": label, "callbacks": callbacks} for label, callbacks in zip(labels, elements)
    ]}) + "\n")


if __name__ == "__main__":
    main()
