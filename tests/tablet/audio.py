"""Checks on the audio actually submitted to the Android renderer, not perceived quality."""
import time

from probe import check, hits, key, read, record, send, start, tap
from suite import disable, enable, item, play_paused, separation

VOCALS = "dev.miaobili.separation"
PRISM = "dev.miaobili.prism"


def sample(name, delay):
    time.sleep(delay)
    state = check(name, paused=False, frame=True, pred=lambda s: item(s, VOCALS)["connected"])
    return item(state, VOCALS)


def vocals(drag=False):
    separation()
    try:
        tap("extension.set", i=1)
        a, b = sample("dry-start", 1.7), sample("dry-end", 2.4)
        assert abs(a["values"][2] - 2/3) < .001
        assert b["processedFrames"] > a["processedFrames"] and b["changedFrames"] == a["changedFrames"]
        tap("extension.set", i=2)
        c = sample("vocals-only", 2.6)
        assert c["values"][2] == 1 and c["changedFrames"] > b["changedFrames"] + 15000
        if drag:
            _, _, x, y, w, _ = hits(read(), "player.scrub")[0]
            send("swipe", x - w // 5, y, x, y, 320, delay=.6, label="player.scrub")
        else:
            tap("player.scrub", delay=.6)
        fresh = sample("seek-reset", .15)
        assert fresh["processedFrames"] < c["processedFrames"]
        # A drag starting near 30% must reach the release coordinate (50%).
        check("seek-at-midpoint", pred=lambda s: abs(s["position"] - 36000) < 2500)
        check("seek-remixed", frame=True, paused=False, timeout=20, shot=True,
              pred=lambda s: s["position"] >= 35000 and (item(s, VOCALS)["changedFrames"] or 0) > 30000)
        # Exercise over four non-overlapping windows and eviction from the ring.
        running = check("steady-playback", frame=True, paused=False, timeout=34,
                        pred=lambda s: (item(s, VOCALS)["processedFrames"] or 0) > 1_085_000
                        and item(s, VOCALS)["windowsReady"] > 4, shot=True)
        assert item(running, VOCALS)["changedFrames"] > 900_000
        tap("player.toggle")
        check("paused-after-seek", paused=True, frame=True)
    finally:
        if hits(read(), "extension.disable", {"id": VOCALS}):
            disable(VOCALS)
    record("pass-group", name="vocals-drag" if drag else "vocals")


def prism():
    start()
    play_paused()
    tap("player.fullscreen", delay=.5)
    enable(PRISM)
    try:
        # Press the slider and drag. A batch of input samples must not lose the last position.
        _, _, x, y, w, _ = min(hits(read(), "slider"), key=lambda node: node[3])
        send("swipe", x, y, x - w//4, y, 400)
        check("prism-slider", pred=lambda s: abs(item(s, PRISM)["values"][0] - .25) < .1)
        tap("extension.set", {"index": 0, "value": .5})
        check("prism-preset", pred=lambda s: abs(item(s, PRISM)["values"][0] - .5) < .001)
        tap("player.toggle")
        tap("extension.run", {"task": "profile"})
        check("prism-measuring", has="extension.cancel", pred=lambda s: item(s, PRISM)["running"])
        tap("extension.cancel")
        check("prism-cancel", has="extension.run", pred=lambda s: not item(s, PRISM)["running"])
        tap("extension.run", {"task": "profile"})
        check("prism-retry", pred=lambda s: item(s, PRISM)["running"])
        key()
        if read()["modal"] == "drawer.plugins":
            key()
        check("prism-background", modal="", frame=True, paused=False)
        check("prism-measured", timeout=10, pred=lambda s: not item(s, PRISM)["running"]
              and not item(s, PRISM)["error"] and item(s, PRISM)["changed"] > 100000)
        if not hits(read(), "player.toggle"):
            tap("player.controls")
        tap("player.toggle")
        from suite import open_extension
        open_extension(PRISM)
        check("prism-result", has="extension.run", shot=True)
    finally:
        disable(PRISM)
    record("pass-group", name="prism")


if __name__ == "__main__":
    import sys
    for name in sys.argv[1:]:
        {"vocals": vocals, "vocals-drag": lambda: vocals(True), "prism": prism}[name]()
