#!/usr/bin/env python3
"""Verify MiaoBili 0.4.1 LIM captures against the real 0.4.0 @ 6d8dfca LIM visual baselines.

GOLDEN BASELINE IRON LAW:
    NEVER compares against old Web Vue `compare/reference` PNGs.
    ONLY indexes and compares against the 6 approved real 0.4.0 @ 6d8dfca LIM
    baseline directories in priority order:
        1. artifacts/ts-ui-w5/baseline/compare/actual
        2. artifacts/ts-ui-w4/baseline
        3. artifacts/ts-ui-w3/baseline-compare/actual
        4. artifacts/ts-ui-m2/baseline-compare/actual
        5. artifacts/ts-ui-m1/baseline
        6. artifacts/ts-ui-m0/baseline

Requires Python 3.10+ and Pillow (no numpy). Examples:

    python3 tests/verify_040_baseline.py --list
    python3 tests/verify_040_baseline.py --sizes 390x844 --cases detail,home,following
    python3 tests/verify_040_baseline.py --jobs 2 --fail-on-diff
    python3 tests/verify_040_baseline.py --actual-dir artifacts/wave6-verify/actual

Exit codes:
    0  All executed comparisons and ROI/geometry assertions passed (or --fail-on-diff unset).
    1  One or more cases exceeded --max-diff-pct or failed an ROI/geometry assertion (--fail-on-diff).
    2  Capture, baseline resolution, input, or image I/O error.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
from datetime import datetime, timezone
from html import escape
from pathlib import Path
from typing import Any

from PIL import Image, ImageChops, __version__ as pillow_version


ROOT = Path(__file__).resolve().parents[1]
DEFAULT_BINARY_PRIMARY = Path("/data/sdd1/.miaobili-m0-target/debug/miaobili-lim")
DEFAULT_BINARY_FALLBACK = ROOT / "target/debug/miaobili-lim"
DEFAULT_OUT = ROOT / "artifacts/wave6-verify"
DEFAULT_SIZES = "390x844,1138x711,1280x800"
MEDIA = ROOT / "artifacts/ui-acceptance/2026-11-01/media/fixture-media.mp4"
SIZE_RE = re.compile(r"^[1-9]\d*x[1-9]\d*$")

# Strict priority order: w5 > w4 > w3 > m2 > m1 > m0.
APPROVED_BASELINE_DIRS: tuple[tuple[str, Path], ...] = (
    ("w5", ROOT / "artifacts/ts-ui-w5/baseline/compare/actual"),
    ("w4", ROOT / "artifacts/ts-ui-w4/baseline"),
    ("w3", ROOT / "artifacts/ts-ui-w3/baseline-compare/actual"),
    ("m2", ROOT / "artifacts/ts-ui-m2/baseline-compare/actual"),
    ("m1", ROOT / "artifacts/ts-ui-m1/baseline"),
    ("m0", ROOT / "artifacts/ts-ui-m0/baseline"),
)

# Flat filename mapping used by m1/m0 baseline directories (<route>-<form>-<theme>.png).
FLAT_BASELINE_RE = re.compile(r"^([a-z0-9-]+)-(phone|tablet)-(light|dark)$")
FLAT_FORM_SIZE = {
    "phone": "390x844",
    "tablet": "1138x711",
}

# Route/params mapping (reusing tests/compare.py CASES + Wave 4 M5 + Wave 0/1 `me` cases).
VIDEO = {"videoId": "BV1FIXTURE001"}
SEEK = {**VIDEO, "startMs": 12_000}
DYNAMIC_ARTICLE_ID = "9876543210123456789"
FIXTURE_GALLERY_IMAGES = [
    "https://i0.hdslb.com/bfs/new_dyn/fixture-draw-1.jpg",
    "https://i0.hdslb.com/bfs/new_dyn/fixture-draw-2.jpg",
]

CASES: dict[str, tuple[str, dict[str, Any]]] = {
    # Standard cases from tests/compare.py
    "home": ("home", {}),
    "ranking": ("ranking", {"board": "popular"}),
    "ranking-weekly": ("ranking", {"board": "weekly"}),
    "search-empty": ("search", {}),
    "search-results": ("search", {"query": "现场"}),
    "search-no-results": ("search", {"query": "现场", "duration": 2}),
    "search-user": ("search", {"query": "现场", "tab": "user"}),
    "search-bangumi": ("search", {"query": "经典", "tab": "bangumi"}),
    "search-ft": ("search", {"query": "人生一串", "tab": "ft"}),
    "search-live": ("search", {"query": "直播", "tab": "live"}),
    "following": ("following", {}),
    "live": ("live", {}),
    "messages": ("messages", {}),
    "space": ("space", {"mid": 10001}),
    "history": ("history", {}),
    "history-cloud": ("history", {"tab": "cloud"}),
    "favorites": ("favorites", {}),
    "favorites-cloud": ("favorites", {"tab": "cloud"}),
    "watch-later": ("later", {}),
    "pgc-follow": ("favorites", {"tab": "pgc"}),
    "pgc-timeline": ("favorites", {"tab": "timeline"}),
    "downloads": ("downloads", {}),
    "plugins": ("plugins", {}),
    "login-signed-in": ("login", {}),
    "settings": ("settings", {}),
    "settings-navigation": ("settings", {"navOpen": True}),
    "settings-shortcuts": ("settings", {"shortcutsOpen": True}),
    "home-dark": ("home", {}),
    "settings-dark": ("settings", {}),
    "search-empty-dark": ("search", {}),
    "detail": ("detail", VIDEO),
    "player-inline": ("detail", SEEK),
    "detail-related": ("detail", {**SEEK, "watchSide": "browse", "watchMobile": "queue"}),
    "detail-comments": ("detail", {**SEEK, "watchMobile": "comments"}),
    # Additional Wave 4 (M5) baseline cases
    "collection": ("collection", {"mid": 10001, "kind": "season", "id": 5001}),
    "dynamic": ("dynamic", {"dynamicId": DYNAMIC_ARTICLE_ID}),
    "dynamic-dark": ("dynamic", {"dynamicId": DYNAMIC_ARTICLE_ID}),
    "article": ("article", {"dynamicId": DYNAMIC_ARTICLE_ID}),
    "comments": ("comments", VIDEO),
    "image": ("image", {"images": FIXTURE_GALLERY_IMAGES, "index": 0}),
    "following-all": ("following", {"feedType": "all"}),
    "following-dark": ("following", {}),
    "space-drawer": ("space", {"mid": 10001, "tab": "followings"}),
    "space-dynamics": ("space", {"mid": 10001, "tab": "dynamics"}),
    "space-relations": ("space", {"mid": 10001, "tab": "followings", "standalone": True}),
    "groups-list": ("groups", {}),
    "groups-members": ("groups", {"tagId": -10}),
    "groups-assign": ("groups", {"mid": 10001, "name": "音乐现场"}),
    # Additional Wave 0/1 (`me`) baseline cases
    "me": ("me", {}),
    "me-dark": ("me", {}),
}

CORE_CASES: frozenset[str] = frozenset({
    "detail",
    "player-inline",
    "home",
    "home-dark",
    "following",
    "following-all",
    "following-dark",
    "space",
    "live",
    "search-results",
    "search-empty",
    "downloads",
    "favorites",
    "history-cloud",
    "pgc-timeline",
    "messages",
    "collection",
})


def compact(value: Any) -> str:
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def split_csv(values: list[str] | None) -> list[str]:
    return list(
        dict.fromkeys(
            part.strip()
            for raw in (values or [])
            for part in raw.split(",")
            if part.strip()
        )
    )


def assert_golden_baseline_path(path: Path) -> None:
    """Enforce Golden Baseline Iron Law: refuse any compare/reference path or unapproved root."""
    norm = path.as_posix().lower()
    resolved = path.resolve()
    resolved_norm = resolved.as_posix().lower()
    for candidate in (norm, resolved_norm):
        if "compare/reference" in candidate or "/reference/" in candidate:
            raise ValueError(
                f"GOLDEN BASELINE VIOLATION: refused prohibited reference path {path}"
            )
    approved_roots = [root.resolve() for _, root in APPROVED_BASELINE_DIRS]
    if not any(
        resolved == root or root in resolved.parents for root in approved_roots
    ):
        raise ValueError(
            f"GOLDEN BASELINE VIOLATION: baseline path {path} is outside approved 0.4.0 directories"
        )


@dataclass(frozen=True)
class BaselineEntry:
    size: str
    case: str
    source_tag: str
    path: Path


def index_golden_baselines(sizes: list[str]) -> dict[tuple[str, str], BaselineEntry]:
    """Scan the 6 approved 0.4.0 LIM baseline directories in priority order (w5 > w4 > w3 > m2 > m1 > m0)."""
    allowed_sizes = set(sizes)
    index: dict[tuple[str, str], BaselineEntry] = {}

    for tag, root_dir in APPROVED_BASELINE_DIRS:
        assert_golden_baseline_path(root_dir)
        if not root_dir.is_dir():
            continue

        # 1) Standard <size>/<case>.png layout
        for size in sizes:
            size_dir = root_dir / size
            if not size_dir.is_dir():
                continue
            for png in sorted(size_dir.glob("*.png")):
                case_name = png.stem
                if case_name not in CASES:
                    continue
                key = (size, case_name)
                if key not in index:
                    assert_golden_baseline_path(png)
                    index[key] = BaselineEntry(
                        size=size, case=case_name, source_tag=tag, path=png.resolve()
                    )

        # 2) Flat <route>-<phone|tablet>-<light|dark>.png layout (m1/m0)
        for png in sorted(root_dir.glob("*.png")):
            m = FLAT_BASELINE_RE.fullmatch(png.stem)
            if not m:
                continue
            route_stem, form, theme = m.groups()
            size = FLAT_FORM_SIZE[form]
            if size not in allowed_sizes:
                continue
            case_name = f"{route_stem}-dark" if theme == "dark" else route_stem
            if case_name not in CASES:
                continue
            key = (size, case_name)
            if key not in index:
                assert_golden_baseline_path(png)
                index[key] = BaselineEntry(
                    size=size, case=case_name, source_tag=tag, path=png.resolve()
                )

    return index


@dataclass(frozen=True)
class Task:
    size: str
    name: str
    baseline: BaselineEntry
    coarse: bool
    reduced_motion: bool = True

    @property
    def relative(self) -> Path:
        return Path(self.size) / f"{self.name}.png"

    @property
    def is_core(self) -> bool:
        return self.name in CORE_CASES

    @property
    def flags(self) -> list[str]:
        route, params = CASES[self.name]
        args = ["--route", route, "--params", compact(params), "--size", self.size]
        if self.reduced_motion:
            args.append("--reduced-motion")
        if self.coarse:
            args.append("--coarse")
        if self.name.endswith("-dark"):
            args.append("--dark")
        return args


def resolve_binary(explicit: Path | None) -> Path:
    if explicit is not None:
        return explicit.expanduser().resolve()
    if DEFAULT_BINARY_PRIMARY.is_file() and os.access(DEFAULT_BINARY_PRIMARY, os.X_OK):
        return DEFAULT_BINARY_PRIMARY.resolve()
    return DEFAULT_BINARY_FALLBACK.resolve()


def read_rgb_png(path: Path) -> Image.Image:
    with Image.open(path) as im:
        if im.format != "PNG" or im.mode not in {"RGB", "RGBA"} or getattr(im, "is_animated", False):
            raise ValueError(f"Expected single-frame RGB/RGBA PNG, got {im.format} {im.mode} at {path}")
        return im.convert("RGB")


def compute_diff_metrics(
    baseline: Image.Image,
    actual: Image.Image,
    threshold_rgb: int,
    diff_out: Path | None = None,
) -> dict[str, Any]:
    """Compute exact full-frame (or cropped) RGB diff metrics using pure Pillow."""
    if baseline.size != actual.size:
        raise ValueError(f"Image dimensions differ: baseline={baseline.size} vs actual={actual.size}")

    w, h = baseline.size
    total = w * h
    delta = ImageChops.difference(baseline, actual)
    r_band, g_band, b_band = delta.split()
    max_rgb = ImageChops.lighter(ImageChops.lighter(r_band, g_band), b_band)

    max_hist = max_rgb.histogram()
    diff_pixels_gt12 = sum(max_hist[13:])
    diff_pixels_thresh = sum(max_hist[threshold_rgb + 1 :])

    rgb_hist = delta.histogram()  # 768 bins: 256 R + 256 G + 256 B
    rgb_sum = sum((i % 256) * n for i, n in enumerate(rgb_hist))
    rgb_sq = sum(((i % 256) ** 2) * n for i, n in enumerate(rgb_hist))

    thresh_mask = max_rgb.point([0] * (threshold_rgb + 1) + [255] * (255 - threshold_rgb))
    bbox = thresh_mask.getbbox()
    raw_bbox = max_rgb.getbbox()

    if diff_out is not None:
        # Build high-visibility visual diff: dimmed grayscale actual + red/amber highlight on >threshold pixels.
        dim_gray = actual.convert("L").point(lambda v: v // 4)
        base_vis = Image.merge("RGB", (dim_gray, dim_gray, dim_gray))
        severe_mask = max_rgb.point([0] * 65 + [255] * (256 - 65))
        mod_color = Image.new("RGB", (w, h), (245, 52, 98))
        sev_color = Image.new("RGB", (w, h), (255, 212, 38))
        vis = Image.composite(mod_color, base_vis, thresh_mask)
        vis = Image.composite(sev_color, vis, severe_mask)
        vis.save(diff_out, compress_level=2)

    return {
        "pixels": total,
        "diff_pixels_gt12": diff_pixels_gt12,
        "diff_pct_gt12": round(diff_pixels_gt12 * 100.0 / total, 4) if total else 0.0,
        "diff_pixels": diff_pixels_thresh,
        "diff_pct": round(diff_pixels_thresh * 100.0 / total, 4) if total else 0.0,
        "rgb_mae": round(rgb_sum / (3.0 * total), 4) if total else 0.0,
        "rgb_rmse": round(math.sqrt(rgb_sq / (3.0 * total)), 4) if total else 0.0,
        "max_rgb": max_rgb.getextrema()[1],
        "bbox": list(bbox) if bbox else None,
        "raw_bbox": list(raw_bbox) if raw_bbox else None,
    }


def _clamp_box(box: tuple[int, int, int, int], w: int, h: int) -> tuple[int, int, int, int]:
    x0, y0, x1, y1 = box
    return (max(0, min(x0, w)), max(0, min(y0, h)), max(0, min(x1, w)), max(0, min(y1, h)))


def _roi_diff(
    name: str,
    baseline: Image.Image,
    actual: Image.Image,
    box: tuple[int, int, int, int],
    threshold_rgb: int,
    max_diff_pct: float,
    note: str = "",
) -> dict[str, Any]:
    w, h = baseline.size
    cb = _clamp_box(box, w, h)
    b_crop = baseline.crop(cb)
    a_crop = actual.crop(cb)
    m = compute_diff_metrics(b_crop, a_crop, threshold_rgb, diff_out=None)
    passed = m["diff_pct"] <= max_diff_pct
    detail = f"diff>{threshold_rgb}={m['diff_pct']:.2f}% (limit <= {max_diff_pct:.2f}%), MAE={m['rgb_mae']:.2f}"
    if note:
        detail = f"{note}; {detail}"
    return {
        "name": name,
        "kind": "roi",
        "box": list(cb),
        "passed": passed,
        "diff_pct": m["diff_pct"],
        "diff_pct_gt12": m["diff_pct_gt12"],
        "max_diff_pct": round(max_diff_pct, 2),
        "detail": detail,
    }


def _find_white_top_y(im: Image.Image, x: int, y_start: int, y_end: int) -> int | None:
    px = im.load()
    w, h = im.size
    x = max(0, min(x, w - 1))
    for y in range(max(0, y_start), min(h, y_end)):
        r, g, b = px[x, y]
        if r > 245 and g > 245 and b > 245:
            return y
    return None


def _find_cover_bands(
    im: Image.Image, x: int, y_start: int = 0, y_end: int | None = None, min_height: int = 60
) -> list[tuple[int, int]]:
    px = im.load()
    w, h = im.size
    x = max(0, min(x, w - 1))
    end = h if y_end is None else min(h, y_end)
    bg = px[2, 2]
    bands: list[tuple[int, int]] = []
    in_band = False
    start = 0
    for y in range(max(0, y_start), end):
        r, g, b = px[x, y]
        d = max(abs(r - bg[0]), abs(g - bg[1]), abs(b - bg[2]))
        if d >= 4 and not in_band:
            in_band = True
            start = y
        elif d < 4 and in_band:
            if y - start >= min_height:
                bands.append((start, y - 1))
            in_band = False
    if in_band and end - start >= min_height:
        bands.append((start, end - 1))
    return bands


def _find_bright_top_y(im: Image.Image, box: tuple[int, int, int, int], min_rgb: int = 80) -> int | None:
    px = im.load()
    x0, y0, x1, y1 = _clamp_box(box, im.width, im.height)
    for y in range(y0, y1):
        for x in range(x0, x1):
            if max(px[x, y]) > min_rgb:
                return y
    return None


def _find_white_span_height(im: Image.Image, x: int, y_start: int, y_end: int) -> tuple[int, int, int] | None:
    px = im.load()
    w, h = im.size
    x = max(0, min(x, w - 1))
    ys = [
        y
        for y in range(max(0, y_start), min(h, y_end))
        if px[x, y][0] > 245 and px[x, y][1] > 245 and px[x, y][2] > 245
    ]
    if not ys:
        return None
    return (min(ys), max(ys), max(ys) - min(ys) + 1)


def _count_horizontal_placeholder_segments(
    im: Image.Image, y: int, x_start: int, x_end: int, min_width: int = 20
) -> list[tuple[int, int]]:
    px = im.load()
    w, h = im.size
    y = max(0, min(y, h - 1))
    x0 = max(0, min(x_start, w))
    x1 = max(0, min(x_end, w))
    segs: list[tuple[int, int]] = []
    in_seg = False
    s = 0
    for x in range(x0, x1):
        r, g, b = px[x, y]
        # Warm-grey placeholder thumbnail on white background
        is_img = 190 <= r <= 245 and abs(r - g) <= 14 and abs(r - b) <= 18
        if is_img and not in_seg:
            in_seg = True
            s = x
        elif not is_img and in_seg:
            if x - s >= min_width:
                segs.append((s, x - 1))
            in_seg = False
    if in_seg and x1 - s >= min_width:
        segs.append((s, x1 - 1))
    return segs


def _has_red_dot(im: Image.Image, box: tuple[int, int, int, int]) -> int:
    px = im.load()
    x0, y0, x1, y1 = _clamp_box(box, im.width, im.height)
    count = 0
    for y in range(y0, y1):
        for x in range(x0, x1):
            r, g, b = px[x, y]
            if r > 180 and g < 90 and b < 90:
                count += 1
    return count


def evaluate_rois(
    case: str,
    size: str,
    baseline: Image.Image,
    actual: Image.Image,
    threshold_rgb: int,
    max_diff_pct: float,
) -> list[dict[str, Any]]:
    """Run Phase 0 Revision §5 Key Control ROI & Geometry Assertions for (case, size)."""
    w, h = baseline.size
    tight_limit = max(max_diff_pct, 4.5)
    panel_limit = max(max_diff_pct, 3.5)
    checks: list[dict[str, Any]] = []

    # ------------------------------------------------------------------
    # 1. detail / player-inline wide (1138x711, 1280x800)
    # ------------------------------------------------------------------
    if case in {"detail", "player-inline"} and size in {"1138x711", "1280x800"}:
        stage_w = 770 if size == "1138x711" else 864
        header_h = 182 if size == "1138x711" else 174
        apx = actual.load()
        bpx = baseline.load()

        # Geometry: flush-edge sharp-corner black stage rect (zero rounded margins)
        corners = [(0, 0), (0, h - 1), (stage_w - 1, 0), (stage_w - 1, h - 1)]
        corner_vals = {f"({x},{y})": apx[x, y] for x, y in corners}
        corners_ok = all(max(rgb) <= 24 for rgb in corner_vals.values())
        rail_sample = apx[stage_w + 4, h // 2]
        rail_ok = min(rail_sample) >= 200
        checks.append({
            "name": "stage_flush_corners",
            "kind": "geometry",
            "box": [0, 0, stage_w, h],
            "passed": corners_ok and rail_ok,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": (
                f"stageW={stage_w}, corners={corner_vals} (all <=24: {corners_ok}), "
                f"rail@({stage_w + 4},{h // 2})={rail_sample} (light: {rail_ok})"
            ),
        })

        # ROI + geometry: right rail warm-grey header
        checks.append(
            _roi_diff(
                "right_rail_warm_header",
                baseline,
                actual,
                (stage_w, 0, w, header_h),
                threshold_rgb,
                panel_limit,
                "Right rail warm-grey header",
            )
        )
        b_hdr = bpx[stage_w + 12, 8]
        a_hdr = apx[stage_w + 12, 8]
        hdr_delta = max(abs(a_hdr[i] - b_hdr[i]) for i in range(3))
        not_pure_white = min(a_hdr) < 248
        checks.append({
            "name": "right_rail_header_warm_grey",
            "kind": "geometry",
            "box": [stage_w, 0, w, header_h],
            "passed": hdr_delta <= 20 and not_pure_white,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": f"header bg actual={a_hdr} vs baseline={b_hdr} (delta={hdr_delta} <=20, warm={not_pure_white})",
        })

        # ROI + geometry: right rail lower white reading area
        checks.append(
            _roi_diff(
                "right_rail_white_reading",
                baseline,
                actual,
                (stage_w, header_h, w, h),
                threshold_rgb,
                panel_limit,
                "Right rail lower white reading area",
            )
        )
        b_ry = _find_white_top_y(baseline, stage_w + 40, 100, 320)
        a_ry = _find_white_top_y(actual, stage_w + 40, 100, 320)
        ry_ok = b_ry is not None and a_ry is not None and abs(a_ry - b_ry) <= 8
        checks.append({
            "name": "right_rail_white_top_y",
            "kind": "geometry",
            "box": [stage_w + 35, 100, stage_w + 45, 320],
            "passed": ry_ok,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": f"actual_y={a_ry} vs baseline_y={b_ry} (tol ±8px)",
        })

        # ROI: bottom-right controls (volume slider on 1280, borderless 倍速, fullscreen)
        br_box = (630, 660, 764, 706) if size == "1138x711" else (640, 748, 858, 794)
        checks.append(
            _roi_diff(
                "bottom_right_controls",
                baseline,
                actual,
                br_box,
                threshold_rgb,
                tight_limit,
                "Bottom-right controls (volume/倍速/fullscreen)",
            )
        )

        # ROI: top-right stage icons (cast/PiP + settings gear)
        tr_box = (670, 4, 764, 52) if size == "1138x711" else (764, 4, 858, 52)
        checks.append(
            _roi_diff(
                "top_right_stage_icons",
                baseline,
                actual,
                tr_box,
                threshold_rgb,
                tight_limit,
                "Top-right PiP & settings gear",
            )
        )

        # ROI + geometry: 3-image single-row comment strip on 1138x711
        if size == "1138x711":
            img_box = (825, 444, 1122, 548)
            checks.append(
                _roi_diff(
                    "comment_3img_single_row",
                    baseline,
                    actual,
                    img_box,
                    threshold_rgb,
                    tight_limit,
                    "Comment 3-image single-row strip",
                )
            )
            b_segs = _count_horizontal_placeholder_segments(baseline, 495, 825, 1122)
            a_segs = _count_horizontal_placeholder_segments(actual, 495, 825, 1122)
            checks.append({
                "name": "comment_3img_three_segments",
                "kind": "geometry",
                "box": [825, 490, 1122, 500],
                "passed": len(a_segs) == 3,
                "diff_pct": None,
                "max_diff_pct": None,
                "detail": f"actual_segments={len(a_segs)} {a_segs} vs baseline={len(b_segs)} (expected 3 in single row)",
            })

    # ------------------------------------------------------------------
    # 2. detail / player-inline narrow (390x844)
    # ------------------------------------------------------------------
    elif case in {"detail", "player-inline"} and size == "390x844":
        back_box = (0, 0, 56, 56)
        checks.append(
            _roi_diff(
                "top_left_back_button",
                baseline,
                actual,
                back_box,
                threshold_rgb,
                tight_limit,
                "Top-left back button (no +8dp/double safeTop)",
            )
        )
        b_back_y = _find_bright_top_y(baseline, back_box)
        a_back_y = _find_bright_top_y(actual, back_box)
        back_y_ok = b_back_y is not None and a_back_y is not None and abs(a_back_y - b_back_y) <= 3
        checks.append({
            "name": "back_button_top_y",
            "kind": "geometry",
            "box": list(back_box),
            "passed": back_y_ok,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": f"actual_top_y={a_back_y} vs baseline_top_y={b_back_y} (tol ±3px)",
        })

        # Geometry: white reading area top edge Y scan at x=195, y=230..500
        b_wy = _find_white_top_y(baseline, 195, 230, 500)
        a_wy = _find_white_top_y(actual, 195, 230, 500)
        wy_ok = b_wy is not None and a_wy is not None and abs(a_wy - b_wy) <= 8
        checks.append({
            "name": "white_reading_top_y",
            "kind": "geometry",
            "box": [190, 230, 200, 500],
            "passed": wy_ok,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": f"actual_white_top_y={a_wy} vs baseline_white_top_y={b_wy} (tol ±8px; catches +47px shift)",
        })

        checks.append(
            _roi_diff(
                "top_right_settings_gear",
                baseline,
                actual,
                (334, 0, 390, 56),
                threshold_rgb,
                tight_limit,
                "Top-right settings gear",
            )
        )
        checks.append(
            _roi_diff(
                "bottom_right_controls",
                baseline,
                actual,
                (276, 174, 386, 214),
                threshold_rgb,
                tight_limit,
                "Bottom-right borderless 倍速 & fullscreen",
            )
        )

    # ------------------------------------------------------------------
    # 3. following / following-all / following-dark (390x844, 1138x711, 1280x800)
    # ------------------------------------------------------------------
    elif case in {"following", "following-all", "following-dark"} and size in {"390x844", "1138x711", "1280x800"}:
        all_boxes = {
            "390x844": (16, 16, 86, 98),
            "1138x711": (108, 24, 180, 110),
            "1280x800": (124, 32, 196, 118),
        }
        up_boxes = {
            "390x844": (88, 16, 232, 98),
            "1138x711": (188, 24, 356, 110),
            "1280x800": (204, 32, 372, 118),
        }
        tab_boxes = {
            "390x844": (12, 112, 240, 164),
            "1138x711": (96, 120, 340, 180),
            "1280x800": (112, 128, 356, 188),
        }
        checks.append(
            _roi_diff(
                "top_left_all_button",
                baseline,
                actual,
                all_boxes[size],
                threshold_rgb,
                tight_limit,
                "Top-left '全部' button",
            )
        )
        checks.append(
            _roi_diff(
                "live_up_avatar_rings",
                baseline,
                actual,
                up_boxes[size],
                threshold_rgb,
                tight_limit,
                "Live UP avatar rings & dots",
            )
        )
        b_red = _has_red_dot(baseline, up_boxes[size])
        a_red = _has_red_dot(actual, up_boxes[size])
        checks.append({
            "name": "live_red_dots_present",
            "kind": "geometry",
            "box": list(up_boxes[size]),
            "passed": a_red >= 6 if b_red >= 6 else True,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": f"red_dot_pixels actual={a_red} vs baseline={b_red}",
        })
        checks.append(
            _roi_diff(
                "compact_left_tabs",
                baseline,
                actual,
                tab_boxes[size],
                threshold_rgb,
                tight_limit,
                "Compact left-aligned tabs (视频/全部动态/图文)",
            )
        )

    # ------------------------------------------------------------------
    # 4. space (390x844, 1138x711, 1280x800)
    # ------------------------------------------------------------------
    elif case == "space" and size in {"390x844", "1138x711", "1280x800"}:
        hdr_boxes = {
            "390x844": (14, 62, 376, 254),
            "1138x711": (24, 70, 1114, 200),
            "1280x800": (28, 78, 1252, 208),
        }
        pill_boxes = {
            "390x844": (12, 260, 378, 384),
            "1138x711": (24, 212, 420, 320),
            "1280x800": (28, 220, 440, 328),
        }
        probe_x = 95 if size == "390x844" else 120
        checks.append(
            _roi_diff(
                "header_avatar_follow_cta",
                baseline,
                actual,
                hdr_boxes[size],
                threshold_rgb,
                panel_limit,
                "Space header avatar & follow CTA",
            )
        )
        checks.append(
            _roi_diff(
                "white_filter_pills",
                baseline,
                actual,
                pill_boxes[size],
                threshold_rgb,
                tight_limit,
                "Space white filter pills",
            )
        )
        b_bands = _find_cover_bands(baseline, probe_x, 260, min(h, 620))
        a_bands = _find_cover_bands(actual, probe_x, 260, min(h, 620))
        b_y = b_bands[0][0] if b_bands else None
        a_y = a_bands[0][0] if a_bands else None
        y_ok = b_y is not None and a_y is not None and abs(a_y - b_y) <= 6
        checks.append({
            "name": "first_video_row_y",
            "kind": "geometry",
            "box": [probe_x - 4, 260, probe_x + 4, min(h, 620)],
            "passed": y_ok,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": f"actual_first_cover_y={a_y} vs baseline={b_y} (tol ±6px)",
        })

    # ------------------------------------------------------------------
    # 5. live (390x844, 1138x711, 1280x800)
    # ------------------------------------------------------------------
    elif case == "live" and size in {"390x844", "1138x711", "1280x800"}:
        top_boxes = {
            "390x844": (0, 0, 390, 118),
            "1138x711": (0, 0, 1138, 126),
            "1280x800": (0, 0, 1280, 134),
        }
        list_boxes = {
            "390x844": (12, 118, 378, 220),
            "1138x711": (40, 126, 420, 420),
            "1280x800": (24, 134, 380, 420),
        }
        checks.append(
            _roi_diff(
                "top_tabs_no_extra_refresh",
                baseline,
                actual,
                top_boxes[size],
                threshold_rgb,
                tight_limit,
                "Top tabs (关注主播/热门直播) & no extra refresh button",
            )
        )
        checks.append(
            _roi_diff(
                "room_list",
                baseline,
                actual,
                list_boxes[size],
                threshold_rgb,
                panel_limit,
                "Live room list",
            )
        )

    # ------------------------------------------------------------------
    # 6. search-results / search-empty / search-empty-dark
    # ------------------------------------------------------------------
    elif case == "search-results" and size in {"390x844", "1138x711", "1280x800"}:
        bar_boxes = {
            "390x844": (0, 0, 390, 72),
            "1138x711": (0, 0, 1138, 84),
            "1280x800": (0, 0, 1280, 92),
        }
        row_boxes = {
            "390x844": (12, 156, 378, 316),
            "1138x711": (40, 164, 1098, 360),
            "1280x800": (24, 172, 1256, 370),
        }
        probe_x = 95 if size == "390x844" else 160
        checks.append(
            _roi_diff(
                "search_bar_top",
                baseline,
                actual,
                bar_boxes[size],
                threshold_rgb,
                tight_limit,
                "Search bar top (no +8dp shift)",
            )
        )
        checks.append(
            _roi_diff(
                "first_video_row",
                baseline,
                actual,
                row_boxes[size],
                threshold_rgb,
                panel_limit,
                "First search result video row",
            )
        )
        b_bands = _find_cover_bands(baseline, probe_x, 100, 420)
        a_bands = _find_cover_bands(actual, probe_x, 100, 420)
        b_y = b_bands[0][0] if b_bands else None
        a_y = a_bands[0][0] if a_bands else None
        y_ok = b_y is not None and a_y is not None and abs(a_y - b_y) <= 6
        checks.append({
            "name": "first_video_row_y",
            "kind": "geometry",
            "box": [probe_x - 4, 100, probe_x + 4, 420],
            "passed": y_ok,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": f"actual_first_cover_y={a_y} vs baseline={b_y} (tol ±6px)",
        })

    elif case in {"search-empty", "search-empty-dark"} and size in {"390x844", "1138x711", "1280x800"}:
        bar_boxes = {
            "390x844": (12, 190, 378, 276),
            "1138x711": (220, 160, 918, 250),
            "1280x800": (290, 180, 990, 270),
        }
        checks.append(
            _roi_diff(
                "search_bar_centered",
                baseline,
                actual,
                bar_boxes[size],
                threshold_rgb,
                tight_limit,
                "Empty search centered bar",
            )
        )

    # ------------------------------------------------------------------
    # 7. home / home-dark (390x844)
    # ------------------------------------------------------------------
    elif case in {"home", "home-dark"} and size == "390x844":
        b_bands = _find_cover_bands(baseline, 95, 0, h, min_height=60)
        a_bands = _find_cover_bands(actual, 95, 0, h, min_height=60)
        b_tops = [b[0] for b in b_bands[:4]]
        a_tops = [a[0] for a in a_bands[:4]]
        b_pitches = [b_tops[i + 1] - b_tops[i] for i in range(len(b_tops) - 1)]
        a_pitches = [a_tops[i + 1] - a_tops[i] for i in range(len(a_tops) - 1)]
        row2_ok = len(a_tops) >= 2 and len(b_tops) >= 2 and abs(a_tops[1] - b_tops[1]) <= 4
        pitch_ok = (
            len(a_pitches) >= 3
            and len(b_pitches) >= 3
            and all(abs(ap - bp) <= 4 for ap, bp in zip(a_pitches[:3], b_pitches[:3]))
        )
        checks.append({
            "name": "home_row_pitch_and_row2_top",
            "kind": "geometry",
            "box": [90, 0, 100, h],
            "passed": row2_ok and pitch_ok,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": (
                f"actual_tops={a_tops} pitches={a_pitches} vs "
                f"baseline_tops={b_tops} pitches={b_pitches} (tol ±4px; catches 189px pitch)"
            ),
        })
        checks.append(
            _roi_diff(
                "bottom_floating_nav_and_search",
                baseline,
                actual,
                (36, 756, 356, 834),
                threshold_rgb,
                tight_limit,
                "Bottom floating nav bar & search circle",
            )
        )

    # ------------------------------------------------------------------
    # 8. downloads, favorites, history-cloud, pgc-timeline, messages, collection
    # ------------------------------------------------------------------
    elif case == "downloads" and size in {"390x844", "1138x711", "1280x800"}:
        top_boxes = {
            "390x844": (12, 68, 378, 266),
            "1138x711": (24, 76, 1114, 262),
            "1280x800": (28, 84, 1252, 270),
        }
        probe_x = 40 if size == "390x844" else w // 2 - 220
        checks.append(
            _roi_diff(
                "storage_and_filter_pills",
                baseline,
                actual,
                top_boxes[size],
                threshold_rgb,
                panel_limit,
                "Downloads storage header & filter pills",
            )
        )
        b_span = _find_white_span_height(baseline, probe_x, 266, h - 10)
        a_span = _find_white_span_height(actual, probe_x, 266, h - 10)
        h_ok = b_span is not None and a_span is not None and abs(a_span[2] - b_span[2]) <= 12
        checks.append({
            "name": "empty_state_card_height",
            "kind": "geometry",
            "box": [probe_x - 4, 266, probe_x + 4, h - 10],
            "passed": h_ok,
            "diff_pct": None,
            "max_diff_pct": None,
            "detail": f"actual_span={a_span} vs baseline_span={b_span} (height tol ±12px)",
        })

    elif case == "favorites" and size in {"390x844", "1138x711", "1280x800"}:
        boxes = {
            "390x844": (12, 64, 378, 344),
            "1138x711": (44, 68, 1094, 380),
            "1280x800": (24, 76, 1256, 390),
        }
        checks.append(
            _roi_diff(
                "tabs_and_folder_card",
                baseline,
                actual,
                boxes[size],
                threshold_rgb,
                panel_limit,
                "Favorites tabs & folder card",
            )
        )

    elif case == "history-cloud" and size in {"390x844", "1138x711", "1280x800"}:
        pill_boxes = {
            "390x844": (12, 64, 378, 224),
            "1138x711": (44, 68, 1094, 224),
            "1280x800": (24, 76, 1256, 232),
        }
        row_boxes = {
            "390x844": (12, 252, 378, 356),
            "1138x711": (44, 240, 1094, 360),
            "1280x800": (24, 248, 1256, 368),
        }
        checks.append(
            _roi_diff(
                "filter_pills_and_search",
                baseline,
                actual,
                pill_boxes[size],
                threshold_rgb,
                tight_limit,
                "Cloud history filter pills & search input",
            )
        )
        checks.append(
            _roi_diff(
                "first_history_row",
                baseline,
                actual,
                row_boxes[size],
                threshold_rgb,
                panel_limit,
                "Cloud history first item row",
            )
        )

    elif case == "pgc-timeline" and size in {"390x844", "1138x711", "1280x800"}:
        pill_boxes = {
            "390x844": (12, 64, 378, 300),
            "1138x711": (44, 68, 1094, 310),
            "1280x800": (24, 76, 1256, 318),
        }
        card_boxes = {
            "390x844": (12, 304, 378, 430),
            "1138x711": (44, 314, 1094, 446),
            "1280x800": (24, 322, 1256, 456),
        }
        checks.append(
            _roi_diff(
                "tabs_and_day_pills",
                baseline,
                actual,
                pill_boxes[size],
                threshold_rgb,
                tight_limit,
                "PGC timeline tabs & day filter pills",
            )
        )
        checks.append(
            _roi_diff(
                "first_timeline_card",
                baseline,
                actual,
                card_boxes[size],
                threshold_rgb,
                panel_limit,
                "PGC timeline first episode card",
            )
        )

    elif case == "messages" and size in {"390x844", "1138x711", "1280x800"}:
        tab_boxes = {
            "390x844": (12, 16, 378, 72),
            "1138x711": (220, 24, 640, 88),
            "1280x800": (250, 32, 660, 96),
        }
        msg_boxes = {
            "390x844": (12, 76, 378, 224),
            "1138x711": (220, 92, 1020, 240),
            "1280x800": (250, 96, 1120, 244),
        }
        checks.append(
            _roi_diff(
                "top_tabs_unread_dots",
                baseline,
                actual,
                tab_boxes[size],
                threshold_rgb,
                tight_limit,
                "Messages tabs & unread red dots",
            )
        )
        checks.append(
            _roi_diff(
                "first_message_and_icons",
                baseline,
                actual,
                msg_boxes[size],
                threshold_rgb,
                tight_limit,
                "First message row & action icons",
            )
        )

    elif case == "collection" and size in {"390x844", "1138x711", "1280x800"}:
        hdr_boxes = {
            "390x844": (12, 184, 378, 344),
            "1138x711": (24, 178, 1114, 276),
            "1280x800": (28, 186, 1252, 284),
        }
        ep_boxes = {
            "390x844": (12, 344, 378, 560),
            "1138x711": (24, 278, 1114, 510),
            "1280x800": (28, 286, 1252, 520),
        }
        checks.append(
            _roi_diff(
                "collection_header_card",
                baseline,
                actual,
                hdr_boxes[size],
                threshold_rgb,
                panel_limit,
                "Collection header card & Play All CTA",
            )
        )
        checks.append(
            _roi_diff(
                "collection_episodes_card",
                baseline,
                actual,
                ep_boxes[size],
                threshold_rgb,
                panel_limit,
                "Collection episodes card",
            )
        )

    return checks


def capture_screenshot(
    args: argparse.Namespace, binary: Path, task: Task, target: Path, flags: list[str]
) -> None:
    if args.actual_dir:
        src = args.actual_dir / task.relative
        if not src.is_file():
            raise RuntimeError(f"Missing pre-captured PNG at {src}")
        shutil.copyfile(src, target)
        return

    env = os.environ.copy()
    env["RES_OPTIONS"] = "attempts:0 timeout:1"
    for key in ("http_proxy", "https_proxy", "all_proxy"):
        env[key] = env[key.upper()] = "http://127.0.0.1:1"
    env["no_proxy"] = env["NO_PROXY"] = "localhost,127.0.0.1,::1"
    env.pop("MIAOBB_FIXTURE_MEDIA", None)
    if args.media:
        env["MIAOBB_FIXTURE_MEDIA"] = str(args.media)

    with tempfile.TemporaryDirectory(dir=args.out, prefix="fixture-") as temp:
        data_dir = Path(temp) / "data"
        data_dir.mkdir()
        screen = Path(temp) / "screen.png"
        cmd = [
            str(binary),
            "--fixture",
            "--data-dir",
            str(data_dir),
            "--screenshot",
            str(screen),
            *flags,
        ]
        try:
            proc = subprocess.run(
                cmd,
                cwd=ROOT,
                env=env,
                stdin=subprocess.DEVNULL,
                timeout=args.timeout,
                stdout=subprocess.PIPE,
                stderr=subprocess.STDOUT,
            )
        except subprocess.TimeoutExpired:
            raise RuntimeError(f"Capture timed out after {args.timeout:g}s") from None

        if proc.returncode or not screen.is_file() or not screen.stat().st_size:
            tail = proc.stdout[-1000:].decode("utf-8", "replace").strip()
            reason = f"Exit {proc.returncode}" if proc.returncode else "No screenshot produced"
            raise RuntimeError(f"{reason}. {tail}".strip())
        screen.replace(target)


def run_task(args: argparse.Namespace, binary: Path, task: Task) -> dict[str, Any]:
    start = time.monotonic()
    flags = list(task.flags)
    if args.wait_ms:
        flags.extend(["--wait-ms", str(args.wait_ms)])

    row: dict[str, Any] = {
        "size": task.size,
        "case": task.name,
        "core": task.is_core,
        "baseline_source": task.baseline.source_tag,
        "baseline_origin": str(task.baseline.path),
        "flags": flags,
        "status": "error",
        "full_frame_pass": False,
        "roi_status": "error",
        "rois": [],
    }
    paths = {
        key: args.out / key / task.relative
        for key in ("baseline", "actual", "diff")
    }
    try:
        assert_golden_baseline_path(task.baseline.path)
        for p in paths.values():
            p.parent.mkdir(parents=True, exist_ok=True)
        expected = tuple(map(int, task.size.split("x")))

        shutil.copyfile(task.baseline.path, paths["baseline"])
        capture_screenshot(args, binary, task, paths["actual"], flags)

        row["baseline_sha256"] = sha256(paths["baseline"])
        row["actual_sha256"] = sha256(paths["actual"])

        base_im = read_rgb_png(paths["baseline"])
        act_im = read_rgb_png(paths["actual"])
        if base_im.size != expected:
            raise ValueError(f"Baseline is {base_im.width}x{base_im.height}, expected {task.size}")
        if act_im.size != expected:
            raise ValueError(f"Actual is {act_im.width}x{act_im.height}, expected {task.size}")

        metrics = compute_diff_metrics(base_im, act_im, args.threshold_rgb, diff_out=paths["diff"])
        row.update(metrics)

        rois = evaluate_rois(
            task.name,
            task.size,
            base_im,
            act_im,
            args.threshold_rgb,
            args.max_diff_pct,
        )
        row["rois"] = rois
        full_ok = metrics["diff_pct"] <= args.max_diff_pct
        row["full_frame_pass"] = full_ok

        if not rois:
            row["roi_status"] = "n/a"
            roi_ok = True
        else:
            roi_passed = sum(1 for r in rois if r["passed"])
            roi_ok = roi_passed == len(rois)
            row["roi_status"] = (
                f"PASS ({roi_passed}/{len(rois)})"
                if roi_ok
                else f"FAIL ({roi_passed}/{len(rois)})"
            )

        row["status"] = "pass" if (full_ok and roi_ok) else "fail"
    except (OSError, ValueError, RuntimeError, Image.DecompressionBombError) as exc:
        row["error"] = str(exc)

    row["files"] = {
        key: path.relative_to(args.out).as_posix()
        for key, path in paths.items()
        if path.is_file()
    }
    row["seconds"] = round(time.monotonic() - start, 3)
    return row


def summarize(rows: list[dict[str, Any]]) -> dict[str, Any]:
    passed = sum(1 for r in rows if r["status"] == "pass")
    failed = sum(1 for r in rows if r["status"] == "fail")
    errors = sum(1 for r in rows if r["status"] == "error")
    core_failed = sum(1 for r in rows if r["core"] and r["status"] != "pass")
    roi_total = sum(len(r.get("rois", [])) for r in rows)
    roi_failed = sum(
        1 for r in rows for roi in r.get("rois", []) if not roi.get("passed", False)
    )
    return {
        "total": len(rows),
        "pass": passed,
        "fail": failed,
        "error": errors,
        "core_failed": core_failed,
        "roi_total": roi_total,
        "roi_failed": roi_failed,
    }


HTML_HEAD = """<!DOCTYPE html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>MiaoBili 0.4.1 vs Real 0.4.0 @ 6d8dfca Baseline Verification</title>
<style>
*{box-sizing:border-box}
body{margin:auto;padding:2vw;max-width:1920px;font:14px/1.5 system-ui,-apple-system,sans-serif;background:#f4f5f2;color:#1b1f23;overflow-wrap:anywhere}
h1,h2,h3,p,figure{margin:0 0 .5rem}
header,article,details{padding:1rem;margin-bottom:1rem;background:#fff;border:1px solid #d9ddd6;border-radius:10px}
header{border-left:5px solid #1b1f23}
a{color:#1b5e91}
code,pre{font-family:ui-monospace,SFMono-Regular,Menlo,monospace;font-size:12.5px;white-space:pre-wrap}
small,figcaption{color:#55606e}
nav{display:flex;gap:.8rem;align-items:center;flex-wrap:wrap;margin:0 0 1rem}
input,select{font:inherit;padding:.35rem .5rem;border:1px solid #b8c0cc;border-radius:6px;background:#fff}
.grid{display:grid;grid-template-columns:repeat(3,minmax(0,1fr));gap:10px;margin-top:.6rem}
img{display:block;width:100%;height:auto;border:1px solid #e1e4e8;background:#111}
article{border-left:5px solid #888}
article.pass{border-left-color:#157f4b}
article.fail{border-left-color:#c9372c}
article.error{border-left-color:#8f1d42}
.badge{display:inline-block;padding:.1rem .45rem;border-radius:999px;font-size:12px;font-weight:600;vertical-align:middle}
.b-pass{background:#dcfce7;color:#166534}
.b-fail{background:#fee2e2;color:#991b1b}
.b-error{background:#fce7f3;color:#9d174d}
.b-core{background:#e0e7ff;color:#3730a3}
.b-src{background:#f3f4f6;color:#374151}
table.roi{width:100%;border-collapse:collapse;margin:.55rem 0;font-size:13px}
table.roi th,table.roi td{padding:.3rem .5rem;border:1px solid #e5e7eb;text-align:left}
table.roi th{background:#f8fafc;color:#475569}
tr.roi-fail td{background:#fef2f2}
summary{cursor:pointer;font-weight:600}
@media(max-width:960px){.grid{grid-template-columns:1fr}}
</style><body>"""


def render_html(report: dict[str, Any]) -> str:
    run = report["run"]
    s = report["summary"]
    parts = [
        HTML_HEAD,
        "<header>",
        "<h1>MiaoBili 0.4.1 vs Real 0.4.0 @ 6d8dfca Visual Baseline &amp; ROI Report</h1>",
        f"<h2>{s['total']} cases · <span class='badge b-pass'>{s['pass']} pass</span> "
        f"<span class='badge b-fail'>{s['fail']} fail</span> "
        f"<span class='badge b-error'>{s['error']} error</span> · "
        f"ROIs: {s['roi_total'] - s['roi_failed']}/{s['roi_total']} passed</h2>",
        f"<p>Threshold: <code>max(|dr|,|dg|,|db|) &gt; {run['threshold_rgb']}</code> · "
        f"Max diff%: <code>{run['max_diff_pct']}%</code> · Elapsed: <code>{run['seconds']:.2f}s</code> · "
        f"<a href='metrics.json'>metrics.json</a></p>",
        "<p><b>Golden Baseline Iron Law:</b> Exclusively compared against the 6 real 0.4.0 @ 6d8dfca LIM baseline "
        "directories (<code>w5 &gt; w4 &gt; w3 &gt; m2 &gt; m1 &gt; m0</code>). Zero Web <code>compare/reference</code> images used.</p>",
        "</header>",
        "<details><summary>Run Configuration &amp; Approved Baseline Directories</summary>"
        f"<pre>{escape(json.dumps(run, indent=2, ensure_ascii=False))}</pre></details>",
        "<nav>"
        "<label>Filter <input id='q' type='search' placeholder='case, size, source...'></label>"
        "<label>Status <select id='st'><option value=''>All</option><option value='fail'>fail</option>"
        "<option value='error'>error</option><option value='pass'>pass</option></select></label>"
        "<label>ROI <select id='rf'><option value=''>All</option><option value='roi-fail'>ROI failed</option>"
        "<option value='has-roi'>Has ROIs</option></select></label>"
        "<span id='cnt'></span></nav>",
    ]

    for row in report["results"]:
        st = row["status"]
        has_roi = bool(row.get("rois"))
        roi_fail = any(not r["passed"] for r in row.get("rois", []))
        core_badge = " <span class='badge b-core'>core</span>" if row["core"] else ""
        src_badge = f" <span class='badge b-src'>0.4.0:{escape(row['baseline_source'])}</span>"
        st_badge = f"<span class='badge b-{st}'>{st.upper()}</span>"

        if st != "error":
            metric_line = (
                f"<b>diff&gt;12: {row['diff_pct_gt12']:.4f}%</b>"
                + (
                    f" (diff&gt;{run['threshold_rgb']}: {row['diff_pct']:.4f}%)"
                    if run["threshold_rgb"] != 12
                    else ""
                )
                + f" · RGB MAE {row['rgb_mae']:.4f} · RMSE {row['rgb_rmse']:.4f} "
                f"· peak RGB {row['max_rgb']} · bbox {row['bbox'] or 'none'} "
                f"· ROI: <b>{escape(row['roi_status'])}</b>"
            )
        else:
            metric_line = f"<strong class='b-error'>{escape(row.get('error', 'Unknown error'))}</strong>"

        roi_html = ""
        if has_roi:
            r_rows = []
            for r in row["rois"]:
                cls = "" if r["passed"] else " class='roi-fail'"
                rb = "<span class='badge b-pass'>PASS</span>" if r["passed"] else "<span class='badge b-fail'>FAIL</span>"
                r_rows.append(
                    f"<tr{cls}><td>{rb}</td><td><code>{escape(r['name'])}</code></td>"
                    f"<td>{escape(r['kind'])}</td><td><code>{r['box'] or '-'}</code></td>"
                    f"<td>{escape(r['detail'])}</td></tr>"
                )
            roi_html = (
                "<table class='roi'><thead><tr><th>Status</th><th>Assertion</th><th>Kind</th>"
                "<th>Box</th><th>Details</th></tr></thead><tbody>"
                + "".join(r_rows)
                + "</tbody></table>"
            )

        figs = []
        for key, label in (
            ("baseline", f"Real 0.4.0 Baseline ({row['baseline_source']})"),
            ("actual", "0.4.1 Candidate"),
            ("diff", f"Diff Highlight (>{run['threshold_rgb']} RGB)"),
        ):
            rel = row["files"].get(key)
            body = f"<a href='{rel}'><img src='{rel}' loading='lazy' alt='{escape(label)}'></a>" if rel else "Unavailable"
            figs.append(f"<figure><figcaption>{escape(label)}</figcaption>{body}</figure>")

        parts.append(
            f"<article id='{row['size']}-{row['case']}' class='{st}' "
            f"data-q='{escape((row['case'] + ' ' + row['size'] + ' ' + row['baseline_source']).lower())}' "
            f"data-st='{st}' data-roi='{'roi-fail' if roi_fail else ('has-roi' if has_roi else 'none')}'>"
            f"<h3>{st_badge} {escape(row['case'])} · {escape(row['size'])}{core_badge}{src_badge} "
            f"<small>· {row['seconds']:.2f}s</small></h3>"
            f"<p>{metric_line}</p>"
            f"<p><code>{escape(' '.join(row['flags']))}</code></p>"
            f"{roi_html}<div class='grid'>{''.join(figs)}</div></article>"
        )

    parts.append(
        """<script>
const q=document.getElementById('q'),st=document.getElementById('st'),rf=document.getElementById('rf'),cnt=document.getElementById('cnt');
function upd(){
 let n=0,qv=q.value.trim().toLowerCase(),sv=st.value,rv=rf.value;
 for(const a of document.querySelectorAll('article')){
  const m1=!qv||a.dataset.q.includes(qv);
  const m2=!sv||a.dataset.st===sv;
  const m3=!rv||(rv==='roi-fail'?a.dataset.roi==='roi-fail':a.dataset.roi!=='none');
  a.hidden=!(m1&&m2&&m3);
  if(!a.hidden)n++;
 }
 cnt.textContent=n+' visible';
}
q.oninput=st.onchange=rf.onchange=upd;upd();
</script></body></html>"""
    )
    return "\n".join(parts)


def publish(out: Path, report: dict[str, Any]) -> None:
    for name, content in (
        ("metrics.json", json.dumps(report, ensure_ascii=False, indent=2) + "\n"),
        ("index.html", render_html(report)),
    ):
        tmp = out / f"{name}.tmp"
        tmp.write_text(content, encoding="utf-8")
        tmp.replace(out / name)


def print_summary_table(rows: list[dict[str, Any]], summary: dict[str, Any], out: Path) -> None:
    print()
    header = f"{'SIZE':<10} {'CASE':<22} {'SRC':<4} {'DIFF>12%':>9} {'MAE':>7} {'ROI_STATUS':<14} {'RESULT':<6}"
    print(header)
    print("-" * len(header))
    for r in rows:
        diff_str = f"{r['diff_pct_gt12']:.3f}%" if r["status"] != "error" else "ERR"
        mae_str = f"{r['rgb_mae']:.3f}" if r["status"] != "error" else "ERR"
        res_str = r["status"].upper()
        print(
            f"{r['size']:<10} {r['case']:<22} {r['baseline_source']:<4} "
            f"{diff_str:>9} {mae_str:>7} {r['roi_status']:<14} {res_str:<6}"
        )
        if r["status"] == "error":
            print(f"    error: {r.get('error')}")
        else:
            for roi in r.get("rois", []):
                if not roi["passed"]:
                    print(f"    [ROI FAIL] {roi['name']} ({roi['kind']}): {roi['detail']}")
    print("-" * len(header))
    print(
        f"OVERALL: {summary['pass']} pass / {summary['fail']} fail / {summary['error']} error "
        f"(total {summary['total']}; core_failed={summary['core_failed']}; "
        f"ROIs passed {summary['roi_total'] - summary['roi_failed']}/{summary['roi_total']})"
    )
    print(f"Report: {out / 'index.html'}")


def build_tasks(args: argparse.Namespace) -> list[Task]:
    sizes = split_csv(args.sizes) or split_csv([DEFAULT_SIZES])
    for sz in sizes:
        if not SIZE_RE.fullmatch(sz):
            raise ValueError(f"Invalid size {sz!r}, expected WIDTHxHEIGHT")

    case_filter = split_csv(args.cases)
    unknown = sorted(set(case_filter) - set(CASES))
    if unknown:
        raise ValueError(f"Unknown case(s): {unknown}. Use --list to inspect mapped cases.")

    baseline_index = index_golden_baselines(sizes)
    if not baseline_index:
        raise ValueError("No real 0.4.0 baseline PNGs found in the 6 approved directories.")

    selected_cases = case_filter if case_filter else list(CASES.keys())
    tasks: list[Task] = []
    for sz in sizes:
        width = int(sz.split("x")[0])
        coarse = width < 1280
        for name in selected_cases:
            entry = baseline_index.get((sz, name))
            if entry is None:
                continue
            tasks.append(Task(size=sz, name=name, baseline=entry, coarse=coarse, reduced_motion=True))

    if not tasks:
        raise ValueError("No matching (size, case) pairs had a real 0.4.0 baseline PNG.")
    return tasks


def main() -> int:
    parser = argparse.ArgumentParser(
        description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter
    )
    parser.add_argument(
        "--binary",
        type=Path,
        default=None,
        help=f"LIM fixture executable (default {DEFAULT_BINARY_PRIMARY}, fallback {DEFAULT_BINARY_FALLBACK})",
    )
    parser.add_argument(
        "--actual-dir",
        type=Path,
        default=None,
        help="Optional existing actual/<size>/<case>.png directory to verify offline without re-capturing",
    )
    parser.add_argument(
        "--out",
        type=Path,
        default=DEFAULT_OUT,
        help=f"Output directory for actual/, baseline/, diff/, metrics.json, index.html (default {DEFAULT_OUT})",
    )
    parser.add_argument(
        "--sizes",
        "--size",
        dest="sizes",
        nargs="+",
        action="extend",
        help=f"Comma-separated viewport sizes (default {DEFAULT_SIZES})",
    )
    parser.add_argument(
        "--cases",
        "--case",
        dest="cases",
        nargs="+",
        action="extend",
        help="Optional comma-separated case filter (default: all mapped cases with a real 0.4.0 baseline)",
    )
    parser.add_argument("--jobs", type=int, default=2, help="Concurrent captures (default 2)")
    parser.add_argument(
        "--threshold-rgb",
        type=int,
        default=12,
        help="Per-channel RGB diff threshold max(|dr|,|dg|,|db|) > N (default 12)",
    )
    parser.add_argument(
        "--max-diff-pct",
        type=float,
        default=3.0,
        help="Maximum allowed full-frame diff%% above threshold (default 3.0)",
    )
    parser.add_argument(
        "--fail-on-diff",
        action="store_true",
        help="Exit 1 if any core case, full-frame diff, or ROI assertion fails",
    )
    parser.add_argument(
        "--media",
        type=Path,
        default=MEDIA if MEDIA.is_file() else None,
        help="Local fixture MP4 path (defaults to repo fixture-media.mp4 when present)",
    )
    parser.add_argument("--wait-ms", type=int, default=0, help="Extra wait after LIM settles (default 0)")
    parser.add_argument("--timeout", type=float, default=30.0, help="Seconds per capture (default 30)")
    parser.add_argument(
        "--list",
        action="store_true",
        help="List all resolved (size, case) pairs, baseline sources, and flags without running",
    )
    args = parser.parse_args()

    if args.jobs < 1 or not math.isfinite(args.timeout) or args.timeout <= 0 or args.wait_ms < 0:
        parser.error("Use positive --jobs and --timeout and non-negative --wait-ms")
    if not (0 <= args.threshold_rgb <= 254):
        parser.error("--threshold-rgb must be in [0, 254]")
    if not math.isfinite(args.max_diff_pct) or args.max_diff_pct < 0:
        parser.error("--max-diff-pct must be non-negative")

    args.out = args.out.expanduser().resolve()
    if args.actual_dir:
        args.actual_dir = args.actual_dir.expanduser().resolve()
    if args.media:
        args.media = args.media.expanduser().resolve()

    try:
        tasks = build_tasks(args)
    except ValueError as exc:
        parser.error(str(exc))

    if args.list:
        for t in tasks:
            rel_base = t.baseline.path.relative_to(ROOT) if ROOT in t.baseline.path.parents else t.baseline.path
            print(f"{t.size:<10} {t.name:<22} [{t.baseline.source_tag}] {rel_base}  ::  {' '.join(t.flags)}")
        print(f"Total: {len(tasks)} comparisons across {len({t.size for t in tasks})} viewport(s)")
        return 0

    binary = resolve_binary(args.binary)
    if not args.actual_dir and (not binary.is_file() or not os.access(binary, os.X_OK)):
        print(f"ERROR: No executable LIM binary at {binary}", file=sys.stderr)
        return 2

    args.out.mkdir(parents=True, exist_ok=True)
    start = time.monotonic()

    run_info: dict[str, Any] = {
        "utc": datetime.now(timezone.utc).isoformat(),
        "approved_baseline_dirs": [
            {"tag": tag, "path": str(path)} for tag, path in APPROVED_BASELINE_DIRS
        ],
        "actual_dir": str(args.actual_dir) if args.actual_dir else None,
        "binary": str(binary) if not args.actual_dir else None,
        "media": str(args.media) if args.media else None,
        "python": sys.version.split()[0],
        "pillow": pillow_version,
        "jobs": args.jobs,
        "threshold_rgb": args.threshold_rgb,
        "max_diff_pct": args.max_diff_pct,
        "planned": len(tasks),
        "seconds": 0.0,
    }

    with tempfile.TemporaryDirectory(dir=args.out, prefix="capture-") as work:
        pinned_binary = binary
        if not args.actual_dir:
            pinned_binary = Path(work) / "miaobili-lim"
            shutil.copy2(binary, pinned_binary)
            run_info["binary_sha256"] = sha256(pinned_binary)

        print(f"Verifying {len(tasks)} cases against real 0.4.0 baselines -> {args.out}", flush=True)
        results: list[dict[str, Any] | None] = [None] * len(tasks)
        with ThreadPoolExecutor(max_workers=args.jobs) as pool:
            futures = {
                pool.submit(run_task, args, pinned_binary, task): i
                for i, task in enumerate(tasks)
            }
            for done_count, fut in enumerate(as_completed(futures), 1):
                idx = futures[fut]
                row = results[idx] = fut.result()
                msg = (
                    row.get("error")
                    or f"diff>12={row['diff_pct_gt12']:.3f}% MAE={row['rgb_mae']:.3f} ROI={row['roi_status']} [{row['status'].upper()}]"
                )
                print(
                    f"[{done_count}/{len(tasks)}] {row['size']} {row['case']} ({row['baseline_source']}) · {msg} · {row['seconds']:.2f}s",
                    flush=True,
                )
                if done_count % 5 == 0 or done_count == len(tasks):
                    completed = [r for r in results if r is not None]
                    run_info["seconds"] = round(time.monotonic() - start, 3)
                    publish(args.out, {"run": run_info, "summary": summarize(completed), "results": completed})

    final_rows = [r for r in results if r is not None]
    run_info["seconds"] = round(time.monotonic() - start, 3)
    summary = summarize(final_rows)
    publish(args.out, {"run": run_info, "summary": summary, "results": final_rows})
    print_summary_table(final_rows, summary, args.out)

    if summary["error"] > 0:
        return 2
    if args.fail_on_diff and (summary["fail"] > 0 or summary["roi_failed"] > 0 or summary["core_failed"] > 0):
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
