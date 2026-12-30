#!/usr/bin/env python3
"""D01 Linux fixture round trip. Requires Pillow, libseccomp.so.2 and official
gain.mbx and cuenotes.mbx in both OUT/mbx (API 2) and OUT/mbx3 (API 3).
Run with -B from the repository root. Each run creates a fresh compat-* directory.
The CLI has no gesture driver. This checks the subset listed in result.json only.
"""
from __future__ import annotations

import argparse
import copy
import ctypes
import errno
import hashlib
import json
import os
from pathlib import Path
import shutil
import sqlite3
import subprocess
import tempfile
from contextlib import closing
from zipfile import ZipFile


ROOT = Path(__file__).resolve().parents[2]
OUT = ROOT / "artifacts/0.4.0-refactor"
BASE = "d79254e09c6fc372483a9ad7da3a8c3c9cc629d5"
VIDEO = "BV1FIXTURE001"
PART = "9007199254740993"
PLUGIN = "org.miaobb.gain"
CONTROLLER = "dev.miaobili.cuenotes"
PACKAGES = {"gain": PLUGIN, "cuenotes": CONTROLLER}
STORES = {2: ("mbx", "mbx-controllers"), 3: ("mbx3", "mbx3/controllers")}
OFFLINE = "offline_downloads_v1"
ENTRY = hashlib.sha256(f"{VIDEO}::{PART}".encode()).hexdigest()
DB = "user-data.sqlite3"
PAYLOAD = b"D01 partial fixture" * 256
VIEWS = {
    "playback": ("settings", {"section": "playback"}),
    "search": ("search", {}),
    "favorites": ("favorites", {}),
    "downloads": ("downloads", {}),
    "history": ("history", {}),
    "gain": ("plugin", {"extension": True, "id": PLUGIN}),
    "cuenotes": ("plugin", {"extension": True, "id": CONTROLLER}),
    "category": ("home", {}),
    "queue": ("settings", {}),
}
CHECKS = ("sqlite", "settings", "search", "favorites", "downloads", "history",
          "queue", "mbx", "playback", "category")


def digest(path):
    with path.open("rb") as src:
        return hashlib.file_digest(src, "sha256").hexdigest()


def encode(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=False)


def package_paths(root):
    return {f"mbx{api}-{name}": root / store / (name + ".mbx")
            for api, (store, _) in STORES.items() for name in PACKAGES}


def package_files(package, api, name):
    """Predict the host's installed files without unpacking or executing any entry."""
    with ZipFile(package) as archive:
        names = [x for x in archive.namelist() if not x.endswith("/")]
        meta = json.loads(archive.read("plugin.json"))
        entry = "assets/filter.js" if name == "gain" else "main.js"
        if (len(set(names)) != len(names) or type(meta.get("api")) is not int or
                meta["api"] != api or meta.get("id") != PACKAGES[name] or entry not in names or
                not archive.getinfo(entry).file_size):
            raise ValueError(f"wrong MBX{api} {name} fixture")
        return {k: hashlib.sha256(archive.read(k)).hexdigest() for k in names}


def plugin_fixture(root, api, control=None):
    # Identical UI inputs, independent synthetic authorizations and private stores.
    # No receipt, revision, extracted file or controller data is read from the other generation.
    store, controllers = STORES[api]
    files = {}
    receipt = {}
    values = {"gain": [0.125, 1] if control == "gain" else [0.5, 0],
              "cuenotes": [0.8] if control == "cuenotes" else [0.25]}
    for name, id_ in PACKAGES.items():
        package = root / store / (name + ".mbx")
        rev = digest(package)
        receipt[id_] = dict(revision=rev, enabled=True, values=values[name],
                            order=len(receipt), previous=None)
        files[f"{store}/{rev}.mbx"] = rev
        for member, sha in package_files(package, api, name).items():
            files[f"{store}/packages/{id_}/{rev}/{member}"] = sha
    private = {"count": 7, "d01": PART} if api == 2 else {"count": 13, "d01": "mbx3-" + PART}
    data = {f"{store}/enabled.json": encode(receipt),
            f"{controllers}/{CONTROLLER}.json": encode(private)}
    files.update({k: hashlib.sha256(v.encode()).hexdigest() for k, v in data.items()})
    return data, files


def seed_plugins(folder, root, api):
    store, controllers = STORES[api]
    data, expected = plugin_fixture(root, api)
    for subdir in (store, controllers):
        if any(p.is_file() or p.is_symlink() for p in (folder / subdir).rglob("*")):
            raise ValueError("fixture store already populated")
    (folder / store).mkdir(exist_ok=True)
    (folder / controllers).mkdir(exist_ok=True)
    for name in PACKAGES:
        source = root / store / (name + ".mbx")
        shutil.copyfile(source, folder / store / (digest(source) + ".mbx"))
    for path, content in data.items():
        (folder / path).write_text(content)
    return expected


def block_network():
    # The native gateway binds a loopback listener even for offline screenshots.
    # No inherited sockets, outbound connects, datagrams or asynchronous network I/O.
    lib = ctypes.CDLL("libseccomp.so.2")
    lib.seccomp_init.restype = ctypes.c_void_p
    ctx = ctypes.c_void_p(lib.seccomp_init(0x7FFF0000))  # SCMP_ACT_ALLOW
    if not ctx:
        raise RuntimeError("seccomp_init")
    for name in (b"connect", b"sendto", b"sendmsg", b"sendmmsg", b"io_uring_setup",
                 b"accept", b"accept4"):
        number = lib.seccomp_syscall_resolve_name(name)
        if number < 0 or lib.seccomp_rule_add(ctx, 0x50000 | errno.EPERM, number, 0):
            raise RuntimeError("seccomp_rule_add")
    if lib.seccomp_load(ctx):
        raise RuntimeError("seccomp_load")
    lib.seccomp_release(ctx)


def fixture():
    return {
        "settings": {
            "resume_playback": True, "follow_system": False, "themeMode": "light",
            "autoNext": True, "subtitleEnabled": True, "preferredVideoQuality": "1080p",
            "showSearchDiscovery": True, "showHomeCategories": True,
            "enablePlayQueue": True, "restoreQueueOnLaunch": True,
            "d01Unknown": {"opaque": [2**53 + 1, 2**64 - 1, -2**63, None, PART]},
        },
        "favorites": {"root": {"id": "root", "name": "D01", "video_ids": [VIDEO],
                               "children": [{"id": "folder-d01", "name": "测试分组",
                                             "children": [], "video_ids": [VIDEO]}]}},
        "favorite_videos": [{"id": VIDEO, "bvid": VIDEO, "title": "D01 收藏",
                             "creator": "测试", "duration_ms": 61000, "cover_url": ""}],
        "watch_history": [{"video_id": VIDEO, "part_id": PART, "title": "D01 进度",
                           "duration_ms": 61000, "position_ms": 12000, "watched_at": 1700000000}],
        "saved_queue_v1": {"items": [{"videoId": VIDEO, "partId": part, "title": "D01 " + part,
                                       "durationMs": 61000, "authorName": "测试",
                                       "authorId": None, "coverId": None}
                                      for part in (PART, "2")], "currentIndex": -1, "playMode": "order"},
        OFFLINE: {"quotaBytes": 2 << 30, "items": [{
            "id": ENTRY, "videoId": VIDEO, "partId": PART, "title": "D01 下载",
            "mode": "audio", "status": "downloading", "downloadedBytes": len(PAYLOAD),
            "totalBytes": 123456, "speedBytesPerSec": 120, "createdAt": 1700000000,
        }]},
    }


def write_fixture(folder, data):
    # Only called on freshly created synthetic data or a negative control copy.
    with closing(sqlite3.connect((folder / DB).as_uri() + "?mode=rw", uri=True)) as db, db:
        db.executemany("INSERT OR REPLACE INTO app_state(state_key,state_json) VALUES(?,?)",
                       [(key, encode(value)) for key, value in data.items()])


def read_state(folder):
    with closing(sqlite3.connect((folder / DB).as_uri() + "?mode=ro", uri=True)) as db:
        if db.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
            raise ValueError("sqlite integrity")
        return {k: json.loads(v) for k, v in db.execute("SELECT state_key,state_json FROM app_state")}


def copy_database(src, dst):
    # All client processes have exited. SQLite backup includes any committed WAL rows.
    shutil.copytree(src, dst, ignore=shutil.ignore_patterns(DB + "*", ".runtime.lock"))
    with closing(sqlite3.connect((src / DB).as_uri() + "?mode=ro", uri=True)) as old, \
            closing(sqlite3.connect(dst / DB)) as new:
        old.backup(new)
    if encode(read_state(src)) != encode(read_state(dst)):
        raise ValueError("database copy")


def protected_files(folder):
    return {p.relative_to(folder).as_posix(): digest(p)
            for subdir in ("offline_media", "mbx", "mbx-controllers", "mbx3")
            for p in (folder / subdir).rglob("*") if p.is_file()}


class Trial:
    def __init__(self, output, candidate):
        self.out = output
        self.beta = OUT / "base/miaobili-lim"
        self.candidate = OUT / candidate / "miaobili-lim"
        self.report = dict(base=BASE, variant=candidate, platform="linux-fixture", status="error",
                           network="seccomp", tests={}, frames=[], failures=[], mbx="separate-2-3",
                           unverified=["playback", "queue-reorder", "backup-export-import",
                                       "account-and-channel-isolation", "MBX-upgrade",
                                       "MBX2-rejection", "Android"])

    def check(self, key, ok, note):
        checks = self.report["tests"].setdefault("D01/" + key, [])
        checks.append(dict(check=note, status="pass" if ok else "fail"))
        if not ok:
            self.report["failures"].append(note)

    def render(self, stage, name, route, params):
        from PIL import Image

        work = self.out / stage
        work.mkdir(exist_ok=True)
        data = work / "data"
        data.mkdir(exist_ok=True)
        binary = self.candidate if stage.startswith("candidate") or stage in (
            "clean-candidate", "legacy-candidate") else self.beta
        png = work / (name + ".png")
        env = {"PATH": "/usr/bin:/bin", "HOME": str(work), "TMPDIR": str(work),
               "LC_ALL": "C.UTF-8", "TZ": "Asia/Shanghai"}
        cmd = [binary, "--fixture", "--data-dir", data, "--screenshot", png, "--size",
               "1280x1200", "--wait-ms", "180", "--reduced-motion", "--route", route,
               "--params", encode(params)]
        self.step = stage + "/" + name
        p = subprocess.run(cmd, cwd=work, env=env, timeout=25, stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT, preexec_fn=block_network)
        if p.returncode:
            self.report["exit"] = p.returncode
            self.report["diagnostic_sha256"] = hashlib.sha256(p.stdout).hexdigest()
            raise RuntimeError("fixture process")
        with Image.open(png) as im:
            if im.size != (1280, 1200):
                raise ValueError("unexpected viewport")
            rgba = hashlib.sha256(im.convert("RGBA").tobytes()).hexdigest()
        self.report["frames"].append(dict(frame=self.step, route=route, params=params, rgba=rgba))
        return rgba

    def compare_disk(self, stage, expected, files, phase="restart"):
        label_prefix = stage + "/" + phase
        folder = self.out / stage / "data"
        actual = read_state(folder)
        self.check("sqlite", encode(actual) == encode(expected), label_prefix + "/full-state")
        for label, keys in {"settings": ["settings"], "search": ["search_history"],
                            "favorites": ["favorites", "favorite_videos"], "downloads": [OFFLINE],
                            "history": ["watch_history"], "queue": ["saved_queue_v1"]}.items():
            self.check(label, all(k in actual and encode(actual[k]) == encode(expected[k])
                                  for k in keys), label_prefix + "/" + label + "-json")
        got = protected_files(folder)
        for key, prefix in (("downloads", "offline_media/"), ("mbx", "mbx")):
            def subset(d):
                return {k: v for k, v in d.items() if k.startswith(prefix)}
            self.check(key, bool(subset(files)) and subset(files) == subset(got),
                       label_prefix + "/" + key + "-bytes")

    def run(self):
        binaries = {"beta": self.beta, "candidate": self.candidate, **package_paths(OUT)}
        for name, binary in binaries.items():
            if not binary.is_file():
                self.step = "missing/" + name
                raise FileNotFoundError(name)
        self.report["sha256"] = {k: digest(v) for k, v in binaries.items()}
        baseline = self.render("seed", "bootstrap", "settings", {})
        clean = self.render("clean-candidate", "bootstrap", "settings", {})
        seed = self.out / "seed/data"
        fresh = self.out / "clean-candidate/data"
        self.step = "candidate/mbx3-bootstrap"
        if not (fresh / "mbx3").is_dir() or (fresh / "mbx").exists() or (fresh / "mbx-controllers").exists():
            raise ValueError("candidate must use separate MBX3 storage")
        self.check("sqlite", clean == baseline and encode(read_state(seed)) ==
                   encode(read_state(self.out / "clean-candidate/data")), "clean/boot")
        original = fixture()
        write_fixture(seed, original)
        partial = seed / "offline_media" / ENTRY / "audio.m4s.part"
        partial.parent.mkdir(parents=True)
        partial.write_bytes(PAYLOAD)
        self.step = "seed/mbx2"
        beta_plugins = seed_plugins(seed, OUT, 2)
        self.render("seed", "initial", "home", {"category": "popular"})
        self.render("seed", "submit", "search", {"query": "D01 原版"})
        state = read_state(seed)
        original["settings"]["lastFeedCategory"] = "popular"
        item = state[OFFLINE]["items"][0]
        self.check("downloads", item["status"] == "paused" and item["speedBytesPerSec"] == 0
                   and item["id"] == ENTRY and partial.read_bytes() == PAYLOAD, "beta/recovery")
        self.check("settings", encode(state["settings"]) == encode(original["settings"]), "beta/write")
        self.check("search", state.get("search_history") == ["D01 原版"], "beta/submit")
        for key, label in (("favorites", "favorites"), ("favorite_videos", "favorites"),
                           ("watch_history", "history"), ("saved_queue_v1", "queue")):
            self.check(label, encode(state.get(key)) == encode(original[key]), "beta/" + key)
        files = protected_files(seed)
        self.check("mbx", {k: v for k, v in files.items() if k.startswith("mbx")} == beta_plugins,
                   "beta/receipt")
        self.report["initial"] = dict(sqlite=digest(seed / DB), files=files)
        # Two copies of exactly the same beta snapshot. Only the clients write them.
        expected = copy.deepcopy(state)
        expected["settings"]["lastFeedCategory"] = "rank_game"
        expected["search_history"] = ["D01 新增", "D01 原版"]
        references = {}
        expected_files = files
        for stage in ("reference", "candidate", "rollback"):
            work = self.out / stage
            src = self.out / "candidate/data" if stage == "rollback" else seed
            copy_database(src, work / "data")
            if stage == "candidate":
                self.step = "candidate/mbx3"
                expected_files = files | seed_plugins(work / "data", OUT, 3)
            if stage != "rollback":
                for name, route, params in (("update", "home", {"category": "rank_game"}),
                                            ("submit", "search", {"query": "D01 新增"})):
                    frame = self.render(stage, name, route, params)
                    if stage == "reference":
                        references[name] = frame
                    else:
                        self.check("settings" if name == "update" else "search",
                                   frame == references[name], stage + "/" + name)
                self.compare_disk(stage, expected, expected_files, "write")
            for name, (route, params) in VIEWS.items():
                frame = self.render(stage, name, route, params)
                if stage == "reference":
                    references[name] = frame
                else:
                    self.check("mbx" if name in ("gain", "cuenotes") else name, frame == references[name],
                               stage + "/" + name + "-rgba")
            self.compare_disk(stage, expected, expected_files)

        # Ensure the comparison would actually detect each missing field on screen.
        for name, patch in {
            "search": {"search_history": []}, "favorites": {"favorite_videos": []},
            "downloads": {OFFLINE: {"items": []}}, "history": {"watch_history": []},
            "category": {"settings": {**expected["settings"], "lastFeedCategory": "popular"}},
            "gain": {}, "cuenotes": {},
            "queue": {"saved_queue_v1": {"items": []}},
        }.items():
            control = self.out / ("control-" + name) / "data"
            copy_database(self.out / "reference/data", control)
            if name in PACKAGES:
                data, _ = plugin_fixture(OUT, 2, name)
                (control / "mbx/enabled.json").write_text(data["mbx/enabled.json"])
            write_fixture(control, patch)
            frame = self.render("control-" + name, name, *VIEWS[name])
            self.check("mbx" if name in ("gain", "cuenotes") else name, frame != references[name],
                       "control/" + name)
            if name in PACKAGES:
                # Leave MBX2 at its positive values. Only an MBX3 read can match the
                # beta negative control. Verify both stores again after the launch.
                stage = "candidate-control-" + name
                folder = self.out / stage / "data"
                copy_database(self.out / "candidate/data", folder)
                data, changed = plugin_fixture(OUT, 3, name)
                (folder / "mbx3/enabled.json").write_text(data["mbx3/enabled.json"])
                alternate = self.render(stage, name, *VIEWS[name])
                self.check("mbx", alternate == frame and alternate != references[name],
                           "candidate/control-" + name)
                self.check("mbx", protected_files(folder) == files | changed,
                           "candidate/control-" + name + "-bytes")
        control = self.out / "control/data"
        copy_database(self.out / "reference/data", control)
        for key, value in [("autoNext", False), ("subtitleEnabled", False),
                           ("preferredVideoQuality", "720p")]:
            write_fixture(control, {"settings": {**expected["settings"], key: value}})
            frame = self.render("control", key, *VIEWS["playback"])
            self.check("playback", frame != references["playback"], "control/" + key)
        # A separate pre-split history/trending opt-out and interrupted task.
        legacy = copy.deepcopy(expected)
        legacy["settings"]["showSearchDiscovery"] = False
        legacy[OFFLINE]["items"][0].update(status="queued", speedBytesPerSec=123)
        write_fixture(control, legacy)
        for name, src in [("legacy-beta", control), ("legacy-candidate", control),
                          ("legacy-rollback", self.out / "legacy-candidate/data")]:
            folder = self.out / name / "data"
            copy_database(src, folder)
            if name == "legacy-candidate":
                seed_plugins(folder, OUT, 3)
            frame = self.render(name, "hidden", *VIEWS["search"])
            self.check("mbx", protected_files(folder) == (files if name == "legacy-beta" else expected_files),
                       name + "/stores")
            observed = read_state(folder)
            recovered = observed[OFFLINE]["items"][0]
            self.check("downloads", recovered["status"] == "paused" and
                       recovered["speedBytesPerSec"] == 0 and recovered["updatedAt"] > 0 and
                       (folder / partial.relative_to(seed)).read_bytes() == PAYLOAD,
                       name + "/interrupted")
            self.check("search", observed["search_history"] == legacy["search_history"] and
                       observed["settings"] == legacy["settings"], name + "/opt-out-state")
            if name == "legacy-beta":
                hidden = frame
                write_fixture(folder, {"settings": {**legacy["settings"], "showSearchHistory": True}})
                visible = self.render(name, "visible", *VIEWS["search"])
                self.check("search", hidden != visible, "control/history-only")
            else:
                self.check("search", frame == hidden, name + "/opt-out-rgba")
        self.check("sqlite", encode(read_state(seed)) == encode(state) and
                   protected_files(seed) == files, "seed/unchanged")
        self.check("sqlite", self.report["sha256"] == {k: digest(v) for k, v in binaries.items()},
                   "inputs/unchanged")
        if set(self.report["tests"]) != {"D01/" + k for k in CHECKS}:
            raise RuntimeError("empty test group")
        self.report["status"] = "fail" if self.report["failures"] else "pass"


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--candidate", choices=["preview", "candidate"], default="preview")
    args = parser.parse_args()
    os.umask(0o077)
    output = Path(tempfile.mkdtemp(prefix="compat-", dir=OUT))
    trial = Trial(output, args.candidate)
    print(output.name, flush=True)
    try:
        trial.run()
    except Exception as exc:
        trial.report.update(error=type(exc).__name__, step=getattr(trial, "step", "setup"))
    (output / "result.json").write_text(json.dumps(trial.report, ensure_ascii=False, indent=2) + "\n")
    print(encode({k: v for k, v in trial.report.items() if k in
                  ("status", "failures", "step", "error", "exit")}))
    return int(trial.report["status"] != "pass")


if __name__ == "__main__":
    raise SystemExit(main())
