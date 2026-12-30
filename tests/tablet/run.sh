#!/usr/bin/env bash
# One temporary account per group, all on the test-only Android package.
set -euo pipefail
umask 077
: "${ANDROID_SERIAL:?Select one authorized test device with ANDROID_SERIAL}"
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
pkg=com.miaobili.lim.fixtures
hold=files/.lim-tablet-original
done=files/.lim-tablet-scratch
restore_fixture() {
    adb shell "am force-stop $pkg; run-as $pkg sh -ec '
        test -f $hold/ready
        mkdir $done
        if test -e $hold/plugins; then
            if test -d no_backup/mbx3; then mv no_backup/mbx3 $done/; fi
            if test -d cache/mbx; then mv cache/mbx $done/; fi
            if test -d $hold/mbx3; then mv $hold/mbx3 no_backup/; fi
            if test -d $hold/mbx; then mv $hold/mbx cache/; fi
            rm -f files/import-040.mbx files/import-040.sha256
            rm $hold/plugins
        fi
        if test -d files/fixtures; then mv files/fixtures $done/; fi
        if test -d shared_prefs; then mv shared_prefs $done/; fi
        if test -d $hold/fixtures; then mv $hold/fixtures files/; fi
        if test -d $hold/shared_prefs; then mv $hold/shared_prefs .; fi
        rm $hold/ready
        rmdir $hold
        rm -r $done
    '" || { echo "Restore failed. Inspect $hold and $done in $pkg before continuing." >&2; exit 1; }
}

if [[ $# == 1 && $1 == restore ]]; then
    # Explicit recovery only. A second invocation with no staged backup must not
    # stop an app or move anything.
    adb shell "run-as $pkg sh -ec 'test -f $hold/ready && test ! -e $done'"
    restore_fixture
    exit 0
fi
out=${LIM_TEST_OUT:-"artifacts/lim-migration/tablet-tests/$(date +%Y%m%d-%H%M%S)"}
if [[ -e "$out" ]]; then echo "Set LIM_TEST_OUT to a new directory." >&2; exit 1; fi
mkdir -p "$out"
out=$(cd "$out" && pwd)
export PYTHONPATH=$here
if (( $# == 0 )); then set -- accept gestures modes lifecycle; fi
for group in "$@"; do
    case "$group" in
      accept|gestures|modes|lifecycle|prism|vocals|vocals-drag|fallback|community|links|ime|search-ime|home-refresh|navigation|following|watch|gallery) ;;
      *) echo "Unknown test: $group" >&2; exit 2 ;;
    esac
done
[[ $(adb shell wm user-rotation | tr -d '\r') == 'lock 1' ]] || {
    echo "Expected an unlocked, landscape test tablet with wm user-rotation lock 1." >&2
    exit 1
}
adb shell "run-as $pkg pwd" >/dev/null
# A fixture-only test clip with speech and non-vocal noise, with no user recordings.
espeak-ng -s 145 -w "$out/speech.wav" 'Testing stereo speech separation in a local media player. One two three. This is an offline test.'
ffmpeg -nostdin -v error -f lavfi -i testsrc2=size=640x360:rate=25 \
    -stream_loop -1 -i "$out/speech.wav" -f lavfi -i anoisesrc=color=pink:amplitude=0.035:seed=420 \
    -filter_complex '[1:a]aresample=44100,volume=0.48[voice];[2:a]aresample=44100[noise];[voice][noise]amix=inputs=2:normalize=0,pan=stereo|c0=c0|c1=c0[mix]' \
    -map 0:v -map '[mix]' -t 72 -c:v libx264 -crf 26 -threads 2 -pix_fmt yuv420p -c:a aac \
    -movflags +faststart "$out/fixture-media.mp4"
ffmpeg -nostdin -v error -i "$out/fixture-media.mp4" -frames:v 1 -threads 1 "$out/fixture-cover.jpg"

run_group() (
    set -euo pipefail
    local name=$1
    export LIM_TEST_OUT="$out/$name"
    mkdir "$LIM_TEST_OUT"
    adb shell "am force-stop $pkg; run-as $pkg sh -ec '
        mkdir -p files
        test ! -e $done
        mkdir $hold
        if test -d files/fixtures; then mv files/fixtures $hold/; fi
        if test -d shared_prefs; then mv shared_prefs $hold/; fi
        touch $hold/ready
    '"
    trap restore_fixture EXIT
    trap 'exit 130' INT
    trap 'exit 143' HUP TERM
    adb shell "run-as $pkg mkdir files/fixtures"
    adb shell -T "run-as $pkg tee files/fixtures/fixture-media.mp4 >/dev/null" < "$out/fixture-media.mp4"
    if [[ $name != fallback ]]; then
        adb shell -T "run-as $pkg tee files/fixtures/fixture-cover.jpg >/dev/null" < "$out/fixture-cover.jpg"
    fi
    if [[ -n ${LIM_TABLET_MBX_DIR:-} && ( $name == prism || $name == vocals* ) ]]; then
        local plugin=prism
        [[ $name != vocals* ]] || plugin=separation
        local archive="$LIM_TABLET_MBX_DIR/$plugin.mbx"
        test -s "$archive"
        # Use only the debuggable import inbox. Do not consume any pre-existing request.
        adb shell "run-as $pkg sh -ec '
            mkdir -p no_backup cache
            for request in files/import*.sha256 files/import-040.mbx; do test ! -e \$request; done
            if test -d no_backup/mbx3; then mv no_backup/mbx3 $hold/; fi
            if test -d cache/mbx; then mv cache/mbx $hold/; fi
            touch $hold/plugins
        '"
        adb shell -T "run-as $pkg tee files/import-040.mbx >/dev/null" < "$archive"
        sha256sum "$archive" | cut -d' ' -f1 | adb shell -T "run-as $pkg tee files/import-040.sha256 >/dev/null"
    fi
    case "$name" in
        accept) python3 -Bu "$here/accept.py" ;;
        navigation) python3 -Bu "$here/navigation.py" ;;
        following) python3 -Bu "$here/following.py" ;;
        home-refresh) python3 -Bu "$here/home_refresh.py" ;;
        search-ime) python3 -Bu "$here/search_ime.py" ;;
        ime)
            # MIUI may block the instrumented process's Activity launch. Bring
            # up just that test Activity when the launcher is still in front.
            log="$LIM_TEST_OUT/result.log"
            timeout 90 adb shell am instrument -w com.miaobili.lim.imeprobe/.ImeProbe >"$log" 2>&1 &
            instrument_pid=$!
            sleep 3
            if kill -0 "$instrument_pid" 2>/dev/null && adb shell "pidof $pkg >/dev/null" &&
                ! adb shell "dumpsys window | grep mCurrentFocus | grep -qF '$pkg/'"; then
                adb shell "am start -W -a android.intent.action.MAIN -n $pkg/com.miaobili.lim.MainActivity"
            fi
            wait "$instrument_pid" || { cat "$log"; exit 1; }
            cat "$log"
            grep -qF 'LIM IME PASS 96 checks' "$log"
            ;;
        community|links|watch|gallery) python3 -Bu "$here/$name.py" ;;
        gestures) python3 -Bu -c 'from extra import gestures; gestures()' ;;
        modes) python3 -Bu "$here/extended.py" ;;
        lifecycle) python3 -Bu "$here/device.py" ;;
        fallback) python3 -Bu -c 'from extended import fallback; fallback()' ;;
        prism|vocals|vocals-drag) python3 -Bu "$here/audio.py" "$name" ;;
    esac
)
for group in "$@"; do
    run_group "$group" 2>&1 | tee "$out/$group.log"
done
