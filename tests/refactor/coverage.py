#!/usr/bin/env python3
"""Trace beta inventory and flows against local reports (Python 3.11+, Pillow, Git).

Run from the repository root. No builds, device access, or inventory regeneration.
For a final clean commit run --begin BEFORE collecting fresh reports, then rerun
with the same --out, --reports and optionally --compat compat-XXX. Without that
boundary an exact positive observation stays "observed", never "pass".
Only --strict makes outstanding gaps exit nonzero. Run inventory.py separately.
"""
from __future__ import annotations

import argparse
import collections
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import time
from zipfile import BadZipFile

if __package__:
    from . import compat
else:
    import compat

ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "artifacts/0.4.0-refactor"
BASE = "d79254e09c6fc372483a9ad7da3a8c3c9cc629d5"
TREE = "c733564109bc3b058429268959667eb0a108e4b9"
INVENTORY = "0a15890ca5ad378e3036b7a5623ab310ca10a2aea74ad71b7d770201eba8a4f9"
TABLET = ("navigation home-refresh search-ime following watch gallery accept community "
          "links gestures modes lifecycle fallback prism vocals vocals-drag ime").split()
SCENARIOS = {
    "P01": "relation-cloud-part", "P02": "resume-explicit-zero-timeout",
    "P03": "cdn-live-reconnect", "S01": "optimistic-offline-rollback",
    "S02": "message-reply-cancel-late", "S03": "resize-gallery-nested",
    "V01": "cover-reversal-handoff", "M01": "stale-controller",
    "M02": "signature-version-recovery", "D01": "beta-candidate-beta",
}
BUSINESS = """boot login feed tile-menu search following groups inbox discussion watch
local-favorites cloud-favorites activity downloads settings quality blocklist backup update
queue end-and-practice progress subtitles lyrics danmaku live audio-scenes gestures
keyboard-ime android desktop network platform""".split()
BRANCHES = "success missing failure cancel repeated leave late".split()
KEY = r"[A-Za-z][\w-]*(?:\.[\w-]+)+"
Counter = collections.Counter


def index():
    return collections.defaultdict(list)


def require(ok, message):
    if not ok:
        raise ValueError(message)


def git(*args, **kw):
    return subprocess.check_output(["git", "--no-optional-locks", *args], cwd=ROOT, **kw)


def identity():
    return dict(head=git("rev-parse", "HEAD").decode().strip(),
                clean=not git("status", "--porcelain", "--untracked-files=normal"))


def tree(rev):
    return {path: (meta.split()[0], meta.split()[-1]) for line in
            git("ls-tree", "-r", rev).decode().splitlines()
            for meta, path in [line.split("\t", 1)]}


def digest(path):
    with path.open("rb") as src:
        return hashlib.file_digest(src, "sha256").hexdigest()


def beta_sources(files):
    ids = {p: oid for p, (_, oid) in files.items() if p.endswith((".ts", ".rs", ".java"))
           and not p.startswith("lim/")}
    data = io.BytesIO(git("cat-file", "--batch", input=("\n".join(ids.values()) + "\n").encode()))
    result = {}
    for p, oid in ids.items():
        h, t, size = data.readline().decode().split()
        require(h == oid and t == "blob", "beta source mismatch")
        result[p] = data.read(int(size)).decode()
        require(data.read(1) == b"\n", "truncated beta source")
    return result


def jsonl(path):
    if path.is_file():
        with path.open(encoding="utf-8") as f:
            for line in f:
                yield json.loads(line)


def save(path, rows):
    require(not path.is_symlink() and
            (not path.exists() or path.is_file() and path.stat().st_nlink == 1),
            "unsafe report destination")
    with path.open("w", encoding="utf-8") as f:
        for row in rows:
            print(json.dumps(row, ensure_ascii=False, sort_keys=True), file=f)


def read(path):
    return path.read_text(errors="replace") if path.is_file() else ""


def rust_cases(log):
    """Accept only complete libtest suites. A test list or an empty filter is no run."""
    cases = {}
    batch = []
    count = None
    for n, line in enumerate(log.splitlines(), 1):
        if m := re.fullmatch(r"running (\d+) tests?", line):
            require(count is None, "incomplete Rust suite")
            count, batch = int(m[1]), []
        elif count is not None and (m := re.fullmatch(r"test (\S+) \.\.\. (ok|ignored|FAILED)(?:, .*)?", line)):
            batch.append((m[1], m[2], n))
        elif count is not None and line.startswith("test result:"):
            m = re.match(r"test result: ok\. (\d+) passed; (\d+) failed; (\d+) ignored;", line)
            require(m and int(m[2]) == 0 and len(batch) == count == int(m[1]) + int(m[3])
                    and sum(s == "ok" for _, s, _ in batch) == int(m[1]), "invalid Rust result")
            for name, status, number in batch:
                require(name not in cases, "ambiguous Rust case")
                cases[name] = (status, number)
            count = None
    require(count is None and any(v[0] == "ok" for v in cases.values()), "empty or truncated Rust log")
    return cases


def bun_cases(log):
    cases = {}
    path = None
    total = []
    for n, line in enumerate(log.splitlines(), 1):
        if m := re.fullmatch(r"(app/[\w./-]+\.test\.ts):", line):
            path = m[1]
        elif m := re.fullmatch(r"\(pass\) (.+?)(?: \[[\d.]+m?s\])?", line):
            require(path and (path, m[1]) not in cases, "ambiguous Bun case")
            cases[path, m[1]] = n
        elif m := re.fullmatch(r"\s*(\d+) pass", line):
            total.append(int(m[1]))
    require(cases and total == [len(cases)] and re.search(r"(?m)^\s*0 fail$", log)
            and re.search(rf"(?m)^Ran {len(cases)} tests? across \d+ files?\.", log)
            and not re.search(r"(?m)^\((fail|skip|todo)\)", log), "empty, skipped or incomplete Bun log")
    return cases


def test_block(source, line, ts):
    """Restrict automatic equivalence to exact same source blocks and case names."""
    lines = source.splitlines()
    start = line - 1
    if ts:
        m = re.match(r"""(\s*)(?:it|test)\(\s*['"]([^'"]+)['"]""", lines[start])
        end = "});"
    else:
        while start < len(lines) and lines[start].lstrip().startswith("#["):
            start += 1
        m = re.match(r"(\s*)(?:async )?fn (\w+)\(", lines[start]) if start < len(lines) else None
        end = "}"
    if m:
        for i in range(start + 1, len(lines)):
            if lines[i] == m[1] + end:
                return m[2], "\n".join(lines[start:i + 1])
    return None


def find_case(path, name, cases, ts):
    if ts:
        matches = [k for k in cases if k[0] == path and k[1].split(" > ")[-1] == name]
    else:
        matches = [k for k in cases if k.split("::")[-1] == name]
    return matches[0] if len(matches) == 1 else None


def pixels(root):
    from PIL import Image

    found = {}
    for n, r in enumerate(jsonl(root / "pixels.jsonl"), 1):
        size, name = r["size"], r["name"]
        require(re.fullmatch(r"\d+x\d+", size) and re.fullmatch(r"[\w-]+", name)
                and (size, name) not in found, "duplicate or invalid image")
        png = root / "png" / size / (name + ".png")
        require(png.resolve().is_relative_to(root.resolve()), "image outside report")
        with Image.open(png) as im:
            sha = hashlib.sha256(im.convert("RGBA").tobytes()).hexdigest()
            require(size == "%dx%d" % im.size and sha == r["rgba"], "image digest mismatch")
        found[size, name] = r, n
    return found


def compare_pixels(ref, new):
    if not ref or not new:
        return "missing"
    a, b = ref[0], new[0]
    if not a["input"] or a["input"] != b["input"]:
        return "input-mismatch"
    if any(type(x.get("pixels")) is not int or x["pixels"] != 0 or x["bbox"] is not None
           for x in (a, b)) or a["rgba"] != b["rgba"]:
        return "different"
    return "equal"


def verify_plugin_stores(root, trial, frames):
    """Verify both generations directly from the archives and captured data directories."""
    old = compat.plugin_fixture(root, 2)[1]
    new = compat.plugin_fixture(root, 3)[1]
    for name in compat.PACKAGES:
        negative = frames[f"control-{name}/{name}"]
        require(negative != frames[f"reference/{name}"] and
                frames[f"candidate-control-{name}/{name}"] == negative, "MBX3 control mismatch")
    expected = {"seed": old, "reference": old, "legacy-beta": old,
                "candidate": old | new, "rollback": old | new,
                "legacy-candidate": old | new, "legacy-rollback": old | new}
    for name in compat.PACKAGES:
        expected["control-" + name] = compat.plugin_fixture(root, 2, name)[1]
        expected["candidate-control-" + name] = old | compat.plugin_fixture(root, 3, name)[1]
    for stage, files in expected.items():
        actual = {k: v for k, v in compat.protected_files(trial / stage / "data").items()
                  if k.startswith("mbx")}
        require(actual == files, "MBX store mismatch in " + stage)


def trace(folder):
    """Keep event order, multiplicity, locations and raw file hashes. Never include payloads."""
    hits, inputs, logs = index(), index(), {}
    for p in sorted(folder.rglob("events.jsonl")):
        name = p.relative_to(folder).as_posix()
        if not re.fullmatch(r"[\w/-]+/events\.jsonl", name) or not p.resolve().is_relative_to(folder):
            continue
        logs[name] = digest(p)
        for n, event in enumerate(jsonl(p), 1):
            if event.get("kind") == "input":
                key = event.get("action")
                if not isinstance(key, str) or not re.fullmatch(r"[\w.-]+", key):
                    key = "(unnamed)"
                inputs[key].append([name, n])
            targets = (event.get("state") or {}).get("targets", [])
            for i, target in enumerate(targets):
                if target and isinstance(target[0], str) and re.fullmatch(r"[\w.-]+", target[0]):
                    hits[target[0]].append([name, n, i])
    return hits, inputs, logs


def production(path):
    return (path.startswith(("app/", "src/", "shells/", "extensions/"))
            and not re.search(r"(?:/tests/|/tests\.rs|\.test\.ts|/demo_tests\.rs)", path))


def static_scan(sources, names=()):
    """Syntactic leads, deliberately kept separate from runtime consumers."""
    producers, consumers, tests, sites, refs = index(), index(), index(), {}, index()
    handlers = {"dispatch", "mutate", "media_action", "watch_action", "extension_action",
                "audio_scene", "dispatch_inner", "Tracks::option", "practice_action"}
    fields = set(names)
    for path, src in sources.items():
        if not production(path) and not path.endswith((".rs", ".test.ts")):
            continue
        handler = None
        test_indent = None
        body = []
        for n, line in enumerate(src.splitlines(), 1):
            loc = f"{path}:{n}"
            body.append("")
            if line.strip().startswith(("//", "/*")):
                continue
            if m := re.match(r"^(\s*)#\[cfg\(test\)\]", line):
                test_indent = m[1]
            in_test = not production(path) or test_indent is not None
            if test_indent is not None and (line == test_indent + "}" or
                                             line.startswith(test_indent) and line.endswith(";")
                                             and line.lstrip() == line[len(test_indent):]):
                test_indent = None
            for k in re.findall(r"""["']([\w.-]+)["']""", line):
                if k not in fields and not re.fullmatch(KEY, k):
                    continue
                (tests if in_test else refs)[k].append(loc)
            if in_test:
                continue
            body[-1] = line
            if path.endswith(".ts"):
                for key in re.findall(rf"""(?:case\s+|(?:method|key)\s*===\s*)['"]({KEY})['"]""", line):
                    consumers[key].append(loc)
                if path == "app/features/plugins/management.ts":
                    for key in re.findall(r"""method\s*===\s*['"](\w+)['"]""", line):
                        consumers["extension." + key].append(loc)
            if m := re.search(r"\bfn (\w+)\(", line):
                handler = m[1]
                if handler == "handle" and path in ("src/queue/drawer.rs", "src/tracks/controls.rs"):
                    handler = ("Queue" if "queue" in path else "Tracks") + "::handle"
                if handler == "option" and path == "src/tracks/controls.rs":
                    handler = "Tracks::option"
                if handler in handlers or handler.endswith("::handle"):
                    sites[loc] = handler
            if handler in handlers or handler and handler.endswith("::handle"):
                head = line.split("=>")[0]
                if "=>" in line or "key ==" in line or "method ==" in line or head.lstrip().startswith("|"):
                    for k in re.findall(rf'"({KEY})"', head):
                        consumers[k].append(loc)
                if handler == "extension_action":
                    for arm in re.findall(r'(?:^\s*|method == |matches!\(method, )((?:"\w+"(?: \| )?)+)', head):
                        for k in re.findall(r'"(\w+)"', arm):
                            consumers["extension." + k].append(loc)
            if path == "src/app/shortcuts.rs" and handler in ("shortcut_binding", "key_binding") and "=>" in line:
                sites[loc] = "shortcut"
            if "format!(" in line and re.search(r'"\w+\.[^"]*\{', line):
                sites[loc] = "formatted"
            if re.search(r"\b(?:register\w*|menuAction|player\.action)\(", line) and ("extension" in path or "plugin" in path):
                sites[loc] = "registration"
            if re.search(r"\b(?:PlatformEvent|PlatformCommand)::\w+", line):
                sites[loc] = "platform"
            if "menu" in path and re.search(r"Button::|Action::|\brun\(", line):
                sites[loc] = "menu"
            if re.search(r"\b(?:run|Action::Run)\(\s*[a-zA-Z_]", line):
                sites[loc] = "dynamic-argument"
        if path.endswith(".rs"):
            body = "\n".join(body)
            for m in re.finditer(rf'\b(?:Action::Run|run|Player|row_action|confirm|handle)\(\s*"({KEY})"', body):
                prefix = body[body.rfind("\n", 0, m.start()) + 1:m.start()]
                if not re.search(r"matches!|if let|^\s*let\s*$", prefix):
                    producers[m[1]].append(f"{path}:{1 + body.count(chr(10), 0, m.start())}")
            for m in re.finditer(r'\b(?:Action::Run|run)\(\s*\n\s*[^"\s]', body):
                sites[f"{path}:{1 + body.count(chr(10), 0, m.start())}"] = "dynamic-argument"
    return producers, consumers, tests, sites, refs


def classify(produced, consumed, test, hits, inputs):
    if not produced and not consumed:
        return "test-only-reference" if test and not hits and not inputs else "unresolved"
    if not consumed:
        return "producer-only"
    if not produced:
        return "consumer-only"
    return "input-recorded" if inputs else "visible-only" if hits else "untriggered"


def tablet_result(name, code, log):
    if code != 0 or re.search(r"Traceback|AssertionError|LIM IME FAIL|^FAIL\b", log, re.M):
        return "fail", []
    tests = re.findall(r"^PASS ([\w.-]+)\s*$", log, re.M)
    if name == "ime":
        tests = ["ime-96"] if "LIM IME PASS 96 checks" in log else []
    return ("observed" if tests else "unverified"), tests


def apk_variant(log):
    variants = re.findall(r"(?m)^> Task :app:assemble(Fixtures|Beta|Release)\b", log)
    if (len(variants) == 1 and "BUILD SUCCESSFUL" in log and "BUILD FAILED" not in log
            and "build-android.sh" in log and re.search(r"Finished .+ profile", log)):
        return variants[0].lower()


def status(positive, bound):
    return ("pass" if bound else "observed") if positive else "unverified"


def eligible(stamp, current, variant, paths):
    return bool(stamp and current["clean"] and current["head"] != BASE and
                stamp.get("candidate") == current["head"] and stamp.get("reports") == variant and
                stamp.get("base") == BASE and variant == "candidate" and paths and
                all(p.is_file() and p.stat().st_mtime_ns >= stamp["since"] and
                    p.resolve().is_relative_to(OUT) for p in paths))


FROZEN_REPORTS = ("check.log", "decoder.log", "plugins.log", "pixels.jsonl")


def paired_eligible(stamp, current, variant, paths):
    # Beta was captured before the refactor. Check its exact content against the
    # pre-run record, and apply the freshness window to every new artifact.
    fresh = []
    for path in paths:
        if path.parent == OUT / "base":
            if (path.name not in FROZEN_REPORTS or not path.is_file() or path.is_symlink()
                    or path.resolve().parent != OUT / "base"
                    or (stamp or {}).get("frozen", {}).get(path.name) != digest(path)):
                return False
        elif path.resolve().is_relative_to(OUT / "base"):
            return False
        else:
            fresh.append(path)
    return eligible(stamp, current, variant, fresh)


def route_of(record):
    args = record["input"]
    return args[args.index("--route") + 1]


def test_evidence(row, source, target, baseline, current):
    path, line = row["source"], row["line"]
    ts = row["id"].startswith("ts-test:")
    spec = test_block(source, line, ts)
    if not spec:
        return None, "unresolved declaration"
    name, block = spec
    if target.count(block) != 1 or "\n" + block + "\n" not in "\n" + target + "\n":
        return None, "changed or missing test body, review replacement assertions"
    if not ts:
        before = target[:target.index(block)]
        if not re.search(r"(?m)^\s*#\[(?:tokio::)?test(?:\(.*\))?\]\s*(?:#\[.*\]\s*)*\Z", before):
            return None, "Rust test attribute no longer present"
    key = find_case(path, name, baseline, ts)
    if key is None or key != find_case(path, name, current, ts):
        return None, "absent or ambiguous runtime name"
    if ts:
        return (key[1], baseline[key], current[key], block), "same Bun case and body"
    if baseline[key][0] != "ok" or current[key][0] != "ok":
        return None, "ignored or not executed"
    return (key, baseline[key][1], current[key][1], block), "same libtest case and body"


class Report:
    def __init__(self, dest, variant, compat, current):
        self.out, self.variant, self.compat = dest, variant, compat
        self.new, self.old = OUT / variant, OUT / "base"
        self.current = current
        self.stamp = json.loads(read(dest / "coverage-start.json") or "null")
        self.version = dict(base=BASE, candidate=current["head"] if current["clean"] and
                            current["head"] != BASE else None, reports=variant)
        self.errors, self.flows, self.mapping = [], {}, {}
        self.proofs, self.reports = index(), {}
        self.files, self.head = tree(BASE), tree(current["head"])
        self.base = beta_sources(self.files)
        self.rows = list(jsonl(OUT / "base.jsonl"))
        require(len(self.rows) == len({r["id"] for r in self.rows}) == 1933, "wrong inventory")
        self.tracked = {p for p in self.head if (ROOT / p).is_file()}
        # Include untracked application files as leads only. Never use them as accepted targets.
        leads = git("ls-files", "--others", "--exclude-standard", "--", "app", "src",
                    "extensions", "shells").decode().splitlines()
        self.sources = {p: read(ROOT / p) for p in sorted(self.tracked.union(leads))
                        if p.endswith((".ts", ".rs", ".java")) and not p.startswith("lim/")
                        and not (ROOT / p).is_symlink()}
        fields = [r["id"].split(":", 1)[1] for r in self.rows
                  if r["id"].startswith(("route:", "setting:"))]
        self.baseline_scan = static_scan(self.base, fields)
        self.new_scan = static_scan(self.sources, fields)
        self.beta_hits, self.beta_inputs, self.beta_traces = trace(self.old)
        self.hits, self.inputs, self.traces = trace(self.new)
        self.rpcs = index()
        self.tagged = index()
        self.modified = set(git("diff", "--name-only", "--no-ext-diff", "HEAD").decode().splitlines())

    def register(self, path):
        require(path.resolve().is_relative_to(OUT), "external evidence")
        rel = path.relative_to(OUT).as_posix()
        if path.is_file() and rel not in self.reports:
            self.reports[rel] = digest(path)
        return rel

    def flow(self, uid, reason, result="unverified", **data):
        require(uid not in self.flows, "duplicate flow")
        self.flows[uid] = dict(self.version, id=uid, reason=reason, status=result, **data)

    def collect(self, label, fn, *args):
        try:
            return fn(*args)
        except (OSError, ValueError, KeyError, IndexError, TypeError, BadZipFile) as e:
            self.errors.append(label + "/" + type(e).__name__)
            return {}

    def bound(self, *paths):
        return paired_eligible(self.stamp, self.current, self.variant, paths)

    def proof(self, row, label, tests, reason, detail, paths=(), positive=True):
        raw = [self.register(path) for path in paths if path.is_file()]
        positive = positive and bool(row["targets"]) and bool(tests)
        bound = self.bound(*paths) if paths else bool(self.version["candidate"])
        file = "coverage-" + label + ".jsonl"
        proofs = self.proofs[file]
        row.update(tests=tests, reason=reason, evidence=[file], evidenceLine=len(proofs) + 1,
                   status=status(positive, bound))
        proofs.append(dict(self.version, id=row["id"], tests=tests, checks=detail,
                           raw={r: self.reports[r] for r in raw}))

    def load_tests(self):
        self.suites = {}
        for name in ["check", "decoder", "plugins", "live", "bun"]:
            filename = ("check" if name == "bun" else name) + ".log"
            parser = bun_cases if name == "bun" else rust_cases
            pair = []
            for root in (self.old, self.new):
                path = root / filename
                rel = self.register(path)
                suite = self.collect(rel + "/" + name, parser, read(path)) if path.is_file() else {}
                pair.append(suite)
            old, new = pair
            self.suites[name] = pair
            wanted = {k for k in old if name == "bun" or old[k][0] == "ok"}
            passed = {k for k in new if name == "bun" or new[k][0] == "ok"}
            if name == "live":
                ignored = {k for k, (s, _) in self.suites["check"][0].items() if s == "ignored"}
                local = set(self.suites["decoder"][0]) | set(self.suites["plugins"][0])
                require(len(ignored) == 33 and len(local) == 12 and local <= ignored,
                        "ignored beta groups changed")
                wanted = ignored - local
            for case in sorted(passed):
                title = case[1] if name == "bun" else case
                for tag in re.findall(r"\b(?:B\d\d|[PSVMD]0[1-3])\b", title):
                    self.tagged[tag].append(dict(test=title, log=filename,
                                                 line=new[case] if name == "bun" else new[case][1]))
            complete = bool(wanted and wanted <= passed)
            if name == "live":
                # A name and an exit status cannot rule out a no-network early return.
                complete = False
            if name in ("plugins", "decoder"):
                complete &= len(wanted) == (5 if name == "plugins" else 7)
            self.flow("tests/" + name, "named cases in complete suites, not build acceptance",
                      status(complete, self.bound(self.new / filename)), expected=len(wanted),
                      executed=len(passed), missing=sorted(wanted - passed), report=filename)
        listed = []
        for root in (self.old, self.new):
            log = root / "ignored.log"
            self.register(log)
            listed.append(re.findall(r"(?m)^(\w+(?:::\w+)*): test$", read(log)))
        require(len(listed[0]) == 33 and set(listed[0]) == ignored, "wrong beta ignored list")
        expected = ignored | {"extension_panel::tests::independent_drawer_panel"}
        valid = len(listed[1]) == len(expected) and set(listed[1]) == expected
        self.flow("tests/ignored-list", "declarations only, execution checked separately",
                  status(valid, self.bound(self.new / "ignored.log")), missing=sorted(expected - set(listed[1])),
                  added=sorted(set(listed[1]) - ignored))

    def map_test(self, row, item):
        path, line = item["source"], item["line"]
        ts = row["id"].startswith("ts-test:")
        spec = test_block(self.base[path], line, ts)
        if not spec:
            return
        name = row["declaration"] = spec[0]
        suite = "bun" if ts else "check"
        if not ts:
            beta = self.suites["check"][0]
            original = find_case(path, name, beta, False)
            if original and beta[original][0] == "ignored":
                suite = next((s for s in ("decoder", "plugins") if original in self.suites[s][0]), "live")
                if suite == "live":
                    row.update(reason="real service requires review of actual requests and assertions",
                               group=suite, runtime=self.suites[suite][1].get(original))
                    return
        row["group"] = suite
        record = find_case(path, name, self.suites[suite][1], ts)
        if record is not None:
            row["runtime"] = dict(name=record, result=self.suites[suite][1][record])
        result, row["reason"] = test_evidence(item, self.base[path], self.sources.get(path, ""),
                                              *self.suites[suite])
        if not result:
            return
        key, a, b, body = result
        log = ("check" if suite == "bun" else suite) + ".log"
        self.proof(row, suite, [key], row["reason"],
                   dict(source=path, block=hashlib.sha256(body.encode()).hexdigest(),
                        betaLine=a, candidateLine=b), [self.old / log, self.new / log])
        # A literal direct call plus a checked result is a narrow host contract witness.
        # Do not extrapolate from a canonical name to any aliases.
        if path.startswith("src/host/tests/") and not re.search(r"\breturn\b", body):
            for method in set(re.findall(rf'\.dispatch\(\s*"({KEY})"', body)):
                call = re.search(r'\.dispatch\(\s*"' + re.escape(method) +
                                 r'"[^;]*?\.await\s*\.unwrap\(\)\s*;', body)
                if call and re.search(r"\bassert(?:_eq|_ne)?!", body[call.end():]):
                    self.rpcs[method].append(row["id"])

    def load_images(self):
        self.screens = index()
        ref = pixels(self.old)
        require(len(ref) == 110, "incomplete beta pixels")
        new = self.collect("pixels", pixels, self.new)
        for size, name in sorted(ref.keys() | new.keys()):
            a, b = ref.get((size, name)), new.get((size, name))
            verdict = compare_pixels(a, b)
            record = (a or b)[0]
            uid = f"pixels/{size}/{name}"
            path = self.new / "png" / size / (name + ".png")
            ok = verdict == "equal"
            result = status(ok, self.bound(path, self.new / "pixels.jsonl", self.new / "miaobili-lim"))
            if verdict in ("different", "input-mismatch"):
                result = "fail"
            self.flow(uid, verdict, result, route=route_of(record), betaLine=a and a[1],
                      candidateLine=b and b[1], pixels=b and b[0]["pixels"],
                      betaRGBA=a and a[0]["rgba"], candidateRGBA=b and b[0]["rgba"])
            self.screens[name].append(uid)
        for folder in (self.old, self.new):
            self.register(folder / "pixels.jsonl")
            self.register(folder / "miaobili-lim")

    def map_image(self, row, name):
        cases = self.screens[name]
        checks = [self.flows[k] for k in cases]
        files = [self.new / k.replace("pixels/", "png/") for k in cases]
        files = [p.with_suffix(".png") for p in files]
        ok = len(checks) >= 2 and all(c["reason"] == "equal" for c in checks)
        sources = [self.old / "pixels.jsonl", self.new / "pixels.jsonl",
                   self.new / "miaobili-lim", *files]
        self.proof(row, "pixels", cases, "all frozen sizes, CLI flags and actual RGBA",
                   checks, sources, ok)
        if any(c["status"] == "fail" for c in checks):
            row.update(status="fail", reason="image input or RGBA differs")

    def map_static(self, row, kind, key, item):
        path = item["source"]
        if kind == "file":
            p = ROOT / path
            if (path in self.tracked and self.files[path] == self.head[path] and
                    not p.is_symlink() and path not in self.modified
                    and bool(p.stat().st_mode & 0o111) == (self.files[path][0] == "100755")):
                self.proof(row, "identity", ["git/blob-mode/" + path], "identical Git blob and mode",
                           dict(path=path, mode=self.head[path][0], blob=item["blob"]))
            else:
                row["reason"] = "file changed or removed, review replacement"
        elif kind == "rpc":
            arm = self.base[path].splitlines()[item["line"] - 1].split("=>")[0]
            names = re.findall(r'"([^"]+)"', arm)
            calls = self.baseline_scan[4].get(key, [])
            row.update(decision="native", aliases=names, role="alias" if key != names[0] else
                       "application-reference" if any(not s.startswith("src/host/") for s in calls)
                       else "native-or-unresolved", directTests=sorted(self.rpcs[key]))
            row["reason"] = "host dispatch references only, contract review required"
            if not re.search(r'(?m)^            (?:"[^"]+" \| )*"' + re.escape(key) +
                             r'"(?: \| "[^"]+")* =>', self.sources.get(path, "")):
                row.update(reason="host arm missing or changed, review required", targets=[])
        elif kind == "route":
            row.update(decision="split", pixels=[k for k, f in self.flows.items()
                       if k.startswith("pixels/") and f["route"] == key],
                       reason="CLI frames alone cannot verify entry, return and error behavior")
            if "app/router/routes.ts" in self.tracked:
                row["targets"].append("app/router/routes.ts")
        elif kind == "run":
            row.update(flow="action/" + key, reason="trace does not prove final consumer or side effects")
        elif kind == "setting":
            row.update(flow="B15/" + key, reason="requires key-specific normalization and restart matrix")
            if key in self.settings:
                case, details = self.settings[key]
                row["targets"].append(details["source"])
                self.proof(row, "settings", [case, *details["linked"]],
                           "paired NativeHost dispatch, persisted SQLite and fresh host; UI tracked separately",
                           details, [self.new / "settings-beta.log", self.new / "check.log"])
        elif kind == "package":
            row.update(reason="needs package, SDK rebuild, import and runtime checks")
        elif kind == "variant":
            row.update(reason="enum declaration does not prove branch execution")
        if kind in ("rpc", "setting", "run", "route"):
            row["references"] = self.new_scan[4].get(key, [])
            if kind == "run":
                locations = self.new_scan[0][key] + self.new_scan[1][key]
                row["targets"] = sorted({loc.rsplit(":", 1)[0] for loc in locations
                                         if loc.rsplit(":", 1)[0] in self.tracked})
                row["decision"] = "split"

    def settings_matrix(self):
        # The exact same test file must be run in an isolated beta archive.
        # A DTO presence check or an aggregate count cannot establish persistence.
        path = "src/host/tests/settings_compatibility.rs"
        source = self.sources.get(path, "")
        pairs = re.findall(r'^setting!\(\s*(\w+),\s*"(\w+)"', source, re.M)
        columns = {key: case for case, key in pairs}
        required = {row["id"][8:] for row in self.rows if row["id"].startswith("setting:")}
        require(len(pairs) == len(columns) == 38 and set(columns) == required, "settings keys changed")
        coupled = set(re.findall(r"^async fn (\w+)\(\) \{", source, re.M))
        require(len(coupled) == 4 and path in self.tracked, "missing interaction cases")
        beta = read(self.new / "settings-beta.log")
        if not beta:
            return {}
        require(beta.splitlines()[:2] == [BASE, digest(ROOT / path) + "  " + path],
                "settings beta source mismatch")
        old = rust_cases(beta)
        new = self.suites["check"][1]
        matrix = coupled | set(columns.values())
        require(len(matrix) == 42 and set(old) == matrix, "incomplete beta settings run")
        require(all(old[k][0] == "ok" and new[k][0] == "ok" for k in matrix),
                "settings test failed")
        return {key: (case, dict(betaLine=old[case][1], candidateLine=new[case][1],
                               source=path, linked=sorted(coupled))) for key, case in columns.items()}

    def inventory(self):
        self.settings = self.collect("settings", self.settings_matrix)
        for item in self.rows:
            uid, path = item["id"], item["source"]
            kind, key = uid.split(":", 1)
            row = dict(self.version, id=uid, origin=f"{path}:{item['line']}", decision="covered",
                       targets=[path] if path in self.tracked else [], tests=[], evidence=[],
                       status="unverified", reason="no verified replacement")
            self.mapping[uid] = row
            if kind in ("rust-test", "ignored", "ts-test"):
                self.map_test(row, item)
            elif kind == "image":
                self.map_image(row, key)
            else:
                self.map_static(row, kind, key, item)

    def actions(self):
        producers, consumers, tests, sites, refs = self.baseline_scan
        new_p, new_c, _, new_sites, new_refs = self.new_scan
        keys = ({k[4:] for k in self.mapping if k.startswith("run:")} |
                set(producers) | set(consumers) | set(self.beta_hits) | set(self.beta_inputs) |
                set(new_p) | set(new_c) | set(self.hits) | set(self.inputs))
        for key in sorted(keys):
            group = classify(producers[key], consumers[key], tests[key] if not refs[key] else [],
                             self.beta_hits[key], self.beta_inputs[key])
            self.flow("action/" + key, "static leads and recorded inputs, consumer effects unverified",
                      classification=group, generated=producers[key], consumed=consumers[key],
                      betaTestRefs=tests[key], betaRefs=refs[key], betaTargets=self.beta_hits[key],
                      betaInputs=self.beta_inputs[key], candidateRefs=new_refs[key],
                      candidateGenerated=new_p[key], candidateConsumed=new_c[key],
                      targets=self.hits[key], inputs=self.inputs[key], reachability="unverified")
        for loc, kind in sites.items():
            self.flow("site/" + loc, "dynamic dispatch or registration requires review", kind=kind,
                      sameLocation=new_sites.get(loc) == kind)
        for loc, kind in new_sites.items():
            if loc not in sites or sites[loc] != kind:
                self.flow("candidate-site/" + loc, "candidate dispatch site requires review", kind=kind)

    def d01(self):
        if not self.compat:
            return
        path = self.compat / "result.json"
        report = json.loads(read(path))
        rel = self.register(path)
        require(report["variant"] == self.variant and report["base"] == BASE and
                report["platform"] == "linux-fixture" and report["network"] == "seccomp",
                "wrong compatibility variant")
        require(report.get("mbx") == "separate-2-3", "obsolete single-store D01 evidence")
        if report["status"] == "error":
            step = report.get("step", "")
            detail = step if re.fullmatch(r"[\w-]+/[\w-]+", step) else "setup"
            self.flows["D01"].update(status="error", reason="fixture run incomplete at " + detail,
                                     evidence=rel)
            return
        if report["status"] != "pass" or report["failures"]:
            self.flows["D01"].update(status="fail", reason="fixture comparison failed", evidence=rel)
            return
        expected = {"beta": self.old / "miaobili-lim", "candidate": self.new / "miaobili-lim",
                    **compat.package_paths(OUT)}
        require(report["sha256"] == {k: digest(p) for k, p in expected.items()},
                "compatibility binaries changed")
        for package in compat.package_paths(OUT).values():
            self.register(package)
        from PIL import Image

        frames = {}
        for frame in report["frames"]:
            name = frame["frame"]
            require(re.fullmatch(r"[\w-]+/[\w-]+", name) and name not in frames, "invalid D01 frame")
            png = self.compat / (name + ".png")
            require(png.resolve().is_relative_to(self.compat), "invalid D01 path")
            with Image.open(png) as im:
                require(im.size == (1280, 1200) and
                        hashlib.sha256(im.convert("RGBA").tobytes()).hexdigest() == frame["rgba"],
                        "D01 frame mismatch")
            frames[name] = frame["rgba"]
        verify_plugin_stores(OUT, self.compat, frames)
        require(frames["seed/bootstrap"] == frames["clean-candidate/bootstrap"], "clean boot differs")
        require(frames["legacy-beta/hidden"] != frames["legacy-beta/visible"]
                and frames["legacy-beta/hidden"] == frames["legacy-candidate/hidden"]
                == frames["legacy-rollback/hidden"], "incomplete opt-out evidence")
        for key in ("autoNext", "subtitleEnabled", "preferredVideoQuality"):
            require(frames["control/" + key] != frames["reference/playback"], "insensitive settings view")
        for name in ("update", "submit"):
            require(frames["candidate/" + name] == frames["reference/" + name], "write view differs")
        for name in ("category", "gain", "cuenotes", "favorites", "queue", "history",
                     "search", "downloads", "playback"):
            require(len({frames[s + "/" + name] for s in ("reference", "candidate", "rollback")}) == 1,
                    "readback view differs")
            if name != "playback":
                require(frames["control-" + name + "/" + name] != frames["reference/" + name],
                        "insensitive D01 view")
        for key in ("sqlite", "settings", "search", "favorites", "downloads", "history",
                    "queue", "mbx", "playback", "category"):
            uid = "D01/" + key
            checks = report["tests"][uid]
            names = {c["check"] for c in checks}
            ok = (len(names) == len(checks) and any(s.startswith("candidate/") for s in names)
                  and any(s.startswith("rollback/") for s in names)
                  and all(c["status"] == "pass" for c in checks))
            result = status(ok, self.bound(path, self.new / "miaobili-lim"))
            scope = "legacy playback preferences only" if key == "playback" else "Linux fixture subset only"
            if key == "mbx":
                scope = "independent MBX2/MBX3 fixture grants, package bytes and settings views"
            self.flow(uid, scope, result,
                      evidence=rel, checks=len(checks))
        self.flows["D01"]["unverified"] = report["unverified"]

    def scenarios(self):
        for i, title in enumerate(BUSINESS, 1):
            uid = f"B{i:02d}"
            self.flow(uid, "required branches need explicit assertions", scope=title,
                      namedChecks=self.tagged[uid])
            for branch in BRANCHES:
                self.flow(uid + "/" + branch, "coverage or applicability review required", scope=title)
        for uid, title in SCENARIOS.items():
            self.flow(uid, "combined scenario has no complete paired proof", scope=title,
                      namedChecks=self.tagged[uid])
        self.flow("M02/MBX2-rejection", "separate host rejection test required")
        for uid in self.mapping:
            if uid.startswith("setting:"):
                record = self.mapping[uid]
                self.flow("B15/" + uid[8:], record["reason"], record["status"], tests=record["tests"],
                          branches=["missing", "valid", "invalid", "null", "persist", "restart"])
        for name in "me plugin groups collection dynamic article comments image player".split():
            self.flow("entry/" + name, "requires operation sequence and back navigation",
                      cli=self.screens[name], betaInputs=self.beta_inputs["go." + name],
                      candidateInputs=self.inputs["go." + name])
        for name in ("phone", "linux-input", "performance", "frame-probe", "credentials",
                     "cloud-writes", "update-install", "background", "dependency-direction",
                     "rust-product-state", "mbx-version", "backup-format", "mode-changes"):
            self.flow("review/" + name, "independent acceptance required")
        self.collect("D01", self.d01)

    def platform(self):
        results = index()
        for path in sorted(self.new.rglob("tablet-result.txt")):
            rel = self.register(path)
            for line in read(path).splitlines():
                m = re.fullmatch(r"([\w-]+) (\d+)", line)
                if not m or m[1] not in TABLET:
                    self.errors.append("invalid tablet result")
                    continue
                name, code = m[1], int(m[2])
                log = path.parent / (name + ".log")
                verdict, tests = tablet_result(name, code, read(log))
                results[name].append(dict(report=rel, log=self.register(log), exit=code,
                                          verdict=verdict, tests=tests))
        for name in TABLET:
            runs = results[name]
            verdict = "unverified"
            if any(r["verdict"] == "fail" for r in runs):
                verdict = "fail"
            elif len(runs) == 1 and runs[0]["verdict"] == "observed":
                run = runs[0]
                verdict = status(True, self.bound(OUT / run["report"], OUT / run["log"],
                                                  self.new / "fixtures.apk"))
            self.flow("tablet/" + name, "device suite exit and named checks, not paired equivalence",
                      verdict, runs=runs)
        for p in sorted(self.new.glob("*.log")):
            self.register(p)
        for p in sorted(self.new.glob("*.apk")):
            self.register(p)
        for variant in ("fixtures", "beta", "release"):
            logs = [p for p in self.new.glob("*.log") if apk_variant(read(p)) == variant]
            apks = [p for p in self.new.glob("*.apk") if variant in p.name.lower() and p.stat().st_size]
            self.flow("apk/" + variant, "build log only, binary provenance needs confirmation",
                      "observed" if logs and apks else "unverified",
                      logs=sorted(self.register(p) for p in logs),
                      apks=sorted(self.register(p) for p in apks))

    def run(self):
        self.load_tests()
        self.load_images()
        self.inventory()
        self.scenarios()
        self.actions()
        self.platform()
        for p in sorted(self.head.keys() - self.files.keys()):
            self.flow("new-file/" + p, "added path requires review")
        require(self.current == identity(), "checkout changed during collection")
        for p, sha in self.reports.items():
            require(digest(OUT / p) == sha, "report changed during collection")
        for file, entries in self.proofs.items():
            save(self.out / file, entries)
        save(self.out / "mapping.jsonl", self.mapping.values())
        save(self.out / "flows.jsonl", self.flows.values())
        counts = {k: Counter(v["status"] for v in data.values())
                  for k, data in [("mapping", self.mapping), ("flows", self.flows)]}
        complete = not self.errors and all(set(c) == {"pass"} for c in counts.values())
        summary = dict(self.version, **counts, complete=complete, errors=self.errors,
                       checkout=self.current, stamp=self.stamp, inventory=INVENTORY,
                       reportsSHA256=self.reports, betaEvents=self.beta_traces,
                       candidateEvents=self.traces,
                       outputSHA256={f: digest(self.out / f) for f in
                                     [*self.proofs, "mapping.jsonl", "flows.jsonl"]})
        save(self.out / "coverage-summary.json", [summary])
        print(json.dumps(dict(counts, complete=complete, errors=self.errors), ensure_ascii=False))
        return complete


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--reports", choices=["candidate", "preview"], default="candidate")
    parser.add_argument("--compat", type=Path, help="compat-* directory relative to OUT or absolute")
    parser.add_argument("--begin", action="store_true", help="record clean HEAD before a fresh collection")
    parser.add_argument("--strict", action="store_true", help="fail if any gaps remain")
    args = parser.parse_args()
    dest = args.out.resolve()
    require(dest.is_relative_to(OUT) and not dest.is_relative_to(OUT / "base"),
            "use an isolated output directory under OUT")
    require(git("rev-parse", BASE + "^{tree}").decode().strip() == TREE and
            digest(OUT / "base.jsonl") == INVENTORY, "frozen baseline mismatch")
    dest.mkdir(parents=True, exist_ok=True)
    current = identity()
    if args.begin:
        require(current["clean"] and current["head"] != BASE and args.reports == "candidate",
                "begin requires clean candidate commit")
        frozen = {name: digest(OUT / "base" / name) for name in FROZEN_REPORTS}
        with (dest / "coverage-start.json").open("x") as f:
            json.dump(dict(base=BASE, candidate=current["head"], reports=args.reports,
                           since=time.time_ns(), frozen=frozen), f)
        return 0
    compat = None
    if args.compat:
        compat = (OUT / args.compat).resolve()
        require(compat.parent == OUT and compat.name.startswith("compat-"), "invalid compat directory")
    ok = Report(dest, args.reports, compat, current).run()
    return int(args.strict and not ok)


if __name__ == "__main__":
    raise SystemExit(main())
