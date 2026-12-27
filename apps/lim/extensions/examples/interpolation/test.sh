#!/usr/bin/env bash
# Linux uses the portable GLES fallback. With --android, exercise an actual MBX on the selected device.
set -euo pipefail
cd -- "$(dirname -- "$0")"
dir=$(mktemp -d)
remote=
cleanup() {
    if [[ -n $remote ]]; then adb shell rm -rf "$remote"; fi
    rm -rf -- "$dir"
}
trap cleanup EXIT
flags=(-std=c++17 -O2 -Wall -Werror -I../../mbx)
if [[ ${1:-} == --android ]]; then
    ndk=${ANDROID_NDK_HOME:-"${ANDROID_HOME:-$HOME/Android/Sdk}/ndk/28.2.13676358"}
    compiler="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android29-clang++"
    "$compiler" "${flags[@]}" -static-libstdc++ pixels.cpp -lEGL -lGLESv3 -ldl -o "$dir/pixels"
    ./build-mbx.sh "$dir/actual.mbx"
    unzip -p "$dir/actual.mbx" native/android-arm64/libplugin.so > "$dir/libplugin.so"
    remote=$(adb shell mktemp -d /data/local/tmp/mbx-pixels.XXXXXXXX | tr -d '\r')
    [[ $remote == /data/local/tmp/mbx-pixels.* ]]
    adb push "$dir/pixels" "$dir/libplugin.so" "$remote/"
    adb shell "cd $remote && ./pixels ./libplugin.so"
else
    "${CXX:-c++}" "${flags[@]}" pixels.cpp -lEGL -lGLESv2 -ldl -o "$dir/pixels"
    "${CXX:-c++}" "${flags[@]}" -shared -fPIC interpolate.cpp -lEGL -lGLESv2 -o "$dir/libplugin.so"
    EGL_PLATFORM=surfaceless "$dir/pixels" "$dir/libplugin.so"
fi
