"""End-to-end checks for a dedicated lab host. Only real Android input changes playback."""
import sys

import probe

# Never point the driver at a non-test install.
probe.PACKAGE = "com.miaobili.lim.mbxlab.fixtures"
probe.ACTIVITY = probe.PACKAGE + "/com.miaobili.lim.MainActivity"
from probe import adb, start, tap, check, read, hits, record, OUT, key
from suite import play_paused, ready_sec, item, disable
from audio import vocals, VOCALS


def empty():
    start()
    check("empty-catalog", "home", extensions=[], shot=True)
    play_paused()
    tap("player.fullscreen", delay=.55)
    ready_sec("plugins", None)
    check("empty-player-plugins", modal="drawer.plugins", extensions=[],
          pred=lambda s: not hits(s, "extension.open"), shot=True)
    record("pass-group", name="empty")


def settings():
    from suite import nav, scroll_to
    start()
    nav("settings")
    check("settings", "settings", has="confirm.auth.logout")
    scroll_to("go.plugins")
    tap("go.plugins")
    check("plugin-catalog", "plugins", has="extension.refresh", shot=True)


def panel():
    settings()
    tap("go.plugin", {"id": VOCALS})
    s = check("author-panel", "plugin", shot=True)
    if not item(s, VOCALS)["enabled"]:
        tap("confirm.extension.enable")
        check("confirm", modal="confirm", has="ui.submit")
        tap("ui.submit", delay=.7)
    return check("panel-connected", pred=lambda s: item(s, VOCALS)["connected"]
                 and item(s, VOCALS)["ready"] and bool(hits(s, "extension.set")), timeout=15, shot=True)


def diagnostics():
    panel()
    run_tasks()


def run_tasks():
    tap("extension.set", i=3)
    check("manual-controls", has="slider")
    for name in ("cold", "window", "warm"):
        tap("extension.run", {"task":name})
        check(name+"-start", pred=lambda s: item(s, VOCALS)["running"], timeout=3)
        check(name+"-verified", timeout=40, shot=True, pred=lambda s:
              not item(s, VOCALS)["error"] and not item(s, VOCALS)["running"])
    tap("extension.run", {"task":"window"})
    check("before-cancel", has="extension.cancel", pred=lambda s: item(s, VOCALS)["running"])
    tap("extension.cancel")
    check("cancelled", timeout=5, pred=lambda s: not item(s, VOCALS)["running"])
    tap("extension.disable")
    check("off", pred=lambda s: not item(s, VOCALS)["enabled"])
    record("pass-group", name="diagnostics")


def recovery():
    from suite import separation
    separation()
    crash_and_reconnect()


def crash_and_reconnect():
    # Requires a rooted lab device. Never target the main process or any other app.
    pkg = probe.PACKAGE
    worker = pkg + ":plugins"
    pid = adb("shell", "pidof", worker)
    assert pid.isdigit() and pid != adb("shell", "pidof", pkg)
    before = read()["position"]
    cmd = f"su -c 'test $(pidof {worker}) = {pid} && kill -9 {pid}'"
    record("fault-injection", host=adb("shell", "pidof", pkg), worker=pid)
    adb("shell", cmd)
    check("worker-exit", frame=True, paused=False, shot=True, pred=lambda s:
          not item(s, VOCALS)["connected"] and item(s, VOCALS)["error"]
          and s["position"] > before + 1000)
    tap("player.toggle")
    check("dry-pause", paused=True)
    tap("confirm.extension.enable")
    tap("ui.submit")
    check("worker-recovered", frame=True, timeout=30, pred=lambda s:
          item(s, VOCALS)["connected"] and (item(s, VOCALS)["windowsReady"] or 0) > 0)
    assert adb("shell", "pidof", worker) != pid
    tap("player.toggle")
    check("remix-after-reconnect", frame=True, paused=False, timeout=15, shot=True,
          pred=lambda s: (item(s, VOCALS)["changedFrames"] or 0) > 20000)
    tap("player.toggle")
    disable(VOCALS)
    record("pass-group", name="recovery")


def reopen():
    panel()
    for i in range(8):
        key(delay=.34)
        check(f"close-{i}", "plugins", has="go.plugin")
        tap("go.plugin", {"id": VOCALS}, delay=.34)
        check(f"reopen-{i}", "plugin", has="extension.set",
              pred=lambda s: item(s, VOCALS)["connected"] and not hits(s, "extension.reload"))
    tap("extension.disable")
    check("off", pred=lambda s: not item(s, VOCALS)["enabled"])
    record("pass-group", name="reopen")


def pick():
    settings()
    check("clean-reinstall", "plugins", extensions=[], has="extension.import", shot=True)
    tap("extension.import", delay=.75)
    assert "documentsui" in adb("shell", "dumpsys window | grep mCurrentFocus").lower()
    record("picker-open")


def remove():
    settings()
    check("installed-from-documents", "plugins", has="go.plugin", shot=True,
          pred=lambda s: len(s["extensions"]) == 1 and not item(s, VOCALS)["enabled"])
    tap("go.plugin", {"id": VOCALS})
    check("removable", "plugin", has="confirm.extension.remove")
    tap("confirm.extension.remove")
    check("removal-confirm", modal="confirm", has="ui.submit")
    tap("ui.submit")
    check("removed", "plugins", extensions=[], has="extension.import", shot=True)
    pkg = probe.PACKAGE
    assert "gone" in adb("shell", f"run-as {pkg} sh -c 'test ! -e no_backup/mbx3/packages/{VOCALS} && test -z \"$(ls cache/mbx 2>/dev/null)\" && echo gone'")
    record("pass-group", name="remove")



def visible_action(name, match, title):
    # Drawer content is clipped. Only tap the centre of a visible row.
    for _ in range(7):
        state = read()
        rows = [r for r in hits(state, name, match)
                if 90 < r[3] < state["height"] - 60 and r[5] > 48]
        if rows:
            probe.send("tap", *rows[0][2:4], label=title)
            return
        probe.swipe(2160, 1330, 2160, 745, 440)
    raise AssertionError(f"Unreachable drawer row: {title}")


def activate(name):
    plugin = "dev.miaobili." + name
    for _ in range(5):
        section = read()["modal"]
        if section == "drawer.plugins":
            break
        if section in ("", "drawer."):
            ready_sec("plugins", "extension.open")
        else:
            key()
    visible_action("extension.open", {"id": plugin}, "open-" + name)
    s = check("panel-" + name, modal="drawer.extension")
    if not item(s, plugin)["enabled"]:
        tap("confirm.extension.enable")
        check("consent-" + name, modal="confirm", has="ui.submit")
        tap("ui.submit", delay=.45)
    check("ready-" + name, modal="drawer.extension", timeout=24,
          pred=lambda q: item(q, plugin)["connected"] and item(q, plugin)["ready"]
          and not item(q, plugin)["error"])
    return plugin


def scenes():
    """Save and restore a branch graph on an otherwise clean lab install."""
    def open_stems():
        start()
        play_paused()
        tap("player.fullscreen", delay=.6)
        activate("separation")

    def menu():
        visible_action("menu", lambda items: "input.extension.graph" in items, "graph-options")
        check("graph-menu", modal="menu", has="input.extension.graph")

    open_stems()
    check("clean-scenes", pred=lambda s: item(s, VOCALS)["savedScenes"] == 0)
    visible_action("extension.graph", {"preset": "room"}, "room")
    check("room-on", pred=lambda s: item(s, VOCALS)["scene"] == "人声空间")
    menu()
    tap("input.extension.graph", i=1)
    check("save-scene", editing=True, modal="input")
    tap("ui.submit", delay=.6)
    check("saved", modal="drawer.extension", shot=True,
          pred=lambda s: item(s, VOCALS)["savedScenes"] == 1)
    visible_action("extension.graph", {"preset": "dry"}, "dry")
    check("dry", pred=lambda s: item(s, VOCALS)["scene"] == "原始分轨")
    open_stems()
    check("saved-after-restart", pred=lambda s: item(s, VOCALS)["savedScenes"] == 1
          and item(s, VOCALS)["scene"] == "原始分轨")
    menu()
    tap("extension.graph", {"op": "restore"})
    check("restored", modal="drawer.extension", shot=True,
          pred=lambda s: item(s, VOCALS)["scene"] == "人声空间")
    menu()
    tap("confirm.extension.graph")
    tap("ui.submit")
    check("deleted", pred=lambda s: item(s, VOCALS)["savedScenes"] == 0)
    visible_action("extension.graph", {"preset": "dry"}, "dry")
    check("dry-restored", pred=lambda s: item(s, VOCALS)["scene"] == "原始分轨")
    if not hits(read(), "extension.disable"):
        probe.swipe(2128, 578, 2128, 1350, 442)
    tap("extension.disable", {"id": VOCALS})
    check("off-separation", pred=lambda s: not item(s, VOCALS)["enabled"])
    record("pass-group", name="scenes")


def multi():
    """Run the model and PCM effect with a controller, video filter and timed captions."""
    start()
    play_paused()
    tap("player.fullscreen", delay=.6)
    sep = activate("separation")
    visible_action("extension.graph", {"preset": "pitch"}, "pitch")
    check("pitched-stem", pred=lambda q: item(q, sep)["scene"] == "人声升调")
    prism = activate("prism")
    video = activate("silver")
    row = hits(read(), "slider")[0]
    probe.send("tap", row[2] + row[4]//2 - 1, row[3], label="silver-max")
    check("video-filter", pred=lambda q: item(q, video)["values"][0] > .9, shot=True)
    activate("rewind")
    tap("player.scrub", delay=.65)
    before = check("timeline", paused=True, pred=lambda q: q["position"] > 30000)
    tap("extension.controller", {"action": "rewind"})
    check("rewind-ten", pred=lambda q: abs(before["position"] - q["position"] - 10000) < 180)
    task = activate("task")
    tap("extension.run", {"task": "check"})
    check("task-finished", timeout=10, pred=lambda q: item(q, task)["taskDone"]
          and not item(q, task)["running"] and not item(q, task)["error"])
    notes = activate("cuenotes")
    tap("extension.controller", {"action": "mark"}, delay=.48)
    check("subtitle", pred=lambda q: q["overlayCount"] > 0, shot=True)
    tap("extension.controller", {"action": "generate"})
    check("vtt", pred=lambda q: (item(q, notes)["artifact"] or 0) > 300, timeout=12)
    check("split-ready", pred=lambda q: (item(q, sep)["windowsReady"] or 0) > 0, timeout=50)
    tap("player.toggle")
    check("concurrent-output", timeout=24, frame=True, paused=False, shot=True,
          pred=lambda q: (item(q, sep)["changedFrames"] or 0) > 80000
          and (item(q, prism)["frames"] or 0) > 80000
          and all(item(q, name)["connected"] and not item(q, name)["error"]
                  for name in (sep, prism, video, notes, task)))
    check("cue-expired", pred=lambda q: q["overlayCount"] == 0, timeout=9)
    tap("player.toggle")
    for name in ("cuenotes", "prism", "rewind", "task", "silver", "separation"):
        plugin = activate(name)
        tap("extension.disable")
        check("off-" + name, pred=lambda q: not item(q, plugin)["enabled"])
    record("pass-group", name="multi")


def run():
    group = sys.argv[1]
    assert OUT.name not in ("", ".", "..")
    OUT.mkdir(exist_ok=True, parents=True)
    {"empty": empty, "multi": multi, "scenes": scenes, "vocals": vocals,
     "diagnostics": diagnostics, "recovery": recovery,
     "pick": pick, "remove": remove, "reopen": reopen}[group]()


if __name__ == "__main__":
    run()
