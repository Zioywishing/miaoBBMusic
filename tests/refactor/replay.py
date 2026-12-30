"""Replay the frozen beta CLI inputs. All RGBA differences remain failures."""
import argparse
from concurrent.futures import ThreadPoolExecutor
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess

from PIL import Image, ImageChops


def isolated_environment():
    env = os.environ.copy()
    env["RES_OPTIONS"] = "attempts:0 timeout:1"
    for key in ("http_proxy", "https_proxy", "all_proxy"):
        env[key] = env[key.upper()] = "http://127.0.0.1:1"
    env["NO_PROXY"] = env["no_proxy"] = "localhost,127.0.0.1,::1"
    env.pop("MIAOBB_FIXTURE_MEDIA", None)
    return env


def compare(expected, actual):
    if actual.size != expected.size:
        raise ValueError("viewport changed")
    channels = ImageChops.difference(actual, expected).split()
    changed = channels[0]
    for channel in channels[1:]:
        changed = ImageChops.lighter(changed, channel)
    return actual.width * actual.height - changed.histogram()[0], changed.getbbox()


def capture(case, root, data, source):
    size, name, flags = case["size"], case["name"], case["input"]
    if not re.fullmatch(r"\d+x\d+", size) or not re.fullmatch(r"[\w-]+", name):
        raise ValueError("invalid case")
    w, h = map(int, size.split("x"))
    options = ["--size", size] + (["--coarse"] if w <= 750 else []) + ["--reduced-motion"]
    if name.endswith("-dark"):
        options.append("--dark")
    if flags[::2][:2] != ["--route", "--params"] or flags[4:] != options:
        raise ValueError(f"unexpected flags in {name}")
    relative = Path(size, name + ".png")
    with Image.open(root / "base/png" / relative) as image:
        original = image.convert("RGBA")
    if original.size != (w, h) or sha256(original.tobytes()).hexdigest() != case["rgba"]:
        raise ValueError(f"frozen reference changed for {relative}")
    folder = data / "db" / size / name
    folder.mkdir(parents=True)
    out = data / "png" / relative
    out.parent.mkdir(parents=True, exist_ok=True)
    cmd = [source, "--fixture", "--data-dir", folder, "--screenshot", out, "--wait-ms", "120", *flags]
    with (folder / "output.log").open("xb") as log:
        subprocess.run(cmd, env=isolated_environment(), stdout=log, stderr=subprocess.STDOUT,
                       check=True, timeout=60)
    with Image.open(out) as image:
        actual = image.convert("RGBA")
    count, bounds = compare(original, actual)
    return dict(size=size, name=name, input=flags, pixels=count, bbox=bounds,
                rgba=sha256(actual.tobytes()).hexdigest())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=Path("artifacts/0.4.0-refactor"))
    parser.add_argument("--run", default="candidate")
    parser.add_argument("--baseline-repeat", action="store_true")
    args = parser.parse_args()
    root = args.root.resolve()
    data = (root / args.run).resolve()
    if data.parent != root or data == root / "base":
        parser.error("a new run directory inside --root is required")
    data.mkdir(exist_ok=True)
    source = (root / "base" if args.baseline_repeat else data) / "miaobili-lim"
    cases = [json.loads(line) for line in (root / "base/pixels.jsonl").read_text().splitlines()]
    if len(cases) != 110 or len({(x["size"], x["name"]) for x in cases}) != 110:
        parser.error("expected the 110 distinct frozen beta cases")
    changed = 0
    with (data / "pixels.jsonl").open("x") as out, ThreadPoolExecutor(2) as pool:
        for result in pool.map(lambda item: capture(item, root, data, source), cases):
            print(json.dumps(result, ensure_ascii=False), file=out, flush=True)
            if result["pixels"]:
                changed += 1
                print(result["name"], result["size"], result["pixels"], result["bbox"], flush=True)
    print(f"{len(cases)} cases, {changed} differences")
    return int(changed > 0)


if __name__ == "__main__":
    raise SystemExit(main())
