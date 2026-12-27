#!/usr/bin/env bash
set -euo pipefail
dest=$(realpath -m "${1:?output directory}")
mkdir -p "$dest"
cd "$(dirname "$0")"
sdk=${ANDROID_HOME:-$HOME/Android/Sdk}
jar="$sdk/platforms/android-35/android.jar"
d8="${D8:-$sdk/build-tools/35.0.0/d8}"
tmp=$(mktemp -d)
trap 'python3 -B -c "import shutil,sys; shutil.rmtree(sys.argv[1])" "$tmp"' EXIT
javac --release 8 -d "$tmp/sdk" ../../sdk/java/com/miaobili/extension/AudioEffect.java
for kind in pitch equalizer dynamics reverb gain; do
    root="$tmp/$kind"
    mkdir -p "$root/assets"
    javac --release 8 -g:none -cp "$tmp/sdk" -d "$tmp/classes-$kind" common/Base.java "$kind/Processor.java"
    "$d8" --release --min-api 27 --lib "$jar" --classpath "$tmp/sdk" --output "$root/assets" "$tmp/classes-$kind/mbx/effect/"*.class
    cp "$kind/plugin.json" "$root/"
    cp "$kind/filter.js" "$root/assets/"
    python3 -B ../../mbx/pack.py "$root" "$dest/$kind.mbx"
done
