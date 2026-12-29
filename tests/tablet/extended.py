"""Additional Android checks on a new fixture session with default settings."""
from probe import adb, ACTIVITY, check, focused, hits, key, read, record, start, tap
from probe import hold_tile
from suite import nav, play_paused, ready_sec


def burst():
    """Exercise sub-transition navigation and check interactive recovery."""
    base = read()
    actions = []
    for dest in ("settings", "home", "search", "history", "favorites", "search", "home"):
        _, _, x, y, *_ = [row for row in hits(base, "go."+dest) if row[3] <= 100][-1]
        actions.append((dest, x, y))
    guard = "dumpsys window | grep -F mCurrentFocus | grep -qF '" + ACTIVITY + "' || exit 73"
    focused()
    adb("shell", "; ".join(f"{guard}; input tap {x} {y}" for _, x, y in actions))
    for dest, x, y in actions:
        record("input", action="go." + dest, op=f"tap {x} {y}", batch=True)
    check("fast-nav-home", "home", modal="", busy=False, has="go.detail", shot=True)
    nav("search")
    check("fast-nav-search", "search", has="ui.focus", busy=False)
    nav("home")
    check("fast-nav-return", "home", has="go.detail", busy=False)


def close_panel():
    if read()["modal"]:
        key()
    check("clear-stage", "detail", modal="", frame=True, paused=True)


def media_modes():
    start()
    burst()
    play_paused()
    tap("player.scrub", delay=.65)
    anchor = check("before-listening", frame=True, paused=True,
                   pred=lambda s: abs(s["position"] - 36000) < 1800)
    tap("player.fullscreen", delay=.5)
    tap("player.more")
    tap("player.audioFocus", True)
    check("listening-on", "detail", audioOnly=True, paused=True, shot=True)
    if not read()["modal"]:
        tap("player.more")
    tap("player.audioFocus", False, delay=.5)
    check("listening-off", audioOnly=False, paused=True, frame=True, shot=True,
          pred=lambda s: abs(s["position"] - anchor["position"]) < 1000)
    close_panel()
    ready_sec("quality", "player.quality")
    tap("player.quality", 64, delay=.65)
    check("change-quality", frame=True, paused=True, quality=64,
          pred=lambda s: abs(s["position"] - anchor["position"]) < 1200)
    close_panel()
    ready_sec("sleep", "player.timer")
    tap("player.timer", 15)
    check("timer-set", modal="", frame=True, paused=True)
    ready_sec("sleep", "player.timer")
    tap("player.timer", 0)
    check("timer-stopped", modal="", frame=True, paused=True)
    ready_sec("queue", "queue.autoNext")
    tap("queue.autoNext", {"enabled": True})
    check("auto-next-on", pred=lambda s: hits(s, "queue.autoNext", {"enabled": False}))
    tap("queue.autoNext", {"enabled": False})
    check("auto-next-off", pred=lambda s: hits(s, "queue.autoNext", {"enabled": True}))
    tap("confirm.queue.clear")
    check("queue-clear-dialog", modal="confirm", queue=1, shot=True)
    key()
    check("queue-clear-cancel", queue=1, frame=True)
    close_panel()
    key(delay=.5)
    key(delay=.6)
    check("mini-before-enqueue", "home", has="go.player", queue=1)
    hold_tile(i=1)
    tap("queue.insertNext")
    check("insert-next", "home", queue=2, has="go.player")
    tap("go.player", delay=.65)
    check("stage-with-two", "detail", queue=2, frame=True, paused=True,
          pred=lambda s: abs(s["position"]-anchor["position"]) < 1200)
    tap("player.fullscreen", delay=.5)
    ready_sec("queue", "queue.remove")
    tap("queue.remove", {"index": 1})
    check("remove-next", queue=1, frame=True, paused=True)
    record("pass-group", name="media-modes")


def fallback():
    """The offline gateway intentionally lacks remote thumbnail files."""
    start()
    check("unavailable-images", "home", has="go.detail", busy=False, shot=True,
          pred=lambda s: s["images"] > 0 and s["bound"] == 0)
    play_paused()
    check("fallback-still-plays", frame=True, paused=True, shot=True)
    key(delay=.5)
    check("fallback-back", "home", has="go.player", paused=True, shot=True)
    tap("player.close")
    check("fallback-close", "home", has="go.detail", video=False)
    record("pass-group", name="fallback")


if __name__ == "__main__":
    media_modes()
