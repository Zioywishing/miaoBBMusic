"""Run in order on a clean, signed-in synthetic fixture. See README.md."""
import sys
import time

from probe import (ACTIVITY, OUT, PACKAGE, adb, check, describe, focused, hits,
                   key, point, read, record, send, start, swipe, tap, text, wait)


def scroll_to(name, props=None, attempts=6, lane="page"):
    for _ in range(attempts):
        s = read()
        valid = [t for t in hits(s, name, props) if 195 < t[3] < s["height"] - 55]
        if valid:
            return valid[0]
        offsets, extent = s["scroll"][lane]
        if offsets[1] >= extent[1] - .5:
            break
        swipe(1518, 1390, 1518, 686, 475)
    describe(read())
    raise AssertionError(f"Row not reachable: {name} {props}")


def toggle_setting(k, value=True):
    if read()["settings"].get(k) != value:
        _, _, x, y, _, _ = scroll_to("settings.update", {k: value})
        send("tap", x, y, label=k)
    check(f"set-{k}-{int(value)}", "settings", pred=lambda s: s["settings"].get(k) == value)


def rail_targets(state, dest):
    # Use the home button's column. In-page links share the same actions.
    home = hits(state, "go.home")
    return [t for t in hits(state, "go." + dest) if home and t[2] == home[0][2]]


def nav(dest):
    name = "go." + dest
    # Search and detail views cover the dock. Return via the actual host
    # back path before trying to change primary tabs.
    for _ in range(10):
        state = read()
        if rail_targets(state, "home"):
            break
        if hits(state, "ui.cancelSearch"):
            tap("ui.cancelSearch", delay=.45)
        else:
            key(delay=.45)
    if dest in ("settings", "history", "favorites", "downloads", "space", "later"):
        if not rail_targets(read(), dest):
            nav("me")
            wait(lambda s: s["route"] == "me" and hits(s, name), desc=name)
            tap(name)
            return
    option = lambda s: rail_targets(s, dest)
    node = option(wait(option, desc=name))[-1]
    send("tap", *node[2:4], label=name, delay=.32)


def section(name):
    node = scroll_to("go.settings", {"section": name})
    send("tap", *node[2:4], label="settings." + name, delay=.45)
    return check("section-" + name, "settings", busy=False,
                 pred=lambda s: s["params"].get("section") == name)


def queue_setup():
    if not read()["settings"]["enablePlayQueue"]:
        nav("settings")
        check("settings", "settings", has="confirm.auth.logout")
        section("playback")
        toggle_setting("enablePlayQueue")
        nav("home")
        check("queue-home", "home", ready=True, has="go.detail")


def setup():
    start()
    check("home", "home", auth=True, has="go.detail", shot=True)
    nav("search")
    check("search-empty", "search", has="ui.focus", length=0, shot=True)
    nav("settings")
    check("settings", "settings", has="confirm.auth.logout", shot=True)
    section("appearance")
    tap("settings.update", {"themeMode": "dark"})
    check("settings-dark", "settings", has="settings.update", shot=True,
          pred=lambda s: hits(s, "settings.update", {"themeMode": "light"}))
    nav("home")
    check("home-dark", "home", has="go.detail", shot=True)
    nav("search")
    check("search-empty-dark", "search", length=0, shot=True)
    nav("settings")
    section("appearance")
    tap("settings.update", {"themeMode": "light"})
    key(delay=.45)
    section("shortcuts")
    check("settings-keys", "settings", shot=True, has="back",
          pred=lambda s: s["params"].get("section") == "shortcuts")
    key(delay=.45)
    # Verify each primary tab is exposed by the dock itself. Settings now
    # groups the switches by section instead of showing one flat accordion.
    section("content")
    for k in ("showHomeCategories", "showSearchDiscovery", "showVideoChapters"):
        toggle_setting(k)
    check("settings-middle", "settings", shot=True)
    key(delay=.45)
    section("playback")
    for k in ("enablePlayQueue", "showDanmaku", "showSubtitles"):
        toggle_setting(k)
    check("settings-playback", "settings", shot=True)
    key(delay=.45)
    scroll_to("go.plugins")
    check("settings-storage", "settings", has="go.plugins", shot=True)
    tap("go.plugins")
    check("plugins", "plugins", has="extension.refresh", shot=True)
    # A stock 0.2 host has no effects. A populated fixture can also open an installed package.
    if hits(read(), "go.plugin"):
        target = hits(read(), "go.plugin")[0][1]
        scroll_to("go.plugin", target)
        tap("go.plugin", target)
        check("plugin-detail", "plugin", has="extension.refresh", shot=True)
        key()
        check("plugins-return", "plugins", pred=lambda s: hits(s, "go.plugin", target))
    nav("home")
    home = check("home-categories", "home", has="replace.home", shot=True)
    for name in ("home", "following", "messages", "me", "search"):
        assert rail_targets(home, name), name


def ready_sec(section, expected, *, inline=False, name=None):
    if not read()["modal"]:
        tap("player.more")
    wait(lambda s: s["modal"] == "drawer.", desc="player options")
    for _ in range(4):
        opts = hits(read(), "player.more", section)
        if opts and opts[-1][5] > 50:
            break
        if inline:
            swipe(1213, 946, 1213, 473, 380)
        else:
            swipe(2082, 1335, 2082, 460, 430)
    tap("player.more", section)
    return check(name or "player-" + section, modal="drawer." + section,
                 has=expected, shot=True)


def play_paused():
    tap("go.detail", delay=.45)
    state = check("detail-start", "detail", frame=True, paused=False)
    if not hits(state, "player.toggle"):
        tap("player.controls", delay=.55)
    check("detail-playing", "detail", frame=True, paused=False, has="player.toggle")
    tap("player.toggle")
    check("detail-paused", "detail", frame=True, paused=True, shot=True)


def open_extension(plugin):
    if read()["modal"] != "drawer.plugins":
        ready_sec("plugins", "extension.open")
    tap("extension.open", {"id": plugin})
    return check("open-" + plugin, modal="drawer.extension", shot=True)


def item(s, plugin):
    return next(row for row in s["extensions"] if row["id"] == plugin)


def enable(plugin):
    s = open_extension(plugin)
    if not item(s, plugin)["enabled"]:
        tap("confirm.extension.enable")
        check("confirm-" + plugin, modal="confirm", has="ui.submit")
        tap("ui.submit", delay=.7)
    return check("connected-" + plugin, pred=lambda s: item(s, plugin)["connected"]
                 and item(s, plugin)["ready"] and bool(hits(s, "slider")), timeout=15, shot=True)


def disable(plugin):
    if read()["modal"] != "drawer.extension":
        open_extension(plugin)
    tap("extension.disable")
    check("disabled-" + plugin, pred=lambda s: not item(s, plugin)["enabled"])


def separation():
    plugin = "dev.miaobili.separation"
    start()
    play_paused()
    tap("player.fullscreen", delay=.5)
    enable(plugin)
    s = check("first-window", pred=lambda s: (item(s, plugin)["windowsReady"] or 0) > 0,
              timeout=55, shot=True)
    print(item(s, plugin))
    tap("player.toggle")
    s = check("separation-audible-path", paused=False, frame=True, timeout=35,
              pred=lambda s: (item(s, plugin)["changedFrames"] or 0) > 10_000, shot=True)
    print(item(s, plugin))


if __name__ == "__main__":
    for group in sys.argv[1:]:
        {"setup": setup, "separation": separation}[group]()
