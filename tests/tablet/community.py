"""Self profile, relations, collection, article and photo interaction tests."""
from flows import change
from probe import check, hits, key, read, record, send, start, swipe, tap, text
from suite import nav


def scroll_to_post():
    for _ in range(6):
        state = read()
        if hits(state, "go.image") and hits(state, "go.dynamic"):
            return
        swipe(1398, 1250, 1398, 765, 540, delay=.6)
    check("article-visible", has="go.dynamic")


def community():
    start()
    nav("space")
    check("own-space", "space", auth=True, has="go.space", shot=True)
    tap("go.space", {"tab": "followings"})
    check("self-followings", "space", has="go.groups", shot=True)
    tap("go.groups", i=0)
    check("groups", "groups", has="input.relation.createTag", shot=True)
    tap("input.relation.createTag")
    check("new-group", "groups", editing=True, modal="input", shot=True)
    text("TabletQA")
    check("new-group-draft", length=8)
    tap("ui.submit", delay=.6)
    check("group-created", "groups", busy=False, modal="", has="go.groups", shot=True)
    key(delay=.48)
    check("return-followings", "space", has="go.groups")
    key(delay=.48)
    change("space", "tab", "collections", shot=True)
    for kind in ["season", "series"]:
        tap("go.collection", {"kind": kind})
        check("collection-" + kind, "collection", has="go.detail", shot=True)
        key(delay=.45)
        check("back-" + kind, "space", has="go.collection")
    change("space", "tab", "dynamics")
    scroll_to_post()
    check("post-with-media", "space", has="go.image", shot=True)
    tap("go.image", {"index": 0}, delay=.5)
    check("gallery", "image", has="back", galleryZoom=1, shot=True)
    swipe(1630, 765, 931, 751)
    check("gallery-next", "image", pred=lambda s: s["params"]["index"] == 1)
    swipe(1000, 780, 1598, 762)
    check("gallery-back", "image", pred=lambda s: s["params"]["index"] == 0)
    send("tap", 1260, 780, delay=0)
    send("tap", 1260, 780)
    check("gallery-zoom", "image", pred=lambda s: s["galleryZoom"] >= 1.99, shot=True)
    swipe(1260, 830, 1510, 720)
    check("gallery-pan", "image", pred=lambda s: s["galleryZoom"] >= 1.99 and s["params"]["index"] == 0)
    send("tap", 1260, 780, delay=0)
    send("tap", 1260, 780)
    check("gallery-fit", "image", pred=lambda s: s["galleryZoom"] == 1)
    key(delay=.55)
    check("post-restored", "space", has="go.dynamic")
    tap("go.dynamic", delay=.48)
    check("article", "dynamic", has="back", shot=True)
    key(delay=.6)
    check("article-back", "space", has="go.dynamic")
    nav("home")
    tap("go.detail", delay=.6)
    check("detail-with-replies", "detail", frame=True, has="watch.thread")
    tap("player.toggle")
    tap("watch.thread", delay=.48)
    check("authenticated-thread", "detail", auth=True, has="watch.threadBack", shot=True)
    tap("watch.compose", i=0)
    check("reply-composer", "detail", editing=True, modal="input", shot=True)
    text("LocalReply")
    check("reply-draft", "detail", editing=True, pred=lambda s: s["length"] >= 10)
    # Exercise the cancel path only. No messages are submitted.
    for _ in range(2):
        if read()["modal"] == "input":
            key(delay=.45)
    check("reply-cancel", "detail", auth=True, modal="", editing=False, has="watch.compose")
    key(delay=.45)
    check("reply-back", "detail", frame=True, paused=True)
    record("pass-group", name="community")


if __name__ == "__main__":
    community()
