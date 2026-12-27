"""The 360 dpi tablet, with synthetic comments and a local video. Use run.sh watch."""
import time
from probe import PACKAGE, adb, check, hits, key, read, record, start, swipe, tap, text, wait


def check_page(name, **kwargs):
    return check(name, "detail", **kwargs)


def main():
    if PACKAGE != "com.miaobili.lim.fixtures":
        raise RuntimeError("Requires the offline fixture host")
    start()
    tap("go.detail", delay=1)
    check_page("start", frame=True, has="watch.thread", shot=True)
    swipe(2110, 1250, 2110, 350, 550, .8)
    pinned = check_page("sticky", shot=True)
    position = pinned["scroll"]["watch-side-comments"][0][1]
    assert position > 105

    for name, lane in (("queue", "queue"), ("related", "browse"), ("comments", "comments")):
        tap("watch.tab", {"tab": name}, delay=.48)
        state = check_page(name, shot=name != "comments")
        assert abs(state["scroll"]["watch-side-" + lane][0][1] - position) < .1

    tap("menu", lambda items: items == ["ui.params", "ui.params"], delay=.4)
    check_page("sort", modal="menu", shot=True)
    tap("ui.params", {"commentSort": "time"}, delay=.65)
    check_page("latest", has="watch.thread", pred=lambda s: s["params"]["commentSort"] == "time")
    tap("watch.thread", i=-1, delay=.7)
    check_page("thread", has="watch.threadBack", shot=True)
    tap("watch.compose", i=1, delay=.9)
    text("sky")
    check_page("reply", editing=True, length=3, shot=True)
    tap("watch.grid", delay=.9)
    tap("watch.emote", {"id": 101})
    tap("watch.emote", {"id": 102}, delay=.5)
    check_page("faces", editing=True, length=18, shot=True,
               pred=lambda s: s["bound"] == s["images"])
    tap("watch.erase")
    check_page("erase", length=9)
    tap("watch.package", 1, delay=.4)
    check_page("kaomoji", pred=lambda s: hits(s, "watch.emote", {"id": 2185}))
    tap("watch.grid", i=-1, delay=.9)
    key("DEL", delay=.45)
    check_page("ime-erase", length=3)
    key(delay=.8)
    check_page("draft", modal="", editing=False, shot=True)
    tap("watch.compose", i=1, delay=.85)
    check_page("restore-draft", length=3)
    key(delay=.8)
    tap("watch.threadBack", delay=.5)
    state = check_page("back", has="watch.tab")
    assert abs(state["scroll"]["watch-side-comments"][0][1] - position) < .1

    try:
        adb("shell", "wm user-rotation lock 0")
        wait(lambda s: s["height"] > s["width"], quiet=1)
        check_page("portrait", has="watch.compose")
        tap("watch.compose", i=0, delay=1)
        text("wind")
        state = check_page("phone-keyboard", editing=True, length=4, shot=True)
        send = hits(state, "watch.send")[0][2:4]
        tap("watch.grid", delay=.9)
        tap("watch.emote", {"id": 101}, delay=.55)
        state = check_page("phone-emoji", length=10, shot=True)
        assert hits(state, "watch.send")[0][2:4] == send
        # Tap the text itself, not the keyboard icon.
        tap("watch.grid", i=0, delay=1)
        state = check_page("phone-text", editing=True, shot=True)
        assert hits(state, "watch.send")[0][2:4] == send
        tap("watch.send", delay=.8)
        check_page("sent", modal="", editing=False)
        tap("watch.compose", i=0, delay=.85)
        check_page("empty", length=0)
        key(delay=.8)
        key(delay=.9)
        check("exit", "home")
    finally:
        adb("shell", "wm user-rotation lock 1")
        time.sleep(.5)
    record("pass-group", name="watch")


if __name__ == "__main__":
    main()
