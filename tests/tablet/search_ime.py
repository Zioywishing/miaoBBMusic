"""Check the visible search backdrop as the system keyboard opens and closes."""
import statistics
import subprocess

from probe import OUT, check, key, record, start, tap, text


def backdrop(name, height):
    # A strip through the first column of test covers, left of the floating
    # editor. Exclude the keyboard, window edges and the editor shadow.
    pixels = subprocess.check_output([
        "ffmpeg", "-nostdin", "-loglevel", "error", "-i", str(OUT / (name + ".png")),
        "-vf", f"crop=iw*0.06:{int(height) - 50}:iw*0.12:25,scale=8:32",
        "-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray", "-",
    ])
    contrast = statistics.pstdev(pixels)
    record("backdrop", name=name, luma_stddev=contrast)
    if contrast < 4:
        raise AssertionError(f"{name}: feed disappeared behind search (contrast {contrast:.2f})")


def main():
    start()
    home = check("feed", "home", has="go.detail", pred=lambda s: s["bound"] >= 4)
    height = home["height"]
    tap("go.search", delay=.8)
    check("keyboard", "search", editing=True, pred=lambda s: s["height"] < height)
    text("live")
    suggest = check("suggest", "search", editing=True, length=4, shot=True,
                    pred=lambda s: s["height"] < height and s["suggestions"] > 0)
    backdrop("suggest", suggest["height"])
    tap("ui.submit", delay=.7)
    check("results", "search", editing=False, has="go.detail", height=height)
    key(delay=.5)
    check("returned", "home", has="go.search", height=height)
    tap("go.search", delay=.8)
    check("history", "search", editing=True, has="search.history.remove",
          pred=lambda s: s["height"] < height)
    key(delay=.7)
    check("closed", "search", editing=False, height=height, shot=True)
    backdrop("closed", height)
    tap("ui.cancelSearch", delay=.5)
    check("home", "home", editing=False, height=height)
    record("pass-group", name="search-ime")


if __name__ == "__main__":
    main()
