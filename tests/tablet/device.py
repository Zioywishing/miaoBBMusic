"""Extra tablet lifecycle tests. No global audio event if another media app is active."""
import time

from probe import ACTIVITY, PACKAGE, adb, check, focused, hits, key, read, record, start, tap, wait
from suite import play_paused


def rotate():
    focused()
    # Only an already locked, dedicated landscape test session can run this case.
    if adb("shell", "wm", "user-rotation") != "lock 1":
        raise RuntimeError("Requires a landscape-locked tablet test session")
    before = check("rotation-start", frame=True, paused=True)
    try:
        adb("shell", "wm", "user-rotation", "lock", "0")
        wait(lambda s: s["height"] > s["width"], timeout=7, quiet=.8)
        check("portrait", "detail", paused=True, frame=True, shot=True,
              pred=lambda s: s["part"] == before["part"] and abs(s["position"]-before["position"]) < 1100)
    finally:
        adb("shell", "wm", "user-rotation", "lock", "1")
    wait(lambda s: s["width"] > s["height"], timeout=7, quiet=.8)
    check("landscape-restored", "detail", frame=True, paused=True, shot=True,
          pred=lambda s: s["part"] == before["part"] and abs(s["position"]-before["position"]) < 1100)


def media(button):
    # The monitor is a per-tag controller. Reject duplicate or mismatching packages.
    sessions = adb("shell", "cmd media_session list-sessions")
    matched = [l for l in sessions.splitlines() if "MiaoBili LIM" in l]
    assert button in ("play", "pause")
    if len(matched) == 1 and PACKAGE in matched[0]:
        adb("shell", f"printf '{button}\\nq\\n' | cmd media_session monitor 'MiaoBili LIM'")
    else:
        result = adb("shell", "am", "instrument", "-w", "-e", "operation", button,
                     "com.miaobili.lim.imeprobe/.FixtureTransport")
        if f"LIM fixture {button} dispatched" not in result:
            raise RuntimeError(f"No unique fixture media session ({result})")
    record("transport", op=button)
    time.sleep(.8)


def lifecycle():
    start()
    play_paused()
    rotate()
    tap("player.toggle")
    before = check("before-background", frame=True, paused=False)
    key("HOME", delay=1.5)
    try:
        # No screenshot while another app is in the foreground.
        media("pause")
        paused = wait(lambda s: s["paused"] and s["position"] > before["position"] + 500)
        record("pass", name="background-pause", state=paused)
        media("play")
        resumed = wait(lambda s: not s["paused"] and s["position"] > paused["position"] + 400)
        record("pass", name="background-play", state=resumed)
    finally:
        adb("shell", "am", "start", "-W", "-n", ACTIVITY)
        # MIUI focuses the task before the launcher animation has released input.
        time.sleep(.65)
    restored = check("foreground-video", "detail", paused=False, frame=True,
                     pred=lambda s: s["position"] > before["position"] + 800)
    if not hits(restored, "player.toggle"):
        tap("player.controls")
    tap("player.toggle")
    check("lifecycle-end", "detail", paused=True, frame=True, shot=True)
    record("pass-group", name="lifecycle")


if __name__ == "__main__":
    lifecycle()
