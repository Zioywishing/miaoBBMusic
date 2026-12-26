#!/usr/bin/env python3
r"""Offline MiaoBili Android framestats analyzer. Requires Python 3.10+.

    python3 apps/lim/tools/android_perf.py --emit-capture > capture.sh
    python3 apps/lim/tools/android_perf.py --package com.miaobili.lim run1 run2 --json result.json
    python3 apps/lim/tools/android_perf.py --package com.miaobili.lim --event tap \
        --confirmed-foreground com.miaobili.lim --command-uptime 52444.09 \
        --return-uptime 52444.19 artifacts/lim-migration/device/real-open-1

Read PREFIX-frames.txt, optional PREFIX-cpu.txt (or -stat.txt), PREFIX-mem.txt,
PREFIX-meta.txt, PID-filtered PREFIX-logcat.txt and optional SurfaceFlinger
PREFIX-display.txt. A path ending in -frames.txt is also accepted. Metadata
is one key=value per line. Use foreground_before, foreground_after, event=tap
or swipe, command_uptime and return_uptime in device /proc/uptime seconds.
For precise event timing add input_ns in device CLOCK_MONOTONIC nanoseconds.
Optional first_swap_ns and first_video_ns must be separately observed, on that
same clock. Never use epoch time, InputEventId or the first row as tap time.
The analyzer only reads local files. --emit-capture prints a standalone
one-shot collector and never executes it.
"""
from __future__ import annotations

import argparse
import csv
import json
import math
import re
import sys
from collections import Counter
from dataclasses import dataclass
from decimal import Decimal
from pathlib import Path
from statistics import median

MS = 1_000_000
SECOND = 1_000_000_000
PKG = re.compile(r"[A-Za-z_]\w*(?:\.[A-Za-z_]\w*)+")
LIMIT = ("gfxinfo 只描述所选窗口的 HWUI 帧。TextureView / 原生 eglSwapBuffers 可独立提交，"
         "HWUI 帧不能证明视频首帧、实际显示时刻或解码器掉帧。需要另采应用单调时钟标记或 SurfaceFlinger / FrameTimeline。")
NOTES = [
    LIMIT,
    "原生回调按 start_ns + total_ns 的完成时间统计 ACTION_UP 后 [0,320] ms，GPU 路径含 present。"
    "有 painted 时只统计 painted=1 的相邻完成间隔，旧版只统计回调。两者都不是屏幕刷新间隔。",
    "SurfaceFlinger 仅统计目标 Activity 图层在输入后 [0,320] ms 内观测到的实际呈现时间。"
    "环形历史可能不完整，首个呈现未必由该次输入触发。",
    "按 IntendedVsync 分配左闭右开窗口。耗时为 FrameCompleted - IntendedVsync。间隔只使用同窗口连续有效行。",
    "超过 FrameDeadline 是 HWUI 超期。间隔超过 25 或 50 ms 可能包括空闲、低帧率内容和可变刷新率。",
    "首个合格 HWUI 帧按 IntendedVsync ≥ 标记选取，不保证因果关系。Present 仅引用该行有效的 DisplayPresentTime。",
    "只有明确提供固定刷新率才按相邻起帧间隔估算空缺刷新槽。它不等于实际丢帧数。",
    "CPU 是整个 stat 区间的进程时间，一核满载为 100%。PSS 是单次快照。两者不分摊到转场子窗口。",
    "百分位使用最近秩。缺失或未覆盖为 null。系统累计统计与保留的逐帧环形缓冲区分别列出。",
]


def check(condition, message):
    if not condition:
        raise ValueError(message)


def number(text, pattern):
    match = re.search(pattern, text, re.M)
    return int(match[1]) if match else None


def seconds_ns(value):
    check(re.fullmatch(r"\d+(?:\.\d{1,9})?", str(value)), f"非法设备 uptime 秒数 {value!r}")
    return int(Decimal(value) * SECOND)


def read(path, required=False):
    if not required and not path.exists():
        return ""
    return path.read_text(encoding="utf-8", errors="replace").strip()


def metadata(text):
    result = {}
    for line in text.splitlines():
        if not line.strip() or line.lstrip().startswith("#"):
            continue
        key, equals, value = line.partition("=")
        key = key.strip()
        check(equals and key and value.strip() and key not in result, f"元数据重复或格式错误 {key!r}")
        result[key] = value.strip()
    return result


def foreground(args, meta):
    expected = args.package
    check(PKG.fullmatch(expected), "请指定完整 Android 包名")
    if "package" in meta:
        check(meta["package"] == expected, "元数据中的包名与目标不符")
    names = [meta.get(k) for k in ("foreground_before", "foreground_after")]
    for name in names + [args.confirmed_foreground]:
        if name is not None:
            check(name == expected, f"前台包名 {name!r} 与目标 {expected!r} 不符")
    if all(names):
        return "before_and_after"
    if args.confirmed_foreground:
        return "operator_confirmed"
    check(args.legacy, "缺少前后台焦点校验。已人工核验用 --confirmed-foreground 包名，旧记录可用 --legacy 仅诊断")
    return "unverified_legacy"


def cpu_stats(text, pid):
    if not text:
        return None
    lines = [s.strip() for s in text.splitlines() if s.strip()]
    check(lines and lines[0] == f"pid={pid}", "stat PID 与 gfxinfo 不符")
    check(len(lines)>=6, "CPU 采集文件不完整")
    hz = int(lines[1])
    check(hz > 0, "非法 CLK_TCK")
    ticks, uptimes = [], []
    for line in lines[2:]:
        # comm is parenthesized and may contain spaces or parentheses. Field 3 starts after the last ')'.
        m = re.fullmatch(r"(\d+) \(.*\) (.+)", line)
        if m:
            fields = m[2].split()
            check(int(m[1]) == pid and len(fields) >= 20, "非法 /proc/<pid>/stat 或 PID 改变")
            ticks.append(tuple(int(fields[i-3]) for i in (14, 15, 22)))
        else:
            uptimes.append(seconds_ns(line.split()[0]))
    check(len(ticks) == 2 and len(uptimes) >= 2 and uptimes == sorted(uptimes), "需要首尾 stat 与 uptime")
    first, last = ticks
    check(first[2] == last[2], "采集期间进程重启")
    user, system = last[0]-first[0], last[1]-first[1]
    span = (uptimes[-1]-uptimes[0]) / SECOND
    check(span > 0 and min(user, system) >= 0, "stat 计数或时钟倒退")
    return {"pid": pid, "clk_tck": hz, "uptime_samples_ns": uptimes, "wall_s": span,
            "user_ms": 1000*user/hz, "system_ms": 1000*system/hz,
            "cpu_one_core_pct": 100*(user+system)/hz/span}


def memory_stats(text, package, pid):
    if not text:
        return None
    check(re.findall(r"MEMINFO in pid (\d+) \[([^\]]+)\]", text) == [(str(pid), package)],
          "meminfo 包名或 PID 与 gfxinfo 不符")
    pss = number(text, r"TOTAL PSS:\s*(\d+)")
    if pss is None:
        pss = number(text, r"^\s*TOTAL\s+(\d+)")
    check(pss is not None, "meminfo 缺少 TOTAL PSS")
    return {"pss_kib": pss, "pss_mib": pss/1024, "rss_kib": number(text, r"TOTAL RSS:\s*(\d+)"),
            "graphics_kib": number(text, r"^\s*Graphics:\s*(\d+)"),
            "native_heap_kib": number(text, r"^\s*Native Heap:\s*(\d+)"),
            "uptime_ms": number(text, r"^Uptime:\s*(\d+)")}


@dataclass
class Frame:
    index: int
    start: int
    completed: int
    deadline: int | None
    present: int | None
    phases_ms: dict


def parse_frames(text, package, window):
    processes = re.findall(r"Graphics info for pid (\d+) \[([^\]]+)\]", text)
    check(len(processes) == 1 and processes[0][1] == package, f"gfxinfo 进程不唯一或包名不符 {processes}")
    pid = int(processes[0][0])
    uptime = number(text, r"^Uptime:\s*(\d+)")
    realtime = number(text, r"\bRealtime:\s*(\d+)")
    parts = re.split(r"(?m)^Window:\s*(.+?)\s*$", text)
    windows = list(zip(parts[1::2], parts[2::2]))
    if windows:
        selected = [(n, t) for n, t in windows if (n == window if window else n.startswith(package+"/"))]
        check(len(selected) == 1, "请用 --window 精确指定一个目标窗口，当前窗口 " + str([n for n,_ in windows]))
        name, content = selected[0]
        check(name.startswith(package+"/"), "窗口所属包名错误")
    else:
        check(not window, "找不到指定窗口")
        name, content = None, text
    fields = {"total": "Total frames rendered", "janky": "Janky frames",
              "missed_vsync": "Number Missed Vsync", "missed_deadline": "Number Frame deadline missed",
              "stats_since_ns": "Stats since"}
    header = {key:number(content, "^"+label+r":\s*(\d+)") for key,label in fields.items()}
    header.update(window=name, pid=pid, uptime_ms=uptime, realtime_ms=realtime)
    chunks = content.split("---PROFILEDATA---")
    check(len(chunks) == 3 or (len(chunks) == 1 and header["total"] == 0),
          "需要唯一且完整的 ---PROFILEDATA---，请采集 gfxinfo 包名 framestats")
    if len(chunks) == 1 or not chunks[1].strip():
        check(header["total"] == 0, "逐帧数据为空")
        return header, [], Counter(), 0
    reader = csv.DictReader(chunks[1].strip().splitlines(), skipinitialspace=True)
    check({"Flags","IntendedVsync","FrameCompleted"}.issubset(reader.fieldnames or []), "缺少逐帧必要列")
    rows = list(reader)
    frames, issues = [], Counter()
    for i, row in enumerate(rows):
        try:
            flags = int(row["Flags"])
            start, done = int(row["IntendedVsync"]), int(row["FrameCompleted"])
        except (TypeError, ValueError):
            issues["malformed"] += 1
            continue
        if flags:
            issues["flagged"] += 1
            continue
        if not (0 < start < done < 2**63-1) or (uptime and done >= (uptime+1)*MS):
            issues["invalid_completion"] += 1
            continue
        if frames and start <= frames[-1].start:
            issues["nonincreasing_start"] += 1
            continue
        def optional(key):
            try:
                return int(row[key])
            except (KeyError, TypeError, ValueError):
                return 0
        deadline, present = optional("FrameDeadline"), optional("DisplayPresentTime")
        if not (start < deadline < 2**63-1):
            deadline = None
        if not (done <= present < 2**63-1) or (uptime and present >= (uptime+1)*MS):
            present = None
            issues["no_valid_present"] += 1
        phases = {}
        for a,b in (("IntendedVsync","AnimationStart"), ("AnimationStart","PerformTraversalsStart"),
                    ("PerformTraversalsStart","DrawStart"), ("DrawStart","SyncQueued"),
                    ("SyncQueued","FrameCompleted")):
            lo, hi = optional(a), optional(b)
            if start <= lo <= hi <= done:
                phases[a+"_"+b] = (hi-lo)/MS
        frames.append(Frame(i,start,done,deadline,present,phases))
    return header, frames, issues, len(rows)


def dist(values):
    data = sorted(values)
    if not data:
        return None
    return {"n": len(data), "mean": sum(data)/len(data), "max": data[-1],
            **{f"p{q}": data[math.ceil(q*len(data)/100)-1] for q in (50,90,95,99)}}


def frame_stats(frames, hz):
    # Do not count an invalid record between two frames as a slow interval.
    pairs = [(a,b) for a,b in zip(frames,frames[1:]) if a.index+1 == b.index]
    gaps = [(b.start-a.start)/MS for a,b in pairs]
    cost = [(f.completed-f.start)/MS for f in frames]
    late = [(f.completed-f.deadline)/MS for f in frames if f.deadline is not None]
    missed = sum(v>0 for v in late)
    return {
        "frames_started": len(frames), "duration_ms": dist(cost),
        "completed_to_completed_ms": dist((b.completed-a.completed)/MS for a,b in pairs
                                          if b.completed>a.completed),
        "start_interval_ms": dist(gaps), "intervals_gt25ms": sum(v>25 for v in gaps),
        "intervals_gt50ms": sum(v>50 for v in gaps), "durations_gt50ms": sum(v>50 for v in cost),
        "frames_with_deadline": len(late), "missed_deadlines": missed if late else None,
        "missed_deadlines_pct": 100*missed/len(late) if late else None,
        "deadline_overrun_ms": dist(v for v in late if v>0),
        "empty_refresh_slots_estimate": (sum(max(0,math.floor(v*hz/1000+0.5)-1) for v in gaps)
                                         if hz and gaps else None),
        "phases_ms": {key: dist(f.phases_ms[key] for f in frames if key in f.phases_ms)
                      for key in sorted({k for f in frames for k in f.phases_ms})},
    }


def command_clock(meta, header):
    uptime, realtime = header["uptime_ms"], header["realtime_ms"]
    if (meta.get("command_uptime") is not None and uptime is not None
            and realtime is not None and realtime >= uptime):
        return seconds_ns(meta["command_uptime"])-(realtime-uptime)*MS
    return None


# Android logcat -v threadtime, without relying on the calendar clock.
LOG_ROW = re.compile(r"^\s*(?:\d{4}-)?\d\d-\d\d\s+\d\d:\d\d:\d\d(?:\.\d+)?\s+"
                     r"(\d+)\s+(\d+)\s+I\s+MiaoBiliLIM\s*:\s*(.*)$")
STAGES = ("tick_ns", "paint_ns", "bridge_ns")
MARKERS = ("first_swap_ns", "first_video_ns")


def scope_tree(line):
    """Bounded parent-first records, with times inclusive of nested calls."""
    if "lim_cut=" not in line:
        return None
    rows = [word[2:] for word in line.split() if word.startswith("L=")]
    if "lim_cut=0" not in line.split() or not 1 <= len(rows) <= 64:
        return []
    nodes = []
    for row in rows:
        m = re.fullmatch(r"(\d{1,2}):([A-Za-z0-9]{1,20}):(\d{1,10}):(\d{1,20})", row)
        if not m or int(m[1]) > len(nodes) or not int(m[3]):
            return []
        nodes.append([int(m[1]), m[2], int(m[3]), int(m[4])])
    child_ns = [0] * (len(nodes)+1)
    for parent, _, _, elapsed in nodes:
        child_ns[parent] += elapsed
    if any(child_ns[i] > row[3] for i, row in enumerate(nodes, 1)):
        return []
    return nodes


def native_log(text, meta, header, warnings):
    """Select a single ACTION_UP from this PID. An earlier launch can still be in logcat."""
    if not text:
        return None
    entries = []
    for line in text.splitlines():
        match = LOG_ROW.fullmatch(line)
        if not match or int(match[1]) != header["pid"]:
            continue
        values = {k:int(v) for k,v in re.findall(r"(?:^|\s)(\w+)=(\d+)(?=\s|$)", match[3])}
        if values:
            nodes = scope_tree(match[3])
            if nodes is not None:
                values["scopes"] = nodes
            entries.append((int(match[2]), values))

    # /proc/uptime is quantized to 10 ms. Allow up to 2 ms extra for the
    # integer uptime/realtime pair and the millisecond MotionEvent timestamp.
    command = command_clock(meta, header)
    lower = header["stats_since_ns"] or 0
    end = (header["uptime_ms"]+1)*MS if header["uptime_ms"] is not None else 2**63-1
    upper = end
    if command is not None:
        lower = max(lower, command-2*MS)
        if "return_uptime" in meta:
            span = seconds_ns(meta["return_uptime"])-seconds_ns(meta["command_uptime"])
            upper = min(end, command+span+12*MS)
    explicit = int(meta["input_ns"]) if "input_ns" in meta else None
    starts = [(i,e["input_ns"]) for i,(_,e) in enumerate(entries) if "input_ns" in e]
    choices = [(i,t) for i,t in starts if (t==explicit if explicit is not None else lower<=t<upper)]
    if len(choices)!=1:
        warnings.append("当前 PID 与采集时间内没有唯一 ACTION_UP，未使用 logcat 回调或延迟")
        return None
    index, origin = choices[0]
    stop = next((i for i,_ in starts if i>index),len(entries))
    release = entries[index][0]
    callbacks, markers, pending = [], {}, {}
    invalid = 0
    for tid, fields in entries[index+1:stop]:
        for key in MARKERS:
            if key in fields and origin <= fields[key] < end:
                markers.setdefault(key, fields[key])
        if tid != release:
            continue
        detail = {k:fields[k] for k in (*STAGES, "scopes") if k in fields}
        if "start_ns" not in fields:
            # Rust logs the optional stage breakdown before the Java callback
            # line. An intervening first_swap_ns line belongs to that callback.
            if detail:
                pending = detail
            continue
        detail, pending = {**pending, **detail}, {}
        start, total = fields["start_ns"], fields.get("total_ns")
        painted = fields.get("painted")
        if total is None or painted not in (0,1,None) or start<=0:
            invalid += 1
            continue
        done = start+total  # LimView measures this after gpu.present(), not at JNI return.
        if not (origin<=done<end) or (callbacks and done<=callbacks[-1]["done_ns"]):
            invalid += 1
            continue
        if "scopes" in detail:
            roots = sum(ns for parent, _, _, ns in detail["scopes"] if parent == 0)
            if not detail["scopes"] or roots > total:
                detail.pop("scopes")
                warnings.append("丢弃一份截断或层级异常的 LIM 帧剖析")
        callbacks.append({"start_ns":start, "total_ns":total, "done_ns":done,
                          "done_offset_ms":(done-origin)/MS, "painted":painted,
                          "native_ns":fields.get("native_ns"), "frameTimeNs":fields.get("frameTimeNs"),
                          **detail})
    if invalid:
        warnings.append(f"忽略 {invalid} 条异常或采集区间外的回调")
    if meta.get("event") == "tap":
        # Do not turn the end of a swipe into the beginning of a scroll.
        for key, stamp in {"input_ns":origin, **markers}.items():
            check(key not in meta or int(meta[key])==stamp, f"{key} 与本次 logcat 标记冲突")
            meta[key] = str(stamp)
    deadline = origin+320*MS
    coverage = min(end, min((t for i,t in starts if i>index),default=end))
    if coverage<=deadline:
        warnings.append("采集未覆盖 ACTION_UP 后完整 320 ms，仅列观测到的回调")
    early = [f for f in callbacks if f["done_ns"]<=deadline]
    tagged = any(f["painted"] is not None for f in callbacks)
    mode = "painted" if tagged else "callbacks"
    if tagged and any(f["painted"] is None for f in callbacks):
        warnings.append("部分回调缺少 painted，仅计明确 painted=1 的绘制")
        mode = "partial_painted"
    selected = [f for f in early if f["painted"]==1] if tagged else early
    if not callbacks:
        warnings.append("有 ACTION_UP，但未找到有效原生回调")
        mode = "unavailable"
    intervals = [(b["done_ns"]-a["done_ns"])/MS for a,b in zip(selected,selected[1:])]
    stages = {key.removesuffix("_ns")+"_ms":dist(f[key]/MS for f in selected if f.get(key) is not None)
              for key in ("total_ns","native_ns",*STAGES)}
    return {"action_up_ns":origin, **markers, "mode":mode, "callbacks":callbacks,
            "completed_0_320ms":{
                "coverage":"complete" if coverage>deadline else "partial",
                "callback_count":len(early) if callbacks else None,
                "painted_count":len(selected) if tagged else None,
                "first_done_ms":selected[0]["done_offset_ms"] if selected else None,
                "interval_ms":dist(intervals), "intervals_ms":intervals, "stages":stages,
            }}


def native_columns(native):
    data = native["completed_0_320ms"] if native else {}
    values = data.get("interval_ms") or {}
    return {
        "native_action_up_ns": native["action_up_ns"] if native else None,
        "native_0_320_mode": native["mode"] if native else None,
        "native_0_320_coverage":data.get("coverage"),
        "native_0_320_callbacks":data.get("callback_count"),
        "native_0_320_painted":data.get("painted_count"),
        "native_0_320_first_done_ms":data.get("first_done_ms"),
        **{f"native_0_320_interval_{p}_ms":values.get(p) for p in ("p50","p95","max")},
        **{f"native_0_320_{name}_p50":(data.get("stages",{}).get(name) or {}).get("p50")
           for name in ("tick_ms","paint_ms","bridge_ms")},
    }


def display_native(native):
    if not native or native["mode"]=="unavailable":
        print("  原生 ACTION_UP 后 [0,320] ms  无可用回调记录")
        return
    data = native["completed_0_320ms"]
    def percentiles(stats):
        return "/".join(f"{stats[k]:.2f}" for k in ("p50","p95","max")) if stats else "—"
    paint = data["painted_count"]
    label = f"painted=1 完成 {paint}" if paint is not None else "旧版仅回调计数，绘制次数未知"
    print(f'  原生 ACTION_UP 后 [0,320] ms  {label}   回调完成 {data["callback_count"]}   '
          f'完成间隔 p50/p95/max ms {percentiles(data["interval_ms"])}   {data["coverage"]}')
    spans = [f"{k} {percentiles(v)}" for k,v in data["stages"].items() if v]
    if spans:
        print("  原生耗时 p50/p95/max  "+"   ".join(spans))


def surfaceflinger(text, package, input_ns, uptime_ms, status=None):
    """Read one app layer's --latency ring. Only the middle column is actual present."""
    if not text and status is None:
        return None
    if status not in (None, "recorded"):
        return {"status":status}
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    if len(lines)<2:
        return {"status":"unavailable"}
    layer, period = lines[:2]
    if not re.fullmatch(re.escape(package)+r"/com\.miaobili\.lim\.MainActivity#[0-9]+", layer):
        return {"status":"layer_mismatch"}
    if not re.fullmatch(r"[0-9]{1,19}", period) or not 0<int(period)<2**63-1:
        return {"status":"unsupported"}

    # The collector samples SF before gfxinfo. Uptime is truncated to milliseconds.
    end = (uptime_ms+1)*MS if uptime_ms is not None else 2**63-1
    stamps = set()
    for line in lines[2:]:
        fields = line.split()
        if len(fields)!=3 or not all(re.fullmatch(r"-?[0-9]{1,20}", f) for f in fields):
            continue
        present = int(fields[1])
        if 0<present<min(end, 2**63-1):
            stamps.add(present)

    result = {"layer":layer, "refresh_period_ns":int(period), "input_ns":input_ns,
              "valid_count":len(stamps)}
    if not stamps:
        return {**result, "status":"no_valid_present"}
    first, last = min(stamps), max(stamps)
    result.update(first_valid_ns=first, last_valid_ns=last)
    if input_ns is None:
        return {**result, "status":"no_input"}
    stop = input_ns+320*MS
    if last<input_ns or first>stop:
        return {**result, "status":"no_overlap"}

    ordered = sorted(t for t in stamps if input_ns<=t<=stop)
    gaps = [(b-a)/MS for a,b in zip(ordered,ordered[1:])]
    window = {
        "coverage":"bracketed" if first<=input_ns and last>=stop else "partial",
        "present_count":len(ordered), "present_ns":ordered,
        "first_present_ms":(ordered[0]-input_ns)/MS if ordered else None,
        "interval_median_ms":median(gaps) if gaps else None,
        "interval_p95_ms":dist(gaps)["p95"] if gaps else None,
    }
    return {**result, "status":"observed", "presented_0_320ms":window}


def sf_columns(sf):
    sf = sf or {}
    data = sf.get("presented_0_320ms", {})
    return {
        "sf_status":sf.get("status"), "sf_layer":sf.get("layer"),
        "sf_input_ns":sf.get("input_ns"), "sf_refresh_period_ns":sf.get("refresh_period_ns"),
        **{"sf_0_320_"+k:data.get(k) for k in ("coverage", "present_count", "first_present_ms",
                                               "interval_median_ms", "interval_p95_ms")},
    }


def timing(meta, header, warnings):
    event = meta.get("event")
    check(event in (None,"tap","swipe"), "event 仅支持 tap 或 swipe")
    uptime, realtime = header["uptime_ms"], header["realtime_ms"]
    t = {"event": event, "basis": "unmarked", "origin_ns": None, "command_ns": None,
         "command_span_ms": None, "tap_to_hwui_completed_ms": None, "tap_to_hwui_present_ms": None,
         "tap_to_first_swap_ms": None, "tap_to_first_video_ms": None}
    check("return_uptime" not in meta or "command_uptime" in meta, "return_uptime 需要 command_uptime")
    if "command_uptime" in meta:
        issue = seconds_ns(meta["command_uptime"])
        if "return_uptime" in meta:
            returned = seconds_ns(meta["return_uptime"])
            check(returned >= issue, "命令返回时间早于发送时间")
            t["command_span_ms"] = (returned-issue)/MS
        if uptime is not None and realtime is not None and realtime>=uptime:
            # /proc/uptime includes suspend. gfxinfo timestamps use monotonic uptime.
            t["command_ns"] = command_clock(meta,header)
            t.update(origin_ns=t["command_ns"], basis="command_proxy")
        else:
            warnings.append("缺少可用 Uptime/Realtime 时钟对，不能换算命令时间")
    if "input_ns" in meta:
        t.update(origin_ns=int(meta["input_ns"]), basis="input_monotonic")
    elif t["command_ns"] is not None:
        warnings.append("命令时间仅为代理，含启动和注入开销。/proc/uptime 通常精度约 10ms，假设采集期间未休眠")
    origin = t["origin_ns"]
    if ("first_swap_ns" in meta or "first_video_ns" in meta) and (t["basis"]!="input_monotonic" or event!="tap"):
        warnings.append("swap 或视频首帧标记需要同一时钟的 tap input_ns，不用命令时间替代")
    if origin is None:
        warnings.append("没有有效输入标记，不推断 tap 延迟或相对时间窗口")
        return t
    check(event, "提供时间标记时须有 --event tap|swipe 或元数据 event")
    check(0 < origin < 2**63-1 and (uptime is None or origin<(uptime+1)*MS),
          "输入标记必须是本次记录内的设备 CLOCK_MONOTONIC 时间")
    for name in ("first_swap","first_video"):
        key = name+"_ns"
        if key in meta and t["basis"]=="input_monotonic" and event=="tap":
            value = int(meta[key])
            check(value>=origin and (uptime is None or value<(uptime+1)*MS), f"{key} 不在采集时段内")
            t["tap_to_"+name+"_ms"] = (value-origin)/MS
    return t


def windows(header, frames, raw_count, t, hz, warnings):
    start = header["stats_since_ns"]
    end = header["uptime_ms"]*MS if header["uptime_ms"] is not None else None
    first = frames[0].start if frames else None
    truncated = header["total"] is not None and header["total"]>raw_count
    if truncated:
        warnings.append(f'逐帧仅保留 {raw_count}/{header["total"]} 行，较早的记录缺失')
    # Missing early rows invalidate first-frame attribution even if there are later frames.
    if truncated or header["total"] is None or (frames and frames[0].index>0):
        start = first
    elif start is None:
        start = first
    header.update(raw_rows=raw_count, valid_rows=len(frames), truncated=truncated,
                  earliest_retained_ns=first, coverage_start_ns=start)
    t["first_eligible_hwui"] = None
    result = {"retained": {"coverage":"tail" if truncated else "retained", **frame_stats(frames,hz)}}
    origin = t["origin_ns"]
    if origin is None:
        return result
    if frames:
        # The longest pause can cross a 320/800 ms boundary and disappear from both subsets.
        pairs = [(a,b) for a,b in zip(frames,frames[1:]) if a.index+1==b.index and a.start>=origin]
        if pairs:
            a,b = max(pairs,key=lambda pair: pair[1].start-pair[0].start)
            t["longest_start_gap_ms"] = {"from":(a.start-origin)/MS,"to":(b.start-origin)/MS,
                                         "duration":(b.start-a.start)/MS}
    if start is None or end is None:
        warnings.append("无法确定采集覆盖范围，未给出相对窗口")
        return result
    check(origin<=end+MS, "起点超出采集区间")
    eligible = [f for f in frames if f.start>=origin]
    if origin<start:
        warnings.append("标记早于逐帧覆盖范围，首帧与缺失区间不可恢复")
    elif eligible:
        f = eligible[0]
        preceding = [r for r in frames if r.start<origin]
        if f.index != (preceding[-1].index+1 if preceding else 0):
            warnings.append("输入附近有无效帧，无法判断首帧")
        else:
            def delta(ns):
                return (ns-origin)/MS if ns is not None else None
            t["first_eligible_hwui"] = {
                "row":f.index, "start_ms":delta(f.start), "completed_ms":delta(f.completed),
                "present_ms":delta(f.present), "phases_ms":f.phases_ms,
            }
            if t["event"]=="tap" and t["basis"]=="input_monotonic":
                t.update(tap_to_hwui_completed_ms=delta(f.completed), tap_to_hwui_present_ms=delta(f.present))
    for label, lo, hi in (("action",0,None), ("0-320ms",0,320), ("320-800ms",320,800), ("800ms+",800,None)):
        begin, stop = origin+lo*MS, end if hi is None else origin+hi*MS
        left, right = max(begin,start), min(stop,end)
        if right<=left:
            result[label] = {"coverage":"unavailable", "frames_started":None}
            continue
        available = [f for f in frames if left<=f.start<right]
        result[label] = {
            "coverage":"complete" if (left,right)==(begin,stop) else "partial",
            "from_ms":(left-origin)/MS, "to_ms":(right-origin)/MS,
            "frames_completed":sum(left<=f.completed<right for f in frames if f.start>=origin),
            **frame_stats(available,hz)
        }
    return result


def analyze(path, args):
    prefix = str(path).removesuffix("-frames.txt")
    def file(kind, required=False):
        return read(Path(prefix+"-"+kind+".txt"),required)
    meta = metadata(file("meta"))
    for key in ("event","input_ns","command_uptime","return_uptime","first_swap_ns","first_video_ns"):
        value = getattr(args,key)
        if value is not None:
            check(key not in meta or str(value)==meta[key], f"{key} 与采集元数据冲突")
            meta[key] = str(value)
    verified = foreground(args,meta)
    header, frames, issues, raw_count = parse_frames(file("frames",True),args.package,args.window)
    pid = header["pid"]
    if "pid" in meta:
        check(str(pid)==meta["pid"], "元数据 PID 与 gfxinfo 不符")
    cpu = cpu_stats(file("cpu") or file("stat"),pid)
    memory = memory_stats(file("mem"),args.package,pid)
    warnings = []
    if verified=="unverified_legacy":
        warnings.append("旧采集缺少前台包名证明，仅供诊断，不能作为已验证对照")
    if not cpu or not memory:
        warnings.append("缺少 CPU 或内存文件，相应指标不可用")
    if issues:
        warnings.append("逐帧异常计数 "+str(dict(issues)))
    if not frames:
        warnings.append("无有效 HWUI 帧。请核对渲染路径，不能据此认定未提交 GPU 帧")
    native = native_log(file("logcat"),meta,header,warnings)
    t = timing(meta,header,warnings)
    # Command uptime can bound log selection but cannot anchor SF presentation.
    input_ns = native["action_up_ns"] if native else None
    if t["basis"]=="input_monotonic":
        input_ns = t["origin_ns"]
    sf = surfaceflinger(file("display"), args.package, input_ns, header["uptime_ms"], meta.get("sf_status"))
    if sf and sf.get("presented_0_320ms",{}).get("coverage")=="partial":
        warnings.append("SurfaceFlinger 历史未覆盖输入后完整 320 ms，呈现次数和首个呈现仅为部分观测")
    if cpu and t["command_ns"] is not None:
        samples = cpu["uptime_samples_ns"]
        check(samples[0] <= seconds_ns(meta["command_uptime"]) <= samples[-1],
              "命令时间不在 stat 采集区间内，请检查单位和样本")
        if "return_uptime" in meta:
            check(seconds_ns(meta["return_uptime"]) <= samples[-1], "命令返回时间晚于 stat 结束")
    groups = windows(header,frames,raw_count,t,args.hz,warnings)
    trace = [{"index":f.index, "intended_ns":f.start, "completed_ns":f.completed,
              "present_ns":f.present, "deadline_ns":f.deadline, "phases_ms":f.phases_ms,
              "duration_ms":(f.completed-f.start)/MS,
              "start_offset_ms":(f.start-t["origin_ns"])/MS if t["origin_ns"] else None} for f in frames]
    return {"prefix":prefix, "package":args.package, "foreground":verified, "warnings":warnings,
            "system":header, "row_issues":dict(issues), "cpu":cpu, "memory":memory,
            "timing":t, "native":native, "surfaceflinger":sf, "windows":groups, "trace":trace}


def csv_rows(run):
    t = run["timing"]
    first = t["first_eligible_hwui"] or {}
    for key, w in run["windows"].items():
        cost = w.get("duration_ms") or {}
        gap = w.get("start_interval_ms") or {}
        phase = w.get("phases_ms",{}).get("AnimationStart_PerformTraversalsStart",{})
        yield dict(prefix=run["prefix"], package=run["package"], foreground=run["foreground"],
                   event=t["event"], basis=t["basis"], window=key, coverage=w["coverage"],
                   from_ms=w.get("from_ms"), to_ms=w.get("to_ms"), frames=w["frames_started"],
                   completed=w.get("frames_completed"), duration_p50_ms=cost.get("p50"),
                   duration_p95_ms=cost.get("p95"), duration_max_ms=cost.get("max"),
                   interval_p50_ms=gap.get("p50"), interval_p95_ms=gap.get("p95"), interval_max_ms=gap.get("max"),
                   gaps_gt25ms=w.get("intervals_gt25ms"), gaps_gt50ms=w.get("intervals_gt50ms"),
                   deadlines=w.get("frames_with_deadline"), missed=w.get("missed_deadlines"),
                   missed_pct=w.get("missed_deadlines_pct"), empty_slots_est=w.get("empty_refresh_slots_estimate"),
                   anim_to_traversals_p95_ms=phase.get("p95"), origin_to_hwui_ms=first.get("completed_ms"),
                   tap_to_hwui_ms=t["tap_to_hwui_completed_ms"], tap_to_video_ms=t["tap_to_first_video_ms"],
                   tap_to_swap_ms=t["tap_to_first_swap_ms"], capture_wall_s=(run["cpu"] or {}).get("wall_s"),
                   system_total=run["system"]["total"], system_janky=run["system"]["janky"],
                   system_missed_vsync=run["system"]["missed_vsync"],
                   capture_pss_mib=(run["memory"] or {}).get("pss_mib"),
                   capture_cpu_pct=(run["cpu"] or {}).get("cpu_one_core_pct"),
                   **native_columns(run["native"]), **sf_columns(run["surfaceflinger"]))


def display(run):
    def fmt(value):
        return "—" if value is None else (f"{value:.2f}" if isinstance(value,float) else str(value))
    h, t = run["system"],run["timing"]
    print(f'\n{run["prefix"]}   {run["package"]}   PID {h["pid"]}   前台 {run["foreground"]}')
    print(f'  系统帧 {fmt(h["total"])}   janky {fmt(h["janky"])}   Missed Vsync {fmt(h["missed_vsync"])}'
          f'   有效逐帧 {h["valid_rows"]}/{h["raw_rows"]}   '
          f'PSS {fmt((run["memory"] or {}).get("pss_mib"))} MiB   '
          f'整段 CPU {fmt((run["cpu"] or {}).get("cpu_one_core_pct"))}% (一核=100%)')
    first = t["first_eligible_hwui"] or {}
    print(f'  {t["event"] or "unknown"}   起点 {t["basis"]}   命令跨度 {fmt(t["command_span_ms"])} ms'
          f'   起点→首个合格 HWUI 完成 {fmt(first.get("completed_ms"))} ms'
          f'   Present {fmt(first.get("present_ms"))} ms')
    print(f'  tap→HWUI 完成 {fmt(t["tap_to_hwui_completed_ms"])} ms'
          f'   tap→原生 swap {fmt(t["tap_to_first_swap_ms"])} ms'
          f'   tap→视频首帧 {fmt(t["tap_to_first_video_ms"])} ms')
    display_native(run["native"])
    if sf := run["surfaceflinger"]:
        if data := sf.get("presented_0_320ms"):
            print(f'  SurfaceFlinger 输入后 [0,320] ms  呈现 {data["present_count"]}   '
                  f'首个呈现 {fmt(data["first_present_ms"])} ms   '
                  f'间隔 median/p95 ms {fmt(data["interval_median_ms"])}/{fmt(data["interval_p95_ms"])}'
                  f'   {data["coverage"]}   {sf["layer"]}')
        else:
            print(f'  SurfaceFlinger 无可用呈现统计 ({sf["status"]})')
    if gap := t.get("longest_start_gap_ms"):
        print(f'  最长起帧间隔 {gap["duration"]:.2f} ms（起点后 {gap["from"]:.2f} → {gap["to"]:.2f} ms）')
    print("  HWUI 窗口  覆盖状态      起帧/完成     耗时 p50/p95/max ms     起帧间隔 p50/p95/max ms"
          "   >25ms间隔   超期/有截止时间   估计空槽")
    for row in csv_rows(run):
        def values(*keys):
            return "/".join(fmt(row[k]) for k in keys)
        cost = values("duration_p50_ms","duration_p95_ms","duration_max_ms")
        gap = values("interval_p50_ms","interval_p95_ms","interval_max_ms")
        print(f'  {row["window"]:<10} {row["coverage"]:<12} {values("frames","completed"):<12} '
              f'{cost:<23} {gap:<24} {fmt(row["gaps_gt25ms"]):<10} '
              f'{values("missed","deadlines"):<15} {fmt(row["empty_slots_est"])}')
    if run["windows"].get("0-320ms",{}).get("frames_started"):
        early = [f["phases_ms"].get("AnimationStart_PerformTraversalsStart") for f in run["trace"]
                 if 0<=f["start_offset_ms"]<320]
        print("  前 320 ms 的 AnimationStart→PerformTraversalsStart (ms)"," ".join(map(fmt,early)))
    for warning in run["warnings"]:
        print("  !", warning)


def main():
    if sys.argv[1:] == ["--emit-capture"]:
        sys.stdout.write(Path(__file__).with_name("android_capture.sh").read_text(encoding="utf-8"))
        return
    parser = argparse.ArgumentParser(description=__doc__,formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("prefix",nargs="+",type=Path)
    parser.add_argument("--package",required=True)
    parser.add_argument("--window",help="exact Window name for a multi-window dump")
    parser.add_argument("--event",choices=["tap","swipe"])
    proof = parser.add_mutually_exclusive_group()
    proof.add_argument("--confirmed-foreground",metavar="PACKAGE",help="independently verified by operator")
    proof.add_argument("--legacy",action="store_true",help="unverified old records, diagnostic only")
    parser.add_argument("--input-ns",type=int,help="device monotonic event time, overrides command proxy")
    parser.add_argument("--first-swap-ns",type=int,help="independent monotonic marker for first native swap")
    parser.add_argument("--first-video-ns",type=int,help="independent monotonic marker for first video frame")
    parser.add_argument("--command-uptime",help="explicit /proc/uptime just before gesture command")
    parser.add_argument("--return-uptime",help="explicit /proc/uptime just after gesture command")
    parser.add_argument("--hz",type=float,help="only supply for a known fixed display rate, enables gap estimate")
    parser.add_argument("--json",type=Path)
    parser.add_argument("--csv",type=Path)
    args = parser.parse_args()
    if args.hz is not None and not (0<args.hz<=1000):
        parser.error("invalid fixed refresh rate")
    if len(args.prefix)>1 and any(v is not None for v in (args.input_ns,args.first_video_ns,args.first_swap_ns,
                                                       args.command_uptime,args.return_uptime)):
        parser.error("时间标记只适用于单次采集，批量运行请为每份数据写各自的 -meta.txt")
    try:
        sources = {Path(str(p).removesuffix("-frames.txt")+"-"+suffix+".txt").resolve()
                   for p in args.prefix for suffix in ("frames","cpu","stat","mem","meta","logcat","display")}
        targets = [p.resolve() for p in (args.json,args.csv) if p]
        check(len(set(targets))==len(targets) and not sources.intersection(targets), "输入和输出必须分别指定不同路径")
        runs = [analyze(path,args) for path in args.prefix]
        for run in runs:
            display(run)
        print("\n"+"\n".join(NOTES))
        for path in (args.json,args.csv):
            if path:
                path.parent.mkdir(parents=True,exist_ok=True)
        if args.json:
            args.json.write_text(json.dumps({"notes":NOTES,"fixed_hz":args.hz,"runs":runs},
                                           ensure_ascii=False,indent=2)+"\n",encoding="utf-8")
        if args.csv:
            with args.csv.open("w",encoding="utf-8",newline="") as file:
                rows = [row for run in runs for row in csv_rows(run)]
                writer = csv.DictWriter(file,fieldnames=list(rows[0]))
                writer.writeheader()
                writer.writerows(rows)
    except (ValueError, OSError, IndexError, csv.Error) as exc:
        parser.error(str(exc))


if __name__=="__main__":
    main()
