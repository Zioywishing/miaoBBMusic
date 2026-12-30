"""Compare calibrated, optimized CPU raster drivers without mixing samples across processes."""
import argparse
import hashlib
import json
from pathlib import Path
import platform
import random
import re
from statistics import median
import subprocess
from time import time_ns

if __package__:
    from .replay import isolated_environment
else:
    from replay import isolated_environment


def measurements(log):
    rows = {}
    view = None
    for line in log.splitlines():
        first = re.fullmatch(r"(\d+x\d+) dpr [\d.]+ host\+runtime=([\d.]+) first frame=([\d.]+) home settled=([\d.]+) ms", line)
        if first:
            view = first[1]
            for label, value in zip(("host-runtime", "first-frame", "home-settled"), first.groups()[1:]):
                rows[f"{view}/{label}"] = float(value)
        # The driver prints rounded frame summaries. Never pool run percentiles
        # or infer presentation timestamps from them.
        frame = re.fullmatch(r"(.*?)\s+n=(\d+)\s+p50=([\d.]+) p95=([\d.]+) p99=[\d.]+ max=[\d.]+ ms", line)
        if frame and view:
            label = frame[1].replace(" ", "-")
            for stat, value in zip(("p50", "p95"), frame.groups()[2:]):
                rows[f"{view}/{label}-{stat}"] = float(value)
    if len(rows) != 33:
        raise ValueError(f"incomplete perf driver output ({len(rows)} values)")
    return rows


def paired(a, b):
    if not a or len(a) != len(b):
        raise ValueError("one baseline is required for each candidate process")
    sample = dict(pairs=len(a), beta_ms=median(a), candidate_ms=median(b))
    if any(x <= 0 for x in a):
        return dict(**sample, ratio_pct=None, interval95=None, reason="below clock resolution")
    values = [(y / x - 1) * 100 for x, y in zip(a, b)]
    rng = random.Random(400)
    bootstrap = sorted(median(rng.choices(values, k=len(a))) for _ in range(5000))
    return dict(**sample, ratio_pct=median(values), interval95=[bootstrap[125], bootstrap[4874]])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path("artifacts/0.4.0-refactor"))
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--pairs", type=int, default=10)
    args = parser.parse_args()
    if args.pairs < 1:
        parser.error("pairs must be positive")
    binary = dict(beta=args.root / "base/perf-calibrated", candidate=args.root / "candidate/perf")
    dest = args.out
    dest.mkdir(parents=True)
    raw = []
    with (dest / "samples.jsonl").open("x") as output:
        for i in range(args.pairs):
            pair = {}
            for build in (["candidate", "beta"] if i % 2 else ["beta", "candidate"]):
                path = dest / f"{i:02d}-{build}.log"
                start = time_ns()
                with path.open("xb") as log:
                    subprocess.run([binary[build]], env=isolated_environment(), stdout=log,
                                   stderr=subprocess.STDOUT, timeout=90, check=True)
                data = measurements(path.read_text())
                pair[build] = data
                print(json.dumps(dict(pair=i, build=build, log=path.name, start_ns=start,
                                      end_ns=time_ns(), cpu_ms=data)), file=output, flush=True)
            raw.append(pair)
    summary = {key: paired([p["beta"][key] for p in raw], [p["candidate"][key] for p in raw])
               for key in raw[0]["beta"]}
    result = dict(platform=platform.platform(), driver="HeadlessHost CPU raster, release, fixtures",
                  candidate=subprocess.check_output(["git", "rev-parse", "HEAD"], text=True).strip(),
                  sha256={k: hashlib.sha256(v.read_bytes()).hexdigest() for k, v in binary.items()},
                  statistic="median of paired relative differences, 5000 paired bootstrap draws",
                  limits="No physical display, GPU, PSS, decoder or input timestamps. No P99 claim.",
                  summary=summary)
    (dest / "summary.json").write_text(json.dumps(result, indent=2) + "\n")
    print(len(raw), "paired runs,", len(summary), "metrics")


if __name__ == "__main__":
    main()
