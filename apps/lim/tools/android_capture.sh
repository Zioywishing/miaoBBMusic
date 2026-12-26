#!/usr/bin/env bash
# One gesture in an already foreground MiaoBili LIM activity. See README.md.
set -euo pipefail
umask 077
die() { printf '%s\n' "$*" >&2; exit 2; }
sf=0
if [[ ${1:-} == --sf ]]; then sf=1; shift; fi
(( $# >= 6 )) || die "Expected [--sf] SERIAL PACKAGE OUT_PREFIX tap X Y or swipe X1 Y1 X2 Y2 MS"
serial=$1 pkg=$2 prefix=$3 action=$4
shift 4
hold=${HOLD:-0.90}
case "$pkg" in
  com.miaobili.lim|com.miaobili.lim.fixtures) ;;
  *) die "Only MiaoBili LIM packages are supported" ;;
esac
[[ -n $serial && -n $prefix ]] || die "Supply device serial and a new local prefix"
[[ $hold =~ ^[0-9]+([.][0-9]+)?$ ]] || die "Invalid HOLD in seconds"
[[ ($action = tap && $# = 2) || ($action = swipe && $# = 5) ]] || die "Invalid gesture"
for value in "$@"; do [[ $value =~ ^[0-9]+$ ]] || die "Only non-negative integer coordinates/durations"; done
mkdir -p -- "$(dirname -- "$prefix")"
for tag in frames mem cpu stat meta logcat display; do
  [[ ! -e "$prefix-$tag.txt" && ! -L "$prefix-$tag.txt" ]] || die "Use a fresh prefix"
done
tmp=$(mktemp -d "$prefix.tmp.XXXXXX")
trap 'rm -rf -- "$tmp"' EXIT

# A single shell keeps the gesture and both /proc timestamps on the device.
# Leave log buffers, gfxinfo counters and SurfaceFlinger history intact.
adb -s "$serial" shell -T sh -s -- "$pkg" "$hold" "$action" "$sf" "$@" > "$tmp/capture" <<'REMOTE'
set -eu
pkg=$1 hold=$2 action=$3 sf=$4
shift 4
abort() { echo "$*" >&2; exit 3; }
focus() {
  dumpsys window | sed -n 's/^[[:space:]]*mCurrentFocus=Window{[^ ]* u[0-9][0-9]* \([a-zA-Z0-9_.]*\)\/.*/\1/p'
}
# Match the full base layer literally. Multiple live IDs can occur during a
# recreation. Do not guess which is current from the order of --list.
unique_layer() {
  base="$pkg/com.miaobili.lim.MainActivity#"
  found=
  while IFS= read -r name; do
    case "$name" in
      "$base"*)
        suffix=${name#"$base"}
        case "$suffix" in ""|*[!0-9]*) continue ;; esac
        if [ -n "$found" ] && [ "$found" != "$name" ]; then return 1; fi
        found=$name
        ;;
    esac
  done
  [ -n "$found" ] && printf '%s\n' "$found"
}
current_layer() {
  dumpsys SurfaceFlinger --list 2>/dev/null | tr -d '\r' | unique_layer
}
pid=$(pidof "$pkg") || abort "Package not running"
case "$pid" in ""|*[!0-9]*) abort "Expected one exact package PID" ;; esac
hz=$(getconf CLK_TCK)
before=$(focus)
[ "$before" = "$pkg" ] || abort "Wrong or unknown foreground"
sf_status=disabled
if [ "$sf" = 1 ]; then
  if layer=$(current_layer); then sf_status=matched; else sf_status=layer_unavailable; fi
fi
[ "$(focus)" = "$pkg" ] && [ "$(pidof "$pkg")" = "$pid" ] || abort "Foreground changed before gesture"
echo __CPU__
echo "pid=$pid"
echo "$hz"
cat /proc/uptime
cat "/proc/$pid/stat"
read -r issue idle </proc/uptime
input "$action" "$@" </dev/null
read -r returned idle </proc/uptime
sleep "$hold"
cat "/proc/$pid/stat"
cat /proc/uptime
if [ "$sf_status" = matched ]; then
  if ! latency=$(dumpsys SurfaceFlinger --latency "$layer" 2>/dev/null); then
    sf_status=unsupported
  elif ! final_layer=$(current_layer) || [ "$layer" != "$final_layer" ]; then
    sf_status=layer_changed
  elif ! printf '%s\n' "$latency" | head -n 1 | tr -d '\r' | grep -Eq '^[[:space:]]*[1-9][0-9]*[[:space:]]*$'; then
    sf_status=unsupported
  else
    sf_status=recorded
    echo __DISPLAY__
    printf '%s\n%s\n' "$layer" "$latency"
  fi
fi
echo __FRAMES__
dumpsys gfxinfo "$pkg" framestats
echo __MEM__
dumpsys meminfo "$pkg"
after=$(focus)
[ "$after" = "$pkg" ] && [ "$(pidof "$pkg")" = "$pid" ] || abort "Foreground or PID changed after gesture"
echo __META__
printf 'package=%s\npid=%s\nforeground_before=%s\nforeground_after=%s\n' "$pkg" "$pid" "$before" "$after"
printf 'event=%s\ncommand_uptime=%s\nreturn_uptime=%s\n' "$action" "$issue" "$returned"
if [ "$sf" = 1 ]; then printf 'sf_status=%s\n' "$sf_status"; fi
echo __DONE__
REMOTE
tr -d '\r' < "$tmp/capture" > "$tmp/raw"
grep -qx '__DONE__' "$tmp/raw" || die "Capture failed, no data published"
for tag in cpu frames mem meta; do
  awk -v key="$tag" '/^__[A-Z]+__$/ { emit=($0=="__" toupper(key) "__"); next } emit' \
    "$tmp/raw" > "$tmp/$tag.txt"
  [[ -s "$tmp/$tag.txt" ]] || die "Missing $tag"
done

# Keep only numeric timing messages of this PID. The analyzer matches ACTION_UP
# to the command bracket, so older actions need no log clearing.
pid=$(sed -n 's/^pid=\([0-9][0-9]*\)$/\1/p' "$tmp/meta.txt")
[[ $pid =~ ^[0-9]+$ ]] || die "Missing or ambiguous PID"
adb -s "$serial" shell -T logcat -b main -d -v threadtime --pid="$pid" -s MiaoBiliLIM:I |
  tr -d '\r' |
  awk -v pid="$pid" '
    $3==pid && $4~/^[0-9]+$/ && $5=="I" && $6=="MiaoBiliLIM:" && NF>6 {
      for (i=7; i<=NF; ++i) {
        if ($i ~ /^L=[0-9]+:[a-zA-Z0-9]+:[0-9]+:[0-9]+$/) continue
        if ($i !~ /^(input_ns|first_swap_ns|first_video_ns|frameTimeNs|start_ns|native_ns|total_ns|painted|tick_ns|paint_ns|bridge_ns|lim_cut|vod_queue_ns|vod_settings_ns|vod_history_ns|vod_resolve_ns|vod_poll_ns|player_open_ns|vod_video_bytes_ns|vod_audio_bytes_ns|vod_tracks_ns|vod_frame_ns|vod_frame_poll_ns|vod_ready_ns)=[0-9]+$/) next
      }
      print
    }' > "$tmp/logcat.txt"
if [[ ! -s "$tmp/logcat.txt" ]]; then
  echo "No numeric LIM trace found. HWUI data only." >&2
fi
if [[ $sf = 1 ]]; then
  if grep -qx 'sf_status=recorded' "$tmp/meta.txt"; then
    awk '/^__[A-Z]+__$/ { take=($0=="__DISPLAY__"); next } take' "$tmp/raw" > "$tmp/display.txt"
    mv -- "$tmp/display.txt" "$prefix-display.txt"
    printf 'Saved %s-display.txt\n' "$prefix"
  else
    echo "No unique stable SurfaceFlinger layer or latency data. Keeping the other samples." >&2
  fi
fi
for tag in cpu frames mem logcat meta; do mv -- "$tmp/$tag.txt" "$prefix-$tag.txt"; done
printf 'Saved %s-{meta,frames,cpu,mem,logcat}.txt\n' "$prefix"
