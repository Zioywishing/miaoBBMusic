"""ADB-only UI test driver. It sends actual input, never invokes an app action."""
import json
import os
import re
import shlex
import subprocess
import time
from pathlib import Path

PACKAGE = "com.miaobili.lim.fixtures"
ACTIVITY = PACKAGE + "/com.miaobili.lim.MainActivity"
OUT = Path(os.getenv("LIM_TEST_OUT", "artifacts/lim-migration/tablet-tests"))


def adb(*args, raw=False, timeout=12):
    data = subprocess.check_output(["adb", *args], timeout=timeout)
    return data if raw else data.decode().strip()


def read():
    lines = adb("shell", "dumpsys", "activity", ACTIVITY, "lim-fixture-tree").splitlines()
    for line in lines:
        if line.lstrip().startswith("LIM_FIXTURE "):
            return json.loads(line.split("LIM_FIXTURE ", 1)[1])
    raise RuntimeError("Fixture snapshot missing. Check the installed variant and foreground app.")


def hits(s, name, match=None):
    def accept(value):
        if isinstance(match, dict):
            return isinstance(value, dict) and all(value.get(k) == v for k, v in match.items())
        if callable(match):
            return match(value)
        return match is None or value == match
    return [t for t in s["targets"] if t[0] == name and accept(t[1])]


def describe(s, compact=True):
    fields = "route params modal auth editing length full stage live frame part paused position quality line speed queue error playerError bound images"
    print(" ".join(f"{k}={s.get(k)}" for k in fields.split() if s.get(k) or k == "auth"))
    seen = set()
    for n, v, x, y, w, h in s["targets"]:
        key = (n, str(v))
        if compact and key in seen:
            continue
        seen.add(key)
        print(n, str(v or "")[:100], f"@{x},{y}", "" if compact else f"{w}x{h}")


def wait(pred, timeout=6, desc="state", quiet=.0):
    time.sleep(quiet)
    until = time.monotonic() + timeout
    while True:
        s = read()
        if pred(s):
            return s
        if time.monotonic() >= until:
            describe(s)
            raise AssertionError(f"Timed out waiting for {desc}")
        time.sleep(.12)


def focused():
    line = adb("shell", "dumpsys window | grep mCurrentFocus")
    if ACTIVITY not in line:
        raise RuntimeError("Fixture activity lost focus, stopping before input")


def record(kind, **fields):
    OUT.mkdir(exist_ok=True, parents=True)
    with (OUT / "events.jsonl").open("a", encoding="utf8") as log:
        log.write(json.dumps(dict(kind=kind, at=round(time.time(), 3), **fields),
                             ensure_ascii=False) + "\n")


def send(*args, delay=.26, label=None):
    # Check the focused component in the same shell command as each input.
    parts = list(map(str, args))
    if not all(re.fullmatch(r"[A-Za-z0-9_.:/%?=-]+", arg) for arg in parts):
        raise ValueError("Non-literal adb input")
    op = shlex.join(parts)
    adb("shell", f"dumpsys window | grep -F mCurrentFocus | grep -qF '{ACTIVITY}' || exit 73; input {op}")
    record("input", action=label, op=op)
    time.sleep(delay)


def point(name, match=None, i=0):
    targets = lambda s: hits(s, name, match)
    return targets(wait(lambda s: len(targets(s)) > (i if i >= 0 else -i-1),
                        desc=f"{name} {match} [{i}]"))[i]


def tap(name, match=None, i=0, delay=.26):
    _, _, x, y, _, _ = point(name, match, i)
    send("tap", x, y, delay=delay, label=name)


def hold_tile(i=0):
    _, _, x, y, _, _ = point("go.detail", i=i)
    swipe(x, y, x, y, 650)


def key(code="BACK", delay=.28):
    send("keyevent", "KEYCODE_" + code, delay=delay)


def swipe(x, y, x2, y2, ms=360, delay=.65):
    send("swipe", x, y, x2, y2, ms, delay=delay)


def text(s):
    send("text", s)


def check(name, route=None, *, has=None, pred=None, timeout=6, shot=False, **fields):
    def ok(s):
        return ((route is None or s["route"] == route)
                and all(s.get(k) == v for k, v in fields.items())
                and not s["error"] and not s["playerError"]
                and (not has or hits(s, has))
                and (pred is None or pred(s)))
    try:
        s = wait(ok, timeout, name)
        focused()
        if shot:
            OUT.mkdir(exist_ok=True, parents=True)
            try:
                data = adb("exec-out", "screencap", "-p", raw=True)
            except subprocess.TimeoutExpired:
                # Wireless adb occasionally stalls on a large PNG. Never repeat
                # the input. Recheck both the foreground app and the assertion.
                focused()
                s = wait(ok, timeout, name)
                focused()
                data = adb("exec-out", "screencap", "-p", raw=True, timeout=24)
            focused()
            if not data.startswith(b"\x89PNG\r\n"):
                raise RuntimeError("Invalid screencap")
            (OUT / (name + ".png")).write_bytes(data)
        record("pass", name=name, state=s)
        print("PASS", name, flush=True)
        return s
    except Exception as exc:
        record("fail", name=name, reason=str(exc))
        raise


def start():
    # Start only the synthetic package. This preserves its data and permissions.
    adb("shell", "am", "start", "-W", "-S", "-n", ACTIVITY)
    wait(lambda s: s["route"] == "home" and not s["busy"]
         and hits(s, "go.me") and hits(s, "go.search"),
         timeout=12, quiet=.9)
    focused()


if __name__ == "__main__":
    import sys
    describe(read(), "--all" not in sys.argv)
