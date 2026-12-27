#!/usr/bin/env bash
# Pure-Java tests for the Android host's real scene compiler and PCM mixer.
set -euo pipefail
cd -- "$(dirname -- "$0")"
main=../../../android/app/src/main/java/com/miaobili/lim
json="${JSON_JAR:-/opt/android-studio/plugins/grazie/lib/org.json-json.jar}"
tmp=$(mktemp -d)
trap 'rm -rf -- "$tmp"' EXIT
javac -cp "$json" -d "$tmp" "$main"/{MbxGraph,StemMix}.java GraphTest.java
java -ea -cp "$tmp:$json" com.miaobili.lim.GraphTest
