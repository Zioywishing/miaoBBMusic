#!/usr/bin/env bash
# Pure-Java tests for the Android host's real scene compiler and PCM mixer.
set -euo pipefail
cd -- "$(dirname -- "$0")"
main=../../../shells/android/app/src/main/java/com/miaobili/lim
json="${JSON_JAR:-/opt/android-studio/plugins/grazie/lib/org.json-json.jar}"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
sdk=../../sdk/java/com/miaobili/extension
examples=../../examples/effects
javac -d "$tmp" "$sdk/AudioEffect.java"
for kind in pitch equalizer reverb gain dynamics; do
    javac -cp "$tmp" -d "$tmp/$kind" "$examples/common/Base.java" "$examples/$kind/Processor.java"
done
javac -cp "$json:$tmp" -d "$tmp" "$main"/{MbxGraph,StemMix}.java GraphTest.java
java -ea -Dclasses="$tmp" -cp "$tmp:$json" com.miaobili.lim.GraphTest
