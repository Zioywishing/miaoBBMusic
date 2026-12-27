#!/usr/bin/env bash
# Build the ARM64 library independently of the Android application.
set -euo pipefail
umask 077
dest=$(realpath -m -- "${1:-interpolation.mbx}")
if (( $# )); then shift; fi
mkdir -p -- "$(dirname -- "$dest")"
cd -- "$(dirname -- "$0")"
ndk=${ANDROID_NDK_HOME:-"${ANDROID_HOME:-$HOME/Android/Sdk}/ndk/28.2.13676358"}
tools="$ndk/toolchains/llvm/prebuilt/${NDK_HOST_TAG:-linux-x86_64}/bin"
work=$(mktemp -d "$(dirname -- "$dest")/interpolation.XXXXXXXX")
trap 'python3 -B -c "import shutil,sys; shutil.rmtree(sys.argv[1])" "$work"' EXIT
arm="$work/native/android-arm64"
mkdir -p "$arm"
cp -- plugin.json "$work/plugin.json"
"$tools/aarch64-linux-android29-clang++" -std=c++17 -O2 -fPIC -shared \
    -Wall -Wextra -Werror -fvisibility=hidden -fvisibility-inlines-hidden \
    -fno-exceptions -fno-rtti -static-libstdc++ -ffp-contract=off \
    -Wl,--no-undefined,-soname,libplugin.so,-z,max-page-size=16384 \
    -I../../mbx -Wl,--version-script=../../mbx/plugin.map interpolate.cpp -lEGL -lGLESv3 -lm -o "$arm/libplugin.so"
"$tools/llvm-strip" --strip-unneeded "$arm/libplugin.so"
test "$("$tools/llvm-nm" -D --defined-only --format=posix "$arm/libplugin.so" | cut -d' ' -f1)" = mbx_query
READELF="$tools/llvm-readelf" python3 -B ../../mbx/pack.py "$work" "$dest" "$@"
