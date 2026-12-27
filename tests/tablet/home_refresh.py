"""Exercise the real Home tab and pull-to-refresh on the 360 dpi test tablet."""
from probe import check, record, send, start, swipe, tap


def feed(name, expected, *, top=True):
    def matches(state):
        index = (state["params"] or {}).get("freshIdx", 1)
        offset = state["scroll"]["page"][0][1]
        return index == expected and (offset < .5 if top else offset > 0)
    check(name, "home", has="go.detail", pred=matches, ready=True)


def retract(distance):
    for phase, dy in [("DOWN", 0), ("MOVE", 145), ("MOVE", distance), ("UP", distance)]:
        send("motionevent", phase, 1320, 450 + round(dy * 2.25), delay=.12)


def main():
    start()
    feed("initial", 1)
    tap("go.home")
    feed("home-already-at-top", 1)
    swipe(1320, 1100, 1320, 840, 450)
    feed("scrolled", 1, top=False)
    swipe(1320, 360, 1320, 1430, 450)
    feed("return-past-top", 1)
    swipe(1320, 450, 1320, 705, 320)
    feed("short-pull", 1)
    retract(84)
    feed("retracted-below-cancel", 1)
    retract(101)
    feed("armed-and-released", 2)
    swipe(1320, 1100, 1320, 840, 450)
    feed("scrolled-after-refresh", 2, top=False)
    tap("go.home")
    feed("home-only-scrolls-to-top", 2)
    tap("go.home")
    feed("home-still-at-top", 2)
    swipe(1320, 450, 1320, 795, 360)
    feed("deliberate-pull", 3)
    record("pass-group", name="home-refresh")


if __name__ == "__main__":
    main()
