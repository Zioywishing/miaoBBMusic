#!/usr/bin/env python3
"""Make an offline LIM elapsed-time flame graph or export folded stacks.

Input is a JSON object with a callbacks array (or native.callbacks from
android_perf.py). Each callback contains total_ns and a parent-first list
of scopes [parent, static label, calls, inclusive_ns]. Index zero is the
callback, the first recorded scope is index one.
"""
import argparse
import json
from pathlib import Path
import re


def pack(frame):
    nodes = frame.get("scopes")
    if not nodes:
        return None
    total = frame["total_ns"]
    if type(total) is not int or total <= 0 or len(nodes) > 64:
        raise ValueError("Invalid callback")
    # Split Java/JNI frame time from the measured scopes without double counting.
    native = frame.get("native_ns", total)
    if native is None:
        native = total
    if type(native) is not int or native < 0 or native > total:
        raise ValueError("Invalid native time")
    tree = [[0, "Frame", 1, total], [0, "Native", 1, native]]
    for parent, name, count, ns in nodes:
        if (type(parent) is not int or not 0 <= parent < len(tree) - 1
                or type(count) is not int or count < 1 or type(ns) is not int or ns < 0
                or not re.fullmatch(r"[A-Za-z0-9_-]{1,40}", name)):
            raise ValueError("Invalid scope")
        tree.append([parent + 1, name, count, ns])
    own = [n[3] for n in tree]
    for parent, _, _, ns in tree[1:]:
        own[parent] -= ns
    if min(own) < 0:
        raise ValueError("Children exceed parent")
    return [row + [ns] for row, ns in zip(tree, own)]


def folded(frames):
    totals = {}
    for frame in frames:
        paths = []
        for index, (parent, name, _, _, own) in enumerate(frame["nodes"]):
            path = (paths[parent] + ";" if index else "") + name
            paths.append(path)
            if own:
                totals[path] = totals.get(path, 0) + own
    return "".join(f"{key} {value}\n" for key, value in sorted(totals.items()))


def load_run(data, name):
    source = data.get("native", data)
    if not source or not source.get("callbacks"):
        raise ValueError(f"{name}: no callbacks")
    frames = []
    for f in source["callbacks"]:
        nodes = pack(f)
        coarse = nodes is None
        # A bounded scope tree may truncate on the most expensive callback.
        # Keep independently recorded phase timings, never infer missing children.
        if coarse:
            phases = [f.get(k) for k in ("tick_ns", "paint_ns", "bridge_ns")]
            if all(type(n) is int and n >= 0 for n in phases):
                native = f.get("native_ns") or f.get("total_ns")
                if type(native) is int and sum(phases) <= native:
                    nodes = pack({**f, "scopes": [[0, key, 1, ns] for key, ns in
                                  zip(("Tick", "Paint", "Bridge"), phases)]})
        if nodes:
            frames.append({"end": f.get("done_offset_ms"), "paint": f.get("painted"),
                           "coarse": coarse, "nodes": nodes})
    if not frames:
        raise ValueError(f"{name}: no valid scopes. Enable profiling and capture again.")
    sf = data.get("surfaceflinger") or {}
    period = sf.get("refresh_period_ns")
    hz = round(1e9/period) if period and period > 0 else None
    return {"name": name, "frames": frames, "count": len(source["callbacks"]), "hz": hz}


def load(path):
    data = json.loads(path.read_text(encoding="utf-8"))
    return [load_run(run, Path(run.get("prefix", path.stem)).name)
            for run in data.get("runs", [data])]


def render(runs):
    payload = json.dumps(runs, ensure_ascii=True, allow_nan=False, separators=(",", ":"))
    template = Path(__file__).with_name("flame.html").read_text(encoding="utf-8")
    return template.replace("/*RUNS*/", payload.replace("<", r"\u003c"))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("input", nargs="+", type=Path)
    parser.add_argument("-o", "--output", required=True, type=Path)
    parser.add_argument("--folded", type=Path, help="Folded self time in nanoseconds")
    args = parser.parse_args()
    runs = [run for path in args.input for run in load(path)]
    args.output.write_text(render(runs), encoding="utf-8")
    if args.folded:
        args.folded.write_text(folded(f for r in runs for f in r["frames"]), encoding="utf-8")
    for run in runs:
        slowest = max(run["frames"], key=lambda f: f["nodes"][0][3])["nodes"]
        top = sorted(slowest, key=lambda n: -n[4])[:4]
        print(run["name"], f'{len(run["frames"])}/{run["count"]}',
              f'{slowest[0][3]/1e6:.2f}ms', ", ".join(f"{n[1]} {n[4]/1e6:.2f}" for n in top))


if __name__ == "__main__":
    main()
