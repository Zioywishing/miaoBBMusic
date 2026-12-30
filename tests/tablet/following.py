"""Synthetic account only. Check independent filters, receipt and video chrome."""
import time
from probe import check, hits, record, send, start, tap


def one_back(state):
    return len(hits(state, "back")) == 1


def main():
    start()
    tap("go.following")
    first = check("video-filter", "following", ready=True, has="go.space")
    epoch = first["portalEpoch"]
    assert epoch > 0

    def rail(state):
        # Author links in posts have the same action and can precede the rail.
        anchor, = hits(state, "go.space", {"tab": "followings", "standalone": True})
        return [t[2:] for t in hits(state, "go.space")
                if (t[3], t[5]) == (anchor[3], anchor[5])][:3]

    baseline = rail(first)
    assert len(baseline) == 3
    for kind in ("all", "draw", "video"):
        tap("replace.following", {"feedType": kind})
        filtered = check("filter-" + kind, "following", ready=True,
                         pred=lambda s: s["params"]["feedType"] == kind)
        assert rail(filtered) == baseline and filtered["portalEpoch"] == epoch

    tap("go.space", {"tab": "followings", "standalone": True})
    check("all-creators", "space", ready=True, has="go.groups", pred=one_back, shot=True)
    tap("replace.space", {"tab": "followers", "standalone": True})
    check("fans", "space", ready=True, pred=one_back)
    tap("back")
    check("return-to-following", "following", ready=True)
    for i in (1, 2):
        send("tap", *baseline[i][:2], label="go.space")
        check("creator-" + str(i), "space", ready=True, pred=one_back)
        tap("back")
        restored = check("restore-" + str(i), "following", ready=True)
        assert rail(restored) == baseline and restored["portalEpoch"] == epoch

    tap("go.messages")
    inbox = check("inbox-before", "messages", ready=True, has="replace.messages")
    assert inbox["unread"] == dict(at=1, reply=2, like=3, system=1, total=7)
    tap("replace.messages", {"tab": "system"})
    updated = dict(at=1, reply=2, like=3, system=0, total=6)
    check("system-recount", "messages", ready=True, unread=updated)
    tap("replace.messages", {"tab": "reply"})
    check("inbox-after", "messages", ready=True, unread=updated)

    tap("go.home")
    check("home", "home", has="go.detail", ready=True)
    tap("go.detail")
    check("ordinary-video", "detail", frame=True, paused=False, full=False)
    time.sleep(2.85)
    check("hidden-after-idle", "detail",
          pred=lambda s: not hits(s, "back") and not hits(s, "player.toggle"))
    tap("player.controls", delay=.55)
    check("visible-after-tap", "detail", has="player.toggle", pred=one_back)
    tap("player.fullscreen", delay=.7)
    check("fullscreen", "detail", full=True)
    check("fullscreen-idle", "detail", full=True,
          pred=lambda s: not hits(s, "back") and not hits(s, "player.toggle"))
    tap("player.controls", delay=.55)
    tap("player.fullscreen", delay=.7)
    check("exit-fullscreen", "detail", full=False)
    tap("player.controls", delay=.55)
    check("exit-fullscreen-controls", "detail", full=False, has="player.toggle", pred=one_back)
    tap("back")
    check("one-tap-return", "home", has="player.close")
    tap("player.close")
    record("pass-group", name="following")


if __name__ == "__main__":
    main()
