#!/usr/bin/env python3
"""Compare MiaoBili's original Vue PNGs with independent LIM fixture screenshots.

Requires Python 3.10+ and Pillow. Run from the repository root, for example

    python3 apps/lim/tools/compare.py --list
    python3 apps/lim/tools/compare.py --smoke
    python3 apps/lim/tools/compare.py --sizes 1138x711,390x844 --cases home,ranking
    python3 apps/lim/tools/compare.py --jobs 2 --out artifacts/lim-migration/run-1
    python3 apps/lim/tools/compare.py --actual-dir artifacts/lim-migration/run-1/actual

Exit 0 for completed comparisons, 1 for differences with --fail-on-diff,
2 for capture, input or comparison errors. Each run writes a self-contained
index.html, metrics.json and original-resolution PNGs under its output directory.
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
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor, as_completed
from dataclasses import dataclass
from datetime import datetime, timezone
from html import escape
from pathlib import Path

from PIL import Image, ImageChops, __version__ as pillow_version


ROOT = Path(__file__).resolve().parents[3]
ARTIFACTS = ROOT / "artifacts/lim-migration"
MEDIA = ROOT / "artifacts/ui-acceptance/2026-11-01/media/fixture-media.mp4"
BINARY = ROOT / "apps/lim/target/debug/miaobili-lim"
SIZE = re.compile(r"[1-9]\d*x[1-9]\d*")
SMOKE = ["home", "search-empty", "search-results"]

# Keys are reference stems from base/pages/search/variants/player.mjs.
# Params are native Route.params, not Vue URLs. The fixture starts signed in.
VIDEO = {"videoId": "BV1FIXTURE001"}
SEEK = {**VIDEO, "startMs": 12_000}
CASES = {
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
}


def skip_reason(name):
    if name.endswith("-signed-out") or name == "login":
        return "Requires logout or QR authentication"
    if "loading" in name or name == "detail-poster":
        return "Transient loading or poster frame"
    if name.startswith("player") or name in {"detail-more", "detail-controls-hidden"}:
        return "Requires a player interaction, fullscreen, timer or panel"
    if name in {"home-covers", "search-covers", "search-return"}:
        return "Uses substituted cover responses"
    if name in {"settings-middle", "settings-playback", "settings-storage"}:
        return "Scrolled settings"
    if name in {"favorites-filled", "favorites-select", "history-played"}:
        return "Requires populated local data or selection"
    if name.startswith("search-") or name.startswith("home-") or name == "favorites-create":
        return "Requires saved settings, draft input, menu or dialog"
    return "No direct route mapping"


def compact(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":"))


def sha256(path):
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


@dataclass(frozen=True)
class Case:
    size: str
    name: str
    coarse: bool
    reduced_motion: bool

    @property
    def relative(self):
        return Path(self.size) / (self.name + ".png")

    @property
    def flags(self):
        route, params = CASES[self.name]
        flags = ["--route", route, "--params", compact(params), "--size", self.size]
        if self.coarse:
            flags.append("--coarse")
        if self.reduced_motion:
            flags.append("--reduced-motion")
        if self.name.endswith("-dark"):
            flags.append("--dark")
        return flags

    @property
    def note(self):
        if self.name == "detail":
            return "Vue was playing at about 1.6 s. The native media clock is uncontrolled."
        if CASES[self.name][0] == "detail":
            return "Vue was paused at 12 s. The native route requests 12 s but cannot force pause or hover."
        return ""


def split(values):
    return list(dict.fromkeys(s.strip() for value in values or [] for s in value.split(",")))


def plan(args):
    available = sorted(
        (p.name for p in args.reference.iterdir()
         if p.is_dir() and SIZE.fullmatch(p.name) and any(p.glob("*.png"))),
        key=lambda size: tuple(map(int, size.split("x"))), reverse=True,
    )
    sizes = split(args.sizes) or (available[:1] if args.smoke else available)
    names = split(args.cases) or (SMOKE if args.smoke else [])
    unknown = set(names).difference(CASES)
    if unknown:
        raise ValueError(f"Unmapped case(s) {sorted(unknown)}. Use --list for supported cases.")
    tasks, coverage = [], {}
    for size in sizes:
        if not SIZE.fullmatch(size):
            raise ValueError(f"Invalid size {size!r}, expected WIDTHxHEIGHT")
        folder = args.reference / size
        files = {p.stem for p in folder.glob("*.png")}
        layout = folder / "layout/home.json"
        pointer = json.loads(layout.read_text(encoding="utf-8")).get("pointer") if layout.is_file() else None
        if pointer not in {"coarse", "fine"}:
            # session.mjs captures the 1280 desktop with a mouse and smaller sizes with touch.
            pointer = "coarse" if int(size.split("x")[0]) < 1280 else "fine"
        coarse = args.coarse if args.coarse is not None else pointer == "coarse"
        selected = names or [name for name in CASES if name in files]
        if not selected:
            raise ValueError(f"No mapped reference PNGs in {folder}")
        skipped = defaultdict(list)
        for name in sorted(files.difference(CASES)):
            skipped[skip_reason(name)].append(name)
        coverage[size] = {
            "reference_pointer": pointer, "coarse": coarse, "selected": selected,
            "unmapped": dict(skipped), "filtered": sorted(files.intersection(CASES) - set(selected)),
            "absent": sorted(set(CASES) - files),
            "motion_frames": len(list((folder / "motion").rglob("*.png"))),
        }
        tasks.extend(Case(size, name, coarse, args.reduced_motion) for name in selected)
    if not tasks:
        raise ValueError(f"No <WIDTH>x<HEIGHT>/*.png references under {args.reference}")
    return tasks, coverage


def read_png(path):
    with Image.open(path) as im:
        if im.format != "PNG" or im.mode not in {"RGB", "RGBA"} or im.is_animated:
            raise ValueError(f"Expected one RGB or RGBA PNG, got {im.format} {im.mode} at {path}")
        # Preserve every sample, including RGB under transparent pixels.
        return im.convert("RGBA")


def difference(reference, actual, diff_path, changed_path):
    """Full-frame byte differences. No resampling, alignment, threshold or alpha compositing."""
    if reference.size != actual.size:
        raise ValueError(f"Image dimensions differ: {reference.size} vs {actual.size}")
    delta = ImageChops.difference(reference, actual)
    red, green, blue, alpha = delta.split()
    rgb = Image.merge("RGB", (red, green, blue))
    maximum = ImageChops.lighter(ImageChops.lighter(red, green), ImageChops.lighter(blue, alpha))
    hist = rgb.histogram()
    total = reference.width * reference.height
    changed = total - maximum.histogram()[0]
    rgb_sum = sum((i % 256) * n for i, n in enumerate(hist))
    rgb_squares = sum((i % 256) ** 2 * n for i, n in enumerate(hist))
    rgb.save(diff_path, compress_level=2)
    maximum.point([0] + [255] * 255).save(changed_path, compress_level=2)
    return {
        "pixels": total, "changed_pixels": changed, "changed_percent": changed * 100 / total,
        "alpha_changed_pixels": total - alpha.histogram()[0],
        "rgb_mae": rgb_sum / (3 * total), "rgb_rmse": math.sqrt(rgb_squares / (3 * total)),
        "max_rgba": maximum.getextrema()[1], "bbox": maximum.getbbox(),
    }


def capture(args, case, target, flags):
    if args.actual_dir:
        shutil.copyfile(args.actual_dir / case.relative, target)
        return
    env = os.environ.copy()
    # The fixture gateway runs on loopback. Its placeholder cover hostnames
    # must fail locally, just as they did during the offline Vue captures.
    env["RES_OPTIONS"] = "attempts:0 timeout:1"
    for key in ("http_proxy", "https_proxy", "all_proxy"):
        env[key] = env[key.upper()] = "http://127.0.0.1:1"
    env["no_proxy"] = env["NO_PROXY"] = "localhost,127.0.0.1,::1"
    env.pop("MIAOBB_FIXTURE_MEDIA", None)
    if args.media:
        env["MIAOBB_FIXTURE_MEDIA"] = str(args.media)
    # Each process gets a fresh data directory. No pre-existing candidate
    # can be mistaken for a screenshot after a failed or empty capture.
    with tempfile.TemporaryDirectory(dir=args.out, prefix="fixture-") as temp:
        data = Path(temp) / "data"
        data.mkdir()
        screen = Path(temp) / "screen.png"
        cmd = [str(args.binary), "--fixture", "--data-dir", str(data), "--screenshot", str(screen), *flags]
        try:
            proc = subprocess.run(cmd, cwd=ROOT, env=env, stdin=subprocess.DEVNULL, timeout=args.timeout,
                                  stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        except subprocess.TimeoutExpired:
            raise RuntimeError(f"Capture timed out after {args.timeout:g} s") from None
        if proc.returncode or not screen.is_file() or not screen.stat().st_size:
            tail = proc.stdout[-1000:].decode("utf-8", "replace").strip()
            reason = f"Exit {proc.returncode}" if proc.returncode else "No screenshot produced"
            raise RuntimeError(f"{reason}. {tail}".strip())
        screen.replace(target)


def compare(args, case):
    start = time.monotonic()
    flags = case.flags
    if args.wait_ms:
        flags.extend(["--wait-ms", str(args.wait_ms)])
    row = {"size": case.size, "name": case.name, "flags": flags, "note": case.note, "status": "error"}
    paths = {key: args.out / key / case.relative for key in ("reference", "actual", "diff", "changed")}
    try:
        for path in paths.values():
            path.parent.mkdir(parents=True, exist_ok=True)
        expected = tuple(map(int, case.size.split("x")))
        shutil.copyfile(args.reference / case.relative, paths["reference"])
        images = {}
        for key in ("reference", "actual"):
            if key == "actual":
                capture(args, case, paths[key], flags)
            row[key + "_sha256"] = sha256(paths[key])
            images[key] = im = read_png(paths[key])
            row[key + "_size"] = im.size
            if im.size != expected:
                raise ValueError(f"{key} is {im.width}x{im.height}, expected {case.size}. No resizing applied.")
        metrics = difference(images["reference"], images["actual"], paths["diff"], paths["changed"])
        row.update(metrics)
        row["status"] = "different" if metrics["changed_pixels"] else "exact"
    except (OSError, ValueError, RuntimeError, Image.DecompressionBombError) as exc:
        row["error"] = str(exc)
    row["files"] = {key: path.relative_to(args.out).as_posix() for key, path in paths.items() if path.is_file()}
    row["seconds"] = round(time.monotonic() - start, 3)
    return row


def summarize(rows):
    counts = {key: sum(row["status"] == key for row in rows) for key in ("exact", "different", "error")}
    pixels = sum(row.get("pixels", 0) for row in rows)
    changed = sum(row.get("changed_pixels", 0) for row in rows)
    return {
        **counts, "selected": len(rows), "pixels": pixels, "changed_pixels": changed,
        "changed_percent": 100 * changed / pixels if pixels else None,
    }


HTML = """<!DOCTYPE html>
<html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>MiaoBili · Fixture comparison</title>
<style>
*{box-sizing:border-box}body{margin:auto;padding:2vw;max-width:1900px;font:15px/1.5 system-ui,sans-serif;
background:#f5f6fa;color:#1f2637;overflow-wrap:anywhere}h1,h2,h3,p,figure{margin:0 0 .55rem}
header,article,details{padding:1rem;margin-bottom:1rem;background:white;border:1px solid #dce0ea;border-radius:10px}
a{color:#2a4eac}code,pre{white-space:pre-wrap}small,figcaption{color:#53607b}
nav{display:flex;gap:1rem;align-items:center;flex-wrap:wrap;margin:1rem 0}
input,select{font:inherit;padding:.35rem;border:1px solid #afb8cd;border-radius:6px}
section{display:grid;grid-template-columns:repeat(4,minmax(0,1fr));gap:10px}figcaption{margin-bottom:.4rem}
img{display:block;width:100%;height:auto;border:1px solid #e5e8f0}
.different{color:#934700}.error{color:#b21634}.exact{color:#007054}
summary{cursor:pointer;font-weight:bold}article{border-left:4px solid currentColor}
article p,article code,article section{color:#1f2637}
@media(max-width:960px){section{grid-template-columns:repeat(2,minmax(0,1fr))}}
</style><body><header><h1>MiaoBili · Fixture comparison</h1>"""


def html_row(row):
    name, size, status = row["name"], row["size"], row["status"]
    title = f'{name} · {size} · {status}'
    metrics = ""
    if status != "error":
        metrics = (
            f'<b>{row["changed_pixels"]:,} of {row["pixels"]:,} pixels changed '
            f'({row["changed_percent"]:.5f}%)</b> · RGB MAE {row["rgb_mae"]:.5f} · '
            f'RMSE {row["rgb_rmse"]:.5f} · peak RGBA {row["max_rgba"]} · '
            f'alpha changes {row["alpha_changed_pixels"]:,} · bounds {row["bbox"] or "none"}'
        )
    else:
        metrics = f'<strong class="error">{escape(row["error"])}</strong>'
    figures = []
    for key, label in (("reference", "Vue reference"), ("actual", "Candidate"),
                       ("diff", "Absolute RGB difference"), ("changed", "Changed pixels in white")):
        path = row["files"].get(key)
        content = f'<a href="{path}"><img src="{path}" loading="lazy" alt="{label}"></a>' if path else "Unavailable"
        figures.append(f'<figure><figcaption>{label}</figcaption>{content}</figure>')
    return (
        f'<article id="{size}-{name}" class="{status}" data-case="{name} {size}">'
        f'<h3>{title} <small>· {row["seconds"]:.3f} s</small></h3><p>{metrics}</p>'
        f'<p><code>{escape(" ".join(row["flags"]))}</code></p>'
        f'<p>{escape(row["note"])}</p><section>{"".join(figures)}</section></article>'
    )


def report_html(report):
    info, counts = report["run"], report["summary"]
    ratio = counts["changed_percent"]
    totals = (f'{counts["changed_pixels"]:,} of {counts["pixels"]:,} compared pixels changed ({ratio:.5f}%).'
              if ratio is not None else "No pixels compared.")
    source = "Offline comparison of supplied PNGs. Route flags are intended inputs only." if info["actual_dir"] else (
        "LIM fixture captures in fresh data directories. Each invocation uses --fixture and --screenshot.")
    parts = [
        HTML, f'<h2>{counts["selected"]} of {info["planned"]} processed · {counts["exact"]} exact · '
        f'{counts["different"]} different · {counts["error"]} errors</h2>',
        f'<p>{totals} Errors have no weight in the pixel totals. Elapsed {info["seconds"]:.2f} s.</p>',
        f'<p>{source} <a href="metrics.json">Metrics, inputs and SHA-256 hashes</a></p>',
        '<p>A change in any RGBA byte counts. MAE and RMSE cover all RGB channels on the 0–255 scale. '
        'Bounds are left, top, right, bottom with exclusive right and bottom. '
        'No alignment, cropping, scaling, color adjustment, tolerance or excluded areas. '
        'Click any preview for the full PNG.</p>',
        '<p>Motion frames are outside this comparison. Playback times can differ. '
        'Dark cases request --dark. The original dark images used a saved theme.</p></header>',
        '<details><summary>Inputs and coverage by viewport</summary>',
        f'<pre>{escape(json.dumps(info, indent=2, ensure_ascii=False))}</pre>',
    ]
    for size, coverage in report["coverage"].items():
        parts.append(f'<h3>{size} · {len(coverage["selected"])} selected · '
                     f'{coverage["motion_frames"]} motion frames excluded</h3>')
        reasons = {**coverage["unmapped"], "Filtered out": coverage["filtered"],
                   "Mapping without a reference at this size": coverage["absent"]}
        for reason, names in reasons.items():
            if names:
                parts.append(f'<p><b>{escape(reason)}</b> · {escape(", ".join(names))}</p>')
    parts.append("""</details><nav><label>Case or size <input id="query" type="search"></label>
<label>Status <select id="status"><option value="">All</option><option>different</option>
<option>error</option><option>exact</option></select></label><span id="counter"></span></nav>""")
    parts.extend(html_row(row) for row in report["results"])
    parts.append("""<script>
const query=document.getElementById("query"), statusFilter=document.getElementById("status");
function filter(){
 let shown=0;
 for(const row of document.querySelectorAll("article")){
  row.hidden=!row.dataset.case.includes(query.value.trim().toLowerCase()) ||
             !!statusFilter.value && row.className!==statusFilter.value;
  if(!row.hidden)shown++;
 }
 document.getElementById("counter").textContent=shown+" visible";
}
query.oninput=statusFilter.onchange=filter;
filter();
</script></body></html>""")
    return "\n".join(parts)


def execute(args, tasks, coverage):
    start = time.monotonic()
    if args.actual_dir:
        if not args.actual_dir.is_dir() or args.actual_dir == args.reference:
            raise ValueError("--actual-dir must be an existing directory distinct from the references")
    elif not args.binary.is_file() or not os.access(args.binary, os.X_OK):
        raise ValueError(f"No executable at {args.binary}. Supply --binary or --actual-dir.")
    if args.out.exists() and any(args.out.iterdir()):
        raise ValueError(f"Choose a fresh --out directory. {args.out} is nonempty.")
    args.out.mkdir(parents=True, exist_ok=True)
    info = {
        "utc": datetime.now(timezone.utc).isoformat(), "reference": str(args.reference),
        "actual_dir": str(args.actual_dir) if args.actual_dir else None,
        "driver_sha256": sha256(Path(__file__)), "pillow": pillow_version,
        "python": sys.version.split()[0], "jobs": args.jobs, "planned": len(tasks),
    }
    with tempfile.TemporaryDirectory(dir=args.out, prefix="capture-") as work:
        if not args.actual_dir:
            # The integration build can be replaced while a long suite is running.
            # Pin one private executable before launching the first subprocess.
            snapshot = Path(work) / "miaobili-lim"
            shutil.copy2(args.binary, snapshot)
            info.update(binary=str(args.binary), binary_sha256=sha256(snapshot),
                        binary_utc=datetime.fromtimestamp(snapshot.stat().st_mtime, timezone.utc).isoformat(),
                        media=str(args.media) if args.media else "NativeHost default",
                        media_sha256=sha256(args.media) if args.media else None,
                        timeout_seconds=args.timeout, wait_ms=args.wait_ms,
                        fixture=True, data_dir="fresh per case", resolver="attempts:0 timeout:1",
                        proxy="http://127.0.0.1:1 except loopback")
            args.binary = snapshot
        return run_suite(args, tasks, coverage, info, start)


def publish(out, report):
    # Readers can inspect partial results while the rest of the run proceeds.
    for name, data in (("metrics.json", json.dumps(report, ensure_ascii=False, indent=2) + "\n"),
                       ("index.html", report_html(report))):
        temp = out / (name + ".tmp")
        temp.write_text(data, encoding="utf-8")
        temp.replace(out / name)


def run_suite(args, tasks, coverage, info, start):
    print(f"Writing {len(tasks)} comparisons to {args.out}", flush=True)
    results = [None] * len(tasks)
    with ThreadPoolExecutor(max_workers=args.jobs) as pool:
        futures = {pool.submit(compare, args, task): i for i, task in enumerate(tasks)}
        for count, future in enumerate(as_completed(futures), 1):
            row = results[futures[future]] = future.result()
            message = row.get("error") or f'{row["changed_percent"]:.4f}% changed, MAE {row["rgb_mae"]:.4f}'
            print(f'[{count}/{len(tasks)}] {row["size"]} {row["name"]} · {message} · {row["seconds"]:.2f}s',
                  flush=True)
            if count % 5 == 0 or count == len(tasks):
                done = [r for r in results if r is not None]
                info["seconds"] = round(time.monotonic() - start, 3)
                summary = summarize(done)
                publish(args.out, {"run": info, "summary": summary, "coverage": coverage, "results": done})
    print(f'{summary["exact"]} exact, {summary["different"]} different, {summary["error"]} errors '
          f'in {info["seconds"]:.2f}s · {args.out / "index.html"}')
    if summary["error"]:
        return 2
    return int(args.fail_on_diff and summary["different"] > 0)


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--reference", "--reference-dir", "--refs", type=Path, default=ARTIFACTS / "reference",
                        help="Vue PNG root containing WIDTHxHEIGHT/CASE.png")
    source = parser.add_mutually_exclusive_group()
    source.add_argument("--binary", type=Path, default=BINARY, help="LIM executable built with fixtures")
    source.add_argument("--actual-dir", type=Path, help="Compare existing WIDTHxHEIGHT/CASE.png files offline")
    parser.add_argument("--out", "--output", type=Path, help="New or empty directory for the report")
    parser.add_argument("--media", type=Path, default=MEDIA if MEDIA.is_file() else None,
                        help="Local fixture MP4, defaults to the original Vue test video when available")
    parser.add_argument("--size", "--sizes", dest="sizes", nargs="+", action="extend",
                        help="Viewport(s), separated by commas or spaces. Default is all reference sizes.")
    parser.add_argument("--case", "--cases", dest="cases", nargs="+", action="extend",
                        help="PNG stem(s), separated by commas or spaces. Default is all mapped images.")
    parser.add_argument("--smoke", action="store_true",
                        help="Default to home, search-empty and search-results at the largest viewport")
    parser.add_argument("--list", action="store_true", help="Show planned routes without running or writing files")
    pointer = parser.add_mutually_exclusive_group()
    pointer.add_argument("--coarse", dest="coarse", action="store_true", default=None, help="Force touch")
    pointer.add_argument("--fine", dest="coarse", action="store_false", help="Force mouse")
    parser.add_argument("--reduced-motion", action="store_true", help="Request reduced motion from LIM")
    parser.add_argument("--wait-ms", type=int, default=0, help="Extra wait after LIM settles (default 0)")
    parser.add_argument("--jobs", type=int, default=1, help="Concurrent captures (default 1)")
    parser.add_argument("--timeout", type=float, default=30, help="Seconds per capture (default 30)")
    parser.add_argument("--fail-on-diff", action="store_true", help="Exit 1 on any changed pixel")
    args = parser.parse_args()
    if args.jobs < 1 or not math.isfinite(args.timeout) or args.timeout <= 0 or args.wait_ms < 0:
        parser.error("Use positive --jobs and --timeout and non-negative --wait-ms")
    if not args.out:
        args.out = ARTIFACTS / "compare" / datetime.now().strftime("%Y%m%d-%H%M%S-%f")
    for key in ("reference", "out", "binary", "actual_dir", "media"):
        path = getattr(args, key)
        if path:
            setattr(args, key, path.expanduser().resolve())
    try:
        tasks, coverage = plan(args)
        if args.list:
            for case in tasks:
                print(case.relative, *case.flags)
            print(f"{len(tasks)} comparisons at {len(coverage)} viewport(s)")
            return 0
        return execute(args, tasks, coverage)
    except (OSError, ValueError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    raise SystemExit(main())
