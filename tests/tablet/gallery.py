"""Gallery input through the Android touch pipeline, in the offline test app."""
import os
from pathlib import Path
import secrets
import subprocess
import tempfile
import time

from probe import ACTIVITY, adb, check, focused, hits, record, start, swipe, tap


def gallery_input(command):
    focused()
    adb("shell", f"dumpsys window | grep -F mCurrentFocus | grep -qF '{ACTIVITY}' || exit 73; {command}")
    time.sleep(.4)


def browse():
    tap("go.image", {"index": 0}, delay=.5)
    state = check("gallery", "image", has="back", galleryZoom=1, shot=True)
    x, y = state["width"] // 2, state["height"] // 2
    swipe(x + 350, y, x - 350, y)
    check("gallery-next", "image", pred=lambda s: s["params"]["index"] == 1)
    swipe(x - 300, y, x + 300, y)
    check("gallery-back", "image", pred=lambda s: s["params"]["index"] == 0)
    # Keep both taps in one shell command so wireless ADB latency cannot split them.
    double = f"input tap {x} {y}; input tap {x} {y}"
    gallery_input(double)
    check("gallery-zoom", "image", galleryZoom=2, shot=True)
    swipe(x, y, x + 250, y - 110)
    check("gallery-pan", "image", galleryZoom=2, pred=lambda s: s["params"]["index"] == 0)
    gallery_input(double)
    check("gallery-fit", "image", galleryZoom=1)
    return x, y


def build_pinch(temp):
    # Keep compilation outside the interactive portion. Slow Android SDK
    # startup can otherwise outlast the device's screen-off timeout.
    sdk = Path(os.getenv("ANDROID_HOME") or os.getenv("ANDROID_SDK_ROOT") or Path.home() / "Android/Sdk")
    api = sdk / "platforms/android-35/android.jar"
    jar = Path(temp) / "pinch.jar"
    subprocess.run(["javac", "--release", "8", "-cp", api, "-d", temp,
                    Path(__file__).with_name("GalleryPinch.java")], check=True)
    subprocess.run([sdk / "build-tools/35.0.0/d8", "--min-api", "26", "--lib", api,
                    "--output", jar, Path(temp) / "GalleryPinch.class"], check=True)
    return jar


def pinch(jar, x, y):
    remote = f"/data/local/tmp/lim-pinch-{secrets.token_hex(8)}.jar"
    try:
        adb("push", str(jar), remote)
        gallery_input(f"CLASSPATH={remote} app_process /system/bin GalleryPinch {x} {y}")
    finally:
        adb("shell", "rm", "-f", remote)
    check("pinch-pan", "image", shot=True,
          pred=lambda s: abs(s["galleryZoom"] - 2) < .02 and s["params"]["index"] == 0)


def main():
    with tempfile.TemporaryDirectory() as temp:
        exercise(build_pinch(temp))


def exercise(jar):
    start()
    tap("go.detail", delay=.9)
    state = check("detail", "detail", frame=True)
    if not hits(state, "player.toggle"):
        tap("player.controls")
    if not state["paused"]:
        tap("player.toggle", delay=.4)
    swipe(2110, 1250, 2110, 350, 550, .7)
    state = check("pictures", "detail", paused=True, has="go.image", shot=True)
    offset = state["scroll"]["watch-side-comments"][0][1]
    pinch(jar, *browse())
    tap("back", delay=.55)
    state = check("gallery-closed", "detail", has="watch.tab", paused=True)
    assert abs(state["scroll"]["watch-side-comments"][0][1] - offset) < 1
    record("pass-group", name="gallery")


if __name__ == "__main__":
    main()
