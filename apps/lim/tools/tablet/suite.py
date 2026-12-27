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


def nav(dest):
    name = "go." + dest
    # Same label can occur in page content, the logo and the nav bar.
    option = lambda s: [t for t in hits(s, name) if t[3] <= 100]
    node = option(wait(option, desc=name))[-1]
    send("tap", *node[2:4], label=name, delay=.32)


def setup():
    start()
    check("home", "home", auth=True, has="go.detail", shot=True)
    nav("search")
    check("search-empty", "search", has="ui.focus", length=0, shot=True)
    nav("settings")
    check("settings", "settings", has="confirm.auth.logout", shot=True)
    tap("settings.update", {"themeMode": "dark"})
    check("settings-dark", "settings", has="settings.update", shot=True,
          pred=lambda s: hits(s, "settings.update", {"themeMode": "light"}))
    nav("home")
    check("home-dark", "home", has="go.detail", shot=True)
    nav("search")
    check("search-empty-dark", "search", length=0, shot=True)
    nav("settings")
    tap("settings.update", {"themeMode": "light"})
    tap("ui.params", {"shortcutsOpen": True})
    check("settings-keys", "settings", shot=True,
          pred=lambda s: hits(s, "ui.params", {"shortcutsOpen": False}))
    tap("ui.params", {"shortcutsOpen": False})
    tap("ui.params", {"navOpen": True})
    for k in ("Following", "Ranking", "Live", "Messages", "Downloads"):
        toggle_setting("show" + k + "Nav")
    for k in ("showHomeCategories", "showSearchDiscovery", "showVideoChapters",
              "showDanmaku", "showSubtitles"):
        toggle_setting(k)
        if k in ("showHomeCategories", "showDanmaku"):
            check("settings-middle" if k == "showHomeCategories" else "settings-playback",
                  "settings", shot=True)
    scroll_to("go.plugins")
    check("settings-storage", "settings", has="go.plugins", shot=True)
    tap("go.plugins")
    check("plugins", "plugins", has="extension.refresh", shot=True)
    # A loaded MBX collection can push the built-in effects below the fold.
    scroll_to("go.plugin", {"id": "org.miaobb.equalizer"})
    tap("go.plugin", {"id": "org.miaobb.equalizer"})
    check("plugin-equalizer", "plugin", has="ui.effect", shot=True)
    key()
    # Back restores the scroll offset, so the header may now be off-screen.
    check("plugins-return", "plugins", pred=lambda s: hits(
        s, "go.plugin", {"id": "org.miaobb.equalizer"}))
    nav("home")
    check("home-categories", "home", has="replace.home", shot=True)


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
