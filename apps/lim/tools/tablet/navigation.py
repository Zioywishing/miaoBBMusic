"""Real pointer capture, cancellation, tab changes and fixed dock on a tablet."""
from probe import adb, check, focused, hits, record, send, start, swipe, tap, wait

TABS = ("home", "following", "messages", "me")


def geometry(state):
    return [hits(state, "go." + key)[0][2:] for key in (*TABS, "search")]


def exercise(phone):
    mode = "bottom" if phone else "rail"
    initial = check(mode, "home", has="go.search", ready=True, shot=True)
    node = initial["navigation"]["node"]
    buttons = geometry(initial)
    assert node and (buttons[1][0] > buttons[0][0]) == phone

    def inspect(name, index, expected, held=False):
        def matches(s):
            bar = s["navigation"]
            return (bar["node"] == node and bar["selection"] == index
                    and bar["tracking"] == held and bar["shown"] == 1
                    and abs(bar["position"] - expected) < .05
                    and abs(bar["lift"] - int(held)) < .01)
        state = check(mode + "-" + name, TABS[index], pred=matches, has="go.search",
                      shot=name in ("halfway", "scrolled-following", "scrolled-home"))
        assert geometry(state) == buttons, "tab switch moved the dock"
        return state

    def drag(phase, index):
        a, b = buttons[0], buttons[1]
        xy = [round(a[i] + (b[i] - a[i]) * index) for i in (0, 1)]
        send("motionevent", phase, *xy, delay=.16)

    drag("DOWN", 0)
    drag("MOVE", 1.5)
    inspect("halfway", 0, 1.5, held=True)
    drag("MOVE", 3)
    drag("MOVE", 1)
    inspect("reversed", 0, 1, held=True)
    drag("UP", 1)
    inspect("committed", 1, 1)
    drag("DOWN", 1)
    drag("MOVE", 3)
    for action in ("MOVE", "UP"):
        send("motionevent", action, *buttons[-1][:2])
    inspect("left-track", 1, 1)
    for index in (2, 0, 3, 2, 1, 0):
        send("tap", *buttons[index][:2], delay=.015)
    inspect("rapid-retarget", 0, 0)
    if phone:
        swipe(720, 1745, 720, 1280, 475)
        inspect("scrolled", 0, 0)
        for index in (1, 2, 3, 0):
            tap("go." + TABS[index])
            inspect("scrolled-" + TABS[index], index, index)
        tap("go.home", delay=.5)
        inspect("top", 0, 0)


def main():
    start()
    exercise(False)
    focused()
    try:
        adb("shell", "wm user-rotation lock 0")
        wait(lambda s: s["height"] > s["width"] and s["route"] == "home", quiet=.8)
        exercise(True)
    finally:
        adb("shell", "wm user-rotation lock 1")
    wait(lambda s: s["height"] < s["width"], quiet=.6)
    record("pass-group", name="navigation")


if __name__ == "__main__":
    main()
