"""Interaction groups for the tablet acceptance suite. No route injection."""
import time
from probe import (check, describe, hits, hold_tile, key, point, read, send, swipe, tap, text, wait)
from suite import nav, play_paused, ready_sec


def change(area, select, value, *, shot=False, action=None):
    tap(action or "replace." + area, {select: value})
    return check(area + "-" + str(value), area, busy=False,
                 pred=lambda s: (s["params"] or {}).get(select) == value, shot=shot)


def browse():
    nav("home")
    s = check("home-covers", "home", has="go.detail", shot=True)
    if s["bound"] > 0:
        offset = lambda s: s["scroll"]["page"][0][1]
        swipe(1420, 1310, 1420, 559)
        check("home-fling-up", pred=lambda v: offset(v) > 0 and v["bound"] >= 4)
        swipe(1520, 590, 1520, 1400)
        check("home-fling-return", pred=lambda v: offset(v) < .5 and v["bound"] >= 4)
    hold_tile()
    check("home-menu", modal="menu", has="queue.insertNext", shot=True)
    key("DPAD_DOWN")
    check("menu-key-focus", pred=lambda s: s["focus"] and s["focus"][0] == "queue.insertNext")
    key("DPAD_UP")
    check("menu-key-wrap", pred=lambda s: s["focus"] and s["focus"][0] == "blocklist.addUp")
    key("ESCAPE")
    change("home", "category", "popular")
    change("home", "category", "rcmd")
    nav("ranking")
    check("ranking", "ranking", has="ui.playChart", shot=True)
    change("ranking", "board", "weekly", shot=True)
    if hits(read(), "menu"):
        tap("menu")
        check("weekly-selector", modal="menu", has="replace.ranking")
        key()
    for board in ["precious", "rank_all", "rank_anime", "rank_game", "rank_knowledge", "rank_tech"]:
        change("ranking", "board", board)
    nav("search")
    check("search-discovery", "search", has="ui.focus", shot=True)
    tap("ui.focus")
    text("live")
    check("search-typed", "search", editing=True, length=4, shot=True)
    key("ENTER", delay=.65)
    check("search-results", "search", has="go.detail", editing=False, shot=True)
    change("search", "order", "click")
    for tab in ["bangumi", "ft", "live", "user"]:
        change("search", "tab", tab, shot=True)
    tap("go.space")
    check("space", "space", has="go.space", shot=True)
    for tab in ["followers", "followings"]:
        change("space", "tab", tab, action="go.space", shot=True)
        key()
        check("back-" + tab, "space", has="replace.space")
    for tab in ["collections", "favorites", "dynamics", "coins", "likes"]:
        change("space", "tab", tab)
    nav("following")
    check("following", "following", has="go.detail", shot=True)
    nav("messages")
    check("messages", "messages", has="go.detail", shot=True)
    tap("go.detail", {"autoReply": True})
    check("messages-reply-jump", "detail", editing=True, modal="input", shot=True)
    for _ in range(2):
        if read()["modal"] == "input":
            key(delay=.45)
    check("messages-reply-cancel", "detail", modal="", editing=False, has="watch.compose")
    if hits(read(), "watch.threadBack"):
        key(delay=.45)
    key(delay=.45)
    check("messages-return", "messages", has="go.detail")
    for tab in ("at", "like", "system"):
        change("messages", "tab", tab)
    nav("downloads")
    check("downloads", "downloads", has="replace.downloads", shot=True)
    change("downloads", "tab", "active")
    nav("history")
    check("history", "history", shot=True)
    change("history", "tab", "cloud", shot=True)
    nav("favorites")
    check("favorites", "favorites", has="input.favorite.createFolder", shot=True)
    change("favorites", "tab", "cloud", shot=True)
    tap("replace.later")
    check("watch-later", "later", has="go.detail", shot=True)
    change("favorites", "tab", "pgc", shot=True)
    change("favorites", "tab", "timeline", shot=True)


def playback():
    nav("home")
    play_paused()
    tap("player.more")
    check("player-inline-settings", modal="drawer.", full=False, shot=True)
    key()
    tap("player.fullscreen", delay=.46)
    check("player", "detail", full=True, has="player.scrub", shot=True)
    tap("player.more")
    check("player-options", modal="drawer.", full=True, shot=True)
    for section, target in [
        ("plugins", "extension.open"), ("tracks", None), ("loop", "queue.loopA"),
        ("sleep", "player.timer"), ("danmaku", None), ("queue", "queue.play"),
        ("quality", "player.quality"), ("audio", "player.audioQuality"),
        ("speed", "player.speed"), ("settings", "ui.params"),
        ("download", "player.downloadBatch"), ("info", None)
    ]:
        ready_sec(section, target)
        if section == "settings":
            tap("ui.params", {"mirrorHorizontal": True})
            check("video-mirror", pred=lambda s: s["params"].get("mirrorHorizontal") is True)
            tap("ui.params", {"mirrorHorizontal": False})
            tap("ui.params", {"aspectRatio": "fill"})
            check("aspect-fill", pred=lambda s: s["params"].get("aspectRatio") == "fill")
            tap("ui.params", {"aspectRatio": "fit"})
        if section == "speed":
            tap("player.speed", 1.5)
            check("set-speed", speed=1.5)
            if not read()["modal"]:
                ready_sec("speed", "player.speed")
            tap("player.speed", 1.0)
            check("reset-speed", speed=1.0)
        if read()["modal"]:
            key()
        check("exit-" + section, full=True, modal="", frame=True)
    key(delay=.5)
    check("player-return", "detail", full=False, frame=True, shot=True)
    tap("player.scrub", delay=.55)
    landing = check("scrub-midpoint", paused=True, pred=lambda s: abs(s["position"]-36_000) < 2_000)
    key(delay=.55)
    check("mini", "home", has="go.player", video=True, shot=True)
    tap("go.player", delay=.6)
    check("mini-restore", "detail", frame=True, paused=True,
          pred=lambda s: abs(landing["position"]-s["position"]) < 1_200)
    key(delay=.5)
    tap("player.close")
    check("close-mini", "home", video=False)


def library():
    nav("favorites")
    check("local-folder-list", "favorites", has="input.favorite.createFolder")
    tap("input.favorite.createFolder")
    check("favorites-create", modal="input", editing=True, shot=True)
    text("TabletA")
    tap("ui.submit", delay=.65)
    check("local-folder-added", "favorites", busy=False, modal="", shot=True)
    nav("home")
    play_paused()
    tap("go.favorites", delay=.6)
    check("favorites-select", "favorites", has="favorite.applySelection",
          pred=lambda s: len(hits(s, "ui.params")) == 2, shot=True)
    tap("ui.params", i=0, delay=.04)
    tap("ui.params", i=1, delay=.04)
    tap("favorite.applySelection", delay=.65)
    check("favorite-saved", "detail", frame=True)
    tap("go.favorites")
    check("favorites-reopen", "favorites", has="favorite.applySelection", shot=True)
    key()
    nav("favorites")
    check("favorites-filled", "favorites", has="ui.playAll", shot=True)
    if hits(read(), "player.close"):
        tap("player.close")
    nav("history")
    check("history-played", "history", has="go.detail", shot=True)
    nav("home")


def controls():
    if not hits(read(), "player.fullscreen"):
        tap("player.controls")


def live():
    nav("live")
    lobby = check("live", "live", has="go.live", shot=True)
    lobby = change("live", "tab", "popular", shot=True)
    rooms = list(dict.fromkeys(t[1]["roomId"] for t in hits(lobby, "go.live")
                               if t[1] and "roomId" in t[1]))
    assert len(rooms) >= 2
    for index, room in enumerate(rooms[:3]):
        tap("go.live", {"roomId": room}, delay=.75)
        check(f"room-{index}", "live", live=True, frame=True, shot=True)
        if index == 0:
            for menu, choice in [("line", 1), ("quality", 400)]:
                controls()
                tap("player.more", menu)
                check(f"live-{menu}-menu", has="player." + menu, modal="drawer." + menu, shot=True)
                tap("player." + menu, choice, delay=.7)
                check(f"live-{menu}-changed", "live", modal="", live=True, frame=True, **{menu: choice})
            controls()
            tap("player.fullscreen", delay=.5)
            check("live-full", full=True, live=True, frame=True, shot=True)
            controls()
            tap("player.more", "line")
            check("live-full-line", has="player.line", full=True, shot=True)
            tap("player.line", 2, delay=.7)
            check("live-full-switched", full=True, line=2, frame=True, modal="")
            key(delay=.55)
            check("live-inline", "live", full=False, frame=True, live=True)
        key(delay=.48)
        check(f"room-back-{index}", "live", has="go.live")
        if hits(read(), "player.close"):
            tap("player.close")
    nav("home")


def guest():
    nav("settings")
    tap("confirm.auth.logout")
    check("logout-confirm", modal="confirm", has="ui.submit", shot=True)
    tap("ui.submit", delay=.35)
    check("login", "login", auth=False, shot=True)
    check("login-return", "search", auth=True, shot=True, timeout=12)


def detail():
    nav("home")
    play_paused()
    tap("ui.params", {"expandedInfo": True})
    check("description-expanded", "detail", pred=lambda s: s["params"].get("expandedInfo"), shot=True)
    tap("ui.params", {"expandedInfo": False})
    tap("menu", lambda v: v == ["ui.params", "ui.params"])
    tap("ui.params", {"commentSort": "time"})
    check("comments-latest", "detail", has="watch.thread",
          pred=lambda s: s["params"].get("commentSort") == "time", shot=True)
    tap("watch.thread")
    check("thread", "detail", has="watch.threadBack", shot=True)
    key(delay=.5)
    check("comments-return", "detail", paused=True, frame=True, has="watch.tab")
    ready_sec("tracks", None, inline=True, name="subtitles")
    if not hits(read(), "player.seek"):
        tap("tracks.lines")
    check("cues", has="player.seek", shot=True)
    tap("player.seek", i=1)
    check("seek-cue", frame=True, pred=lambda s: 4600 < s["position"] < 6300)
    for _ in range(3):
        if read()["modal"]:
            key(delay=.4)
    tap("watch.tab", {"tab": "queue"})
    check("chapters", "detail", has="queue.loopRange", shot=True)
    tap("ui.params", {"watchQueue": "parts"})
    check("parts", "detail", has="replace.detail", shot=True)
    tap("replace.detail", {"partId": "1001"}, delay=.75)
    s = check("switch-part", "detail", frame=True, pred=lambda s: str(s["part"]) == "1001",
              shot=True)
    if not s["paused"]:
        tap("player.toggle")
    tap("player.fullscreen", delay=.5)
    ready_sec("download", "player.downloadBatch", name="download-part")
    tap("player.downloadBatch", delay=1.4)
    if read()["modal"]:
        key()
    if read()["full"]:
        key(delay=.5)
    nav("downloads")
    check("downloaded", "downloads", has="play", shot=True)
    if hits(read(), "player.close"):
        tap("player.close")
    tap("play", {"partId": "1001"}, delay=.75)
    check("offline-video", "detail", offline=True, frame=True,
          pred=lambda s: str(s["part"]) == "1001", shot=True)
    nav("home")
    if hits(read(), "player.close"):
        tap("player.close")
