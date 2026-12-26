#!/usr/bin/env python3
"""Offline tap animation timing from android_perf.py JSON (Python 3.10+).

    python3 -B apps/lim/tools/motion_report.py --duration 160 star-*.json hot-*.json
    python3 -B apps/lim/tools/motion_report.py --duration 320 p2-{enter,full}.json --json motion.json

D is the requested animation length from ACTION_UP. Its visual end can differ.
All offsets and costs are in ms. JSON includes stage costs and interval details.
"""
from __future__ import annotations

import argparse
import json
import math
from pathlib import Path
from statistics import median

MS = 1_000_000
SECOND = 1_000 * MS
QUIET = 50 * MS
POST_END = 800 * MS
NOTES = [
    "以 ACTION_UP 为 0，D 为传入时长。首帧取点击后首个 painted=1 的回调完成，尾帧取 [0,D] 内最后一次完成。",
    "中段只统计 [0,D] 内连续绘制的完成间隔。跳过未绘制、缺失回调及上次完成到下次开始超过 50 ms 的不明空档。",
    "跨 D 的回调单列。恢复取接续尾帧且在 [D,800) ms 内开始的绘制，遇中断即止。post 另存整个后段的重绘开销。",
    "SF 独立统计图层呈现，明细最多到 320 ms。早于首个绘制完成的呈现也保留，不能据此认定点击已响应。",
    "Hz 是采样刷新率，动效节奏可能不同。超过 60/120 Hz 各自 1.5 周期的次数仅作间隔对照，不能当作掉帧数。",
]


def timestamp(value):
    return type(value) is int and 0 < value < 2**63-1


def intervals(gaps):
    """Gaps in ns. Use an ordinary median and nearest-rank p95."""
    values = sorted(gaps)
    return {
        "count": len(values),
        "median_ms": median(values)/MS if values else None,
        "p95_ms": values[math.ceil(.95*len(values))-1]/MS if values else None,
        "max_ms": values[-1]/MS if values else None,
        "over_1_5_periods": {str(hz): sum(g*2*hz > 3*SECOND for g in values) for hz in (60, 120)},
        "gaps_ms": [g/MS for g in gaps],
    }


def painted_frames(callbacks, origin):
    # Keep original indices so a skipped/unpainted callback breaks the chain.
    frames = []
    for index, cb in enumerate(callbacks):
        if cb.get("painted") != 1:
            continue
        start, total = cb.get("start_ns"), cb.get("total_ns")
        if not timestamp(start) or type(total) is not int or total < 0:
            continue
        done = start + total
        if (start < origin or not timestamp(done) or cb.get("done_ns", done) != done
                or (frames and done <= frames[-1]["done_ns"])):
            continue
        frame = {"index": index, "start_ns": start, "done_ns": done,
                 "start_ms": (start-origin)/MS, "done_ms": (done-origin)/MS, "total_ms": total/MS}
        for stage in ("tick", "paint", "bridge", "native"):
            ns = cb.get(stage + "_ns")
            if type(ns) is int and ns >= 0:
                frame[stage + "_ms"] = ns / MS
        frames.append(frame)
    return frames


def interruption(prev, cur):
    if cur["index"] != prev["index"] + 1:
        return "interrupted"
    # A long *running* callback still counts. Only the wait before it can be idle.
    if cur["start_ns"] - prev["done_ns"] > QUIET:
        return "quiet"
    return None


def redraw_costs(frames):
    costs = [f["total_ms"] for f in frames]
    return {
        "painted_count": len(frames),
        "first": frames[0] if frames else None,
        "peak": max(frames, key=lambda f: f["total_ms"], default=None),
        "total_cost_ms": sum(costs),
        "cost_median_ms": median(costs) if costs else None,
        "paint_max_ms": max((f["paint_ms"] for f in frames if "paint_ms" in f), default=None),
    }


def native_report(native, origin, deadline):
    callbacks = native.get("callbacks") or []
    if not any(cb.get("painted") in (0, 1) for cb in callbacks):
        return {"status": "no_painted_tags" if callbacks else "unavailable"}
    frames = painted_frames(callbacks, origin)
    partial = (any(cb.get("painted") not in (0, 1) for cb in callbacks)
               or len(frames) != sum(cb.get("painted") == 1 for cb in callbacks))
    covered = ((native.get("completed_0_320ms") or {}).get("coverage") == "complete"
               or any(timestamp(c.get("done_ns")) and c["done_ns"] >= deadline for c in callbacks))
    active = [f for f in frames if f["done_ns"] <= deadline]
    gaps, excluded = [], []
    tail_gap = None
    for prev, cur in zip(active, active[1:]):
        gap = cur["done_ns"]-prev["done_ns"]
        if reason := interruption(prev, cur):
            excluded.append({"from_ms": prev["done_ms"], "to_ms": cur["done_ms"],
                             "reason": reason})
        else:
            gaps.append(gap)
            if cur is active[-1]:
                tail_gap = gap / MS
    # Count a callback straddling D only once, separately from paints starting
    # after the boundary. Avoid comparing arbitrary capture lengths after 800 ms.
    crossing = next((f for f in frames if f["start_ns"] < deadline < f["done_ns"]), None)
    post = [f for f in frames if deadline <= f["start_ns"] < origin + POST_END and f["done_ns"] > deadline]
    recovery = []
    if active:
        prev = active[-1]
        for cur in frames[len(active):]:
            if cur["start_ns"] >= origin + POST_END or interruption(prev, cur):
                break
            if cur["start_ns"] >= deadline:
                recovery.append(cur)
            prev = cur
    return {
        "status": "partial" if partial or not covered else "observed",
        "first": frames[0] if frames else None,
        "painted_count": len(active),
        "middle": intervals(gaps),
        "excluded_gaps": excluded,
        "tail": active[-1] if active else None,
        "tail_interval_ms": tail_gap,
        "tail_to_deadline_ms": (deadline-active[-1]["done_ns"])/MS if active else None,
        "crossing": crossing,
        "recovery": redraw_costs(recovery),
        "post": redraw_costs(post),
    }


def sf_report(sf, origin, deadline, first):
    """Measure the layer independently. Never match a present to a callback."""
    window = sf.get("presented_0_320ms")
    if not window or sf.get("status", "observed") != "observed":
        return {"status": sf.get("status", "unavailable")}
    if sf.get("input_ns", origin) != origin:
        return {"status": "input_mismatch"}
    if not isinstance(window.get("present_ns"), list):
        return {"status": "no_timestamps"}
    stamps = sorted({t for t in window["present_ns"] if timestamp(t) and origin <= t <= origin + 320*MS})
    before, after = sf.get("first_valid_ns"), sf.get("last_valid_ns")
    covered = window.get("coverage") == "bracketed"
    if timestamp(before) and timestamp(after):
        covered = before <= origin and after >= deadline
        if before > deadline or after < origin:
            return {"status": "no_overlap"}
    times = [t for t in stamps if t <= deadline]
    later = [t for t in stamps if t > deadline]
    return {
        "status": "bracketed" if covered else "partial",
        "present_count": len(times) if covered or times else None,
        "first_ms": (times[0]-origin)/MS if times else None,
        "last_ms": (times[-1]-origin)/MS if times else None,
        "before_first_painted": sum(t < first["done_ns"] for t in times) if first else None,
        "intervals": intervals([b-a for a, b in zip(times, times[1:])]),
        "first_after_duration_ms": (later[0]-origin)/MS if later else None,
        "export_limit_ms": 320,
    }


def analyze(run, duration, fixed_hz=None):
    timing = run.get("timing") or {}
    if timing.get("event") not in ("tap", None):
        raise ValueError("仅支持点击记录")
    native = run.get("native") or {}
    sf = run.get("surfaceflinger") or {}
    period = sf.get("refresh_period_ns")
    if timestamp(period) and MS <= period <= SECOND:
        hz, source = round(SECOND/period, 2), "surfaceflinger"
    elif isinstance(fixed_hz, (int, float)) and 0 < fixed_hz <= 1000:
        hz, source = fixed_hz, "fixed_hz"
    else:
        hz = source = None
    origin = native.get("action_up_ns")
    if timing.get("basis") == "input_monotonic":
        marker = timing.get("origin_ns")
        if timestamp(origin) and timestamp(marker) and marker != origin:
            raise ValueError("ACTION_UP 与输入时间不符")
        if not timestamp(origin):
            origin = marker
    if not timestamp(origin):
        origin = sf.get("input_ns")
    base = {"refresh_hz": hz, "refresh_source": source, "foreground": run.get("foreground")}
    if not timestamp(origin):
        return {**base, "input_ns": None, "native": {"status": "no_input"},
                "surfaceflinger": {"status": "no_input"}}
    deadline = origin + duration*MS
    paint = native_report(native, origin, deadline)
    return {**base, "input_ns": origin, "native": paint,
            "surfaceflinger": sf_report(sf, origin, deadline, paint.get("first"))}


def table(rows, duration):
    def num(x):
        return "—" if x is None else f"{x:.1f}"

    def frame(f):
        return f"{num(f['done_ms'])}/{num(f['total_ms'])}" if f else "—"

    def stats(obj, keys):
        return "/".join(num(obj[k]) for k in keys) if obj and obj.get("count") else "—"

    width = max(4, max(len(row["name"]) for row in rows))
    print(f'{"name":<{width}}   Hz   P    first/cost  mid med/max     tail/cost  cross  resume/peak@done'
          '   SF#  SFfirst  SFmed/max')
    for row in rows:
        n, sf = row["native"], row["surfaceflinger"]
        mid = stats(n.get("middle"), ("median_ms", "max_ms"))
        if n.get("excluded_gaps"):
            mid += "*"
        post = n.get("recovery") or {}
        recovery = "—"
        if post.get("first"):
            recovery = (f'{num(post["first"]["total_ms"])}/{num(post["peak"]["total_ms"])}'
                        f'@{num(post["peak"]["done_ms"])}')
        pcount = str(n.get("painted_count", "—")) + ("?" if n["status"] == "partial" else "")
        sfcount = str(sf["present_count"]) if sf.get("present_count") is not None else "—"
        if sf["status"] == "partial":
            sfcount += "?"
        first = num(sf.get("first_ms")) + ("^" if sf.get("before_first_painted") else "")
        gaps = stats(sf.get("intervals"), ("median_ms", "max_ms"))
        hz = f'{row["refresh_hz"]:g}' if row["refresh_hz"] else "—"
        print(f'{row["name"]:<{width}} {hz:>4} {pcount:>3} {frame(n.get("first")):>13} {mid:>12} '
              f'{frame(n.get("tail")):>13} {num((n.get("crossing") or {}).get("total_ms")):>6} '
              f'{recovery:>16} {sfcount:>5} {first:>8} {gaps:>10}')
    print(f"D={duration} ms。P 为 [0,D] 内 painted=1 次数，first/tail 为完成时刻与回调耗时。mid 为连续完成间隔。")
    print("cross 为跨 D 回调耗时。resume 为 [D,800) 内接续尾帧的首笔/峰值耗时@峰值完成时刻。单位均为 ms。")
    print("SF 为 [0,D] 图层呈现，^ 早于首绘，? 覆盖不全，* 排除未绘制或等待超过 50 ms 的间隔。采样 Hz 和间隔不能直接推算掉帧。")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--duration", type=int, choices=(160, 320), required=True, help="动画时长 (ms)")
    parser.add_argument("files", type=Path, nargs="+", metavar="FILE.json")
    parser.add_argument("--json", type=Path, metavar="OUT", help="写入 JSON，传 - 则只向标准输出写 JSON")
    args = parser.parse_args()
    rows = []
    try:
        for path in args.files:
            doc = json.loads(path.read_text(encoding="utf-8"))
            runs = doc.get("runs")
            if not isinstance(runs, list) or not runs:
                raise ValueError("缺少 runs 记录")
            for i, run in enumerate(runs, 1):
                name = path.stem if len(runs)==1 else f"{path.stem}#{i}"
                rows.append({"name": name, **analyze(run, args.duration, doc.get("fixed_hz"))})
    except (OSError, ValueError, TypeError, AttributeError) as exc:
        parser.error(f"{path} — {exc}")
    if args.json:
        content = json.dumps({"duration_ms": args.duration, "notes": NOTES, "runs": rows},
                             indent=2, ensure_ascii=False, allow_nan=False) + "\n"
        if str(args.json) == "-":
            print(content, end="")
            return
        try:
            if args.json.exists() and any(args.json.samefile(p) for p in args.files):
                parser.error("输出路径不能覆盖输入文件")
            args.json.write_text(content, encoding="utf-8")
        except OSError as exc:
            parser.error(str(exc))
    table(rows, args.duration)


if __name__ == "__main__":
    main()
