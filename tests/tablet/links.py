"""Follow video links through the real Android search field and mini player."""
from probe import check, hits, key, read, record, send, start, tap, text
from suite import nav


def edit(value):
    if hits(read(), "ui.clear"):
        tap("ui.clear", delay=.45)
    if not read()["editing"]:
        tap("ui.focus")
    check("empty-draft", "search", length=0, editing=True)
    text(value)
    check("filled-draft", "search", length=len(value), editing=True)


def main():
    start()
    nav("search")
    edit("live")
    key("ENTER", delay=.6)
    results = check("search-covers", "search", busy=False, has="go.detail", shot=True)
    # Four rows of filters follow the tabs. Each row omits the selected chip.
    if not hits(results, "replace.search", {"tab": "video"}):
        tap("ui.params", delay=.5)
        results = check("filters-expanded", "search", has="replace.search",
                        pred=lambda s: bool(hits(s, "replace.search", {"tab": "video"})))
    chips = hits(results, "replace.search", {"tab": "video"})
    by_y = sorted(set(y for _, _, _, y, _, _ in chips))
    durations = sorted((row for row in chips if row[3] == by_y[1]), key=lambda t: t[2])
    assert len(durations) == 4
    send("tap", *durations[1][2:4], label="duration-10-to-30", delay=.6)
    check("search-no-results", "search", busy=False, has="replace.search", shot=True,
          pred=lambda s: not hits(s, "go.detail"))
    edit("BV16s411j727")
    check("search-jump", "search", editing=True, has="go.detail", suggestions=0, shot=True)
    url = "https://www.bilibili.com/video/BV1FIXTURE001"
    for suffix, position, label in [("?t=17", 17000, "timestamp"), ("", 17000, "no-seek"),
                                    ("?t=0", 0, "explicit-zero")]:
        edit(url + suffix)
        check("preview-" + label, "search", has="go.detail", suggestions=0)
        key("ENTER", delay=.65)
        ready = check("frame-" + label, "detail", frame=True)
        if not hits(ready, "player.toggle"):
            tap("player.controls", delay=.55)
        check("opened-" + label, "detail", frame=True, has="player.toggle")
        if not read()["paused"]:
            tap("player.toggle")
        check("paused-" + label, "detail", frame=True, paused=True, shot=True,
              pred=lambda s: position - 400 <= s["position"] < position + 3000)
        key(delay=.5)
        check("return-" + label, "search", has="go.player", paused=True)
    tap("player.close")
    check("closed-link", "search", video=False)
    record("pass-group", name="links")


if __name__ == "__main__":
    main()
