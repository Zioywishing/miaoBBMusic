#!/usr/bin/env bash
# Build a separate, debug-signed Android instrumentation APK. No production hooks.
set -euo pipefail
cd "$(dirname "$0")"
out="$(realpath -m "${1:-../../artifacts/lim-migration/ime-probe}")"
sdk="${ANDROID_HOME:-$HOME/Android/Sdk}"
bt="$sdk/build-tools/35.0.0"
api="$sdk/platforms/android-35/android.jar"
mkdir -p "$out"
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
javac -encoding UTF-8 --release 17 -classpath "$api" -d "$tmp" ImeProbe.java FixtureTransport.java
"$bt/d8" --lib "$api" --min-api 26 --output "$tmp" "$tmp"/com/miaobili/lim/imeprobe/*.class
"$bt/aapt2" link -I "$api" --manifest AndroidManifest.xml -o "$tmp/base.apk"
(cd "$tmp" && zip -q base.apk classes.dex)
"$bt/zipalign" -f 4 "$tmp/base.apk" "$tmp/probe.apk"
"$bt/apksigner" sign --ks "$HOME/.android/debug.keystore" --ks-key-alias androiddebugkey \
    --ks-pass pass:android --key-pass pass:android --out "$out/ime-probe.apk" "$tmp/probe.apk"
"$bt/apksigner" verify "$out/ime-probe.apk"
echo "$out/ime-probe.apk"
