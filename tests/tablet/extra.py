"""Additional test-only state coverage. Requires settings from accept.py."""
import time
from probe import check, hits, key, read, record, send, start, swipe, tap, text, wait
from suite import nav, play_paused, ready_sec
from flows import change, controls


def more():
    nav("home")
    play_paused()
    tap("menu", lambda v: "ui.detailLater" in v)
    check("detail-more", modal="menu", has="watchLater.remove", shot=True)
    key()
    tap("watch.tab", {"tab": "related"})
    check("detail-related", "detail", has="go.detail", shot=True)
    tap("player.toggle")
    time.sleep(2.8)
    check("detail-controls-auto-hide", frame=True, paused=False,
          pred=lambda s: not hits(s, "player.toggle"), shot=True)
    tap("player.controls")
    check("detail-controls-tap-show", has="player.toggle")
    tap("player.toggle")
    key(delay=.5)
    tap("player.close")
    nav("settings")
    check("settings-navigation", "settings", has="settings.update", shot=True)


def signed_out():
    nav("settings")
    tap("confirm.auth.logout")
    tap("ui.submit", delay=.35)
    tap("replace.search")
    check("search-empty-signed-out", "search", auth=False, shot=True)
    tap("ui.focus")
    text("live")
    check("search-suggestions", "search", suggestions=3, editing=True, shot=True)
    key("ENTER", delay=.65)
    check("search-results-signed-out", "search", has="go.detail", auth=False, shot=True)
    tap("go.detail", delay=.65)
    check("detail-signed-out", "detail", frame=True, auth=False)
    key(delay=.48)
    check("search-return", "search", has="go.detail", shot=True)
    if hits(read(), "player.close"):
        tap("player.close")
    for route in ("home", "ranking", "following", "messages", "history", "favorites", "settings"):
        nav(route)
        check(route + "-signed-out", route, auth=False, shot=True)
        if route in ("favorites", "history"):
            tap("replace." + route, {"tab": "cloud"})
            check(route + "-cloud-signed-out", route, auth=False, shot=True)
    tap("replace.login")
    check("signed-back-in", "search", auth=True, timeout=12)


if __name__ == "__main__":
    more()
    signed_out()


def gestures():
    """Start in landscape on a signed-in home with the synthetic 72 second clip."""
    import concurrent.futures
    from probe import record
    start()
    tap("go.detail", delay=.65)
    check("gesture-playback", "detail", frame=True, paused=False, speed=1)
    _, _, x, y, width, h = hits(read(), "player.controls")[0]
    # Keep a real touch down while reading a second, read-only ADB channel.
    with concurrent.futures.ThreadPoolExecutor(1) as pool:
        holding = pool.submit(send, "swipe", x, y, x, y, 1800)
        check("press-and-hold", speed=2, paused=False, timeout=2.4)
        holding.result()
    check("press-release", speed=1, paused=False, frame=True)
    controls()
    tap("player.toggle")
    paused = check("paused-to-seek", frame=True, paused=True)
    delta = width // 6
    # Pausing adds a central play button, which must not start a seek.
    # Use the current, unobstructed stage hit for the horizontal swipe.
    _, _, sx, sy, _, _ = hits(paused, "player.controls")[0]
    swipe(sx, sy, sx + delta, sy, 380)
    check("horizontal-seek", "detail", paused=True, frame=True, shot=True,
          pred=lambda s: abs((s["position"] - paused["position"])-20000) < 1200)
    volume = read()["volume"]
    step = -1 if volume < .45 else 1
    vx = x + width // 4
    swipe(vx, y, vx, y + step * (h // 5), 400)
    check("inline-vertical-no-volume", frame=True, pred=lambda s: abs(volume - s["volume"]) < .01)
    tap("player.fullscreen", delay=.5)
    check("gesture-fullscreen", full=True, frame=True)
    _, _, fx, fy, fw, fh = hits(read(), "player.controls")[0]
    # The probe returns a hittable point, not necessarily the centre.
    # A central play button can displace fx to the left-hand brightness zone.
    fvx = read()["width"] * 3 // 4
    swipe(fvx, fy, fvx, fy + step * (fh // 5), 400)
    check("vertical-volume", full=True, frame=True, pred=lambda s: abs(volume - s["volume"]) > .15)
    swipe(fvx, fy, fvx, fy - step * (fh // 5), 400)
    check("volume-return", full=True, pred=lambda s: abs(volume - s["volume"]) < .04)
    tap("player.controls", delay=.4)
    tap("player.lock", delay=.4)
    check("screen-locked", full=True, pred=lambda s: s["locked"])
    key(delay=.45)
    check("locked-blocks-back", full=True, pred=lambda s: s["locked"])
    tap("player.lock", delay=.4)
    check("screen-unlocked", full=True, pred=lambda s: not s["locked"])
    key(delay=.55)
    check("gesture-return", full=False, paused=True, frame=True)
    record("pass-group", name="gestures")
