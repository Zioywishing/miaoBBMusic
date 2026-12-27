#!/usr/bin/env bash
# Reuse the normal Rust --features fixtures JNI build. No dependency on a plugin.
set -euo pipefail
here=$(cd -- "$(dirname -- "$0")" && pwd)
android=$(realpath "$here/../../shells/android")
app="$android/app"
lib="$app/build/generated/jniLibs/mbxlab/arm64-v8a"
rust="${LIM_LAB_JNI:-"$app/build/generated/jniLibs/fixtures/arm64-v8a/libmiaobili_lim.so"}"
if [[ ! -s "$rust" ]]; then
    echo 'Run shells/android/build-android.sh fixtures first' >&2
    exit 1
fi
assets="$app/build/generated/mbxlabAssets"
mkdir -p "$lib" "$assets"
cp -- "$rust" "$lib/libmiaobili_lim.so"
if [[ -z "${LIM_BUILTIN_MBX:-}" && -z "${LIM_EXTRA_MBX_DIR:-}" ]]; then export LIM_MBX_EMPTY=1; fi
"$here/stage-host.sh" mbxlab
cp -- "${LIM_FIXTURE_MEDIA:-"$app/build/generated/fixtureAssets/fixture-media.mp4"}" "$assets/fixture-media.mp4"
if [[ -n "${LIM_LAB_HD_MEDIA:-}" ]]; then
    cp -- "$LIM_LAB_HD_MEDIA" "$assets/hd.mp4"
elif [[ -f "$assets/hd.mp4" ]]; then
    rm -- "$assets/hd.mp4"
fi
gradle="${GRADLE:-}"
if [[ -z "$gradle" ]]; then
    for bin in "${GRADLE_USER_HOME:-$HOME/.gradle}"/wrapper/dists/gradle-9.1.0-{all,bin}/*/gradle-9.1.0/bin/gradle; do
        if [[ -x "$bin" ]]; then gradle="$bin"; break; fi
    done
fi
"${gradle:-gradle}" --offline --max-workers=2 -p "$android" :app:assembleMbxlab
