#!/usr/bin/env bash
# Prepare the private native loader and a reproducible, independently loadable MBX.
set -euo pipefail
case "${1:?debug, release, beta, fixtures or mbxlab}" in debug|release|beta|fixtures|mbxlab) variant="$1";; *) exit 2;; esac
sdk=$(cd -- "$(dirname -- "$0")" && pwd)
app=$(realpath "$sdk/../../shells/android/app")
export ANDROID_NDK_HOME=${ANDROID_NDK_HOME:-"${ANDROID_HOME:-$HOME/Android/Sdk}/ndk/28.2.13676358"}
clang="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/${NDK_HOST_TAG:-linux-x86_64}/bin/aarch64-linux-android27-clang"
native="$app/build/generated/jniLibs/$variant/arm64-v8a"
assets="$app/build/generated/mbxAssets/$variant"
if [[ $variant == mbxlab ]]; then assets="$app/build/generated/mbxlabAssets"; fi
mkdir -p "$native" "$assets"
"$clang" -std=c17 -O2 -Wall -Wextra -Werror -fPIC -shared -fvisibility=hidden \
  -Wl,--no-undefined,-soname,libmbxrunner.so,-z,max-page-size=16384 \
  -I"$sdk" "$app/src/mbxlab/cpp/runner.c" -llog -ldl -lm -o "$native/libmbxrunner.so"
"$clang++" -std=c++17 -O2 -fPIC -shared -fvisibility=hidden -fno-exceptions -fno-rtti -static-libstdc++ \
  -Wl,--no-undefined,--exclude-libs,ALL,-soname,libmbxvideo.so,-z,max-page-size=16384 \
  -I"$sdk" "$app/src/mbxlab/cpp/video.cpp" "$app/src/mbxlab/cpp/frames.cpp" -landroid -ldl -lEGL -lGLESv3 -o "$native/libmbxvideo.so"
rm -f -- "$assets/builtin.mbx" "$assets/builtin.sha256"
if [[ "${LIM_MBX_EMPTY:-0}" != 1 && ( -n "${LIM_BUILTIN_MBX:-}" || "${LIM_BUNDLE_SEPARATION:-0}" == 1 ) ]]; then
    if [[ -n "${LIM_BUILTIN_MBX:-}" ]]; then
        cp -- "$LIM_BUILTIN_MBX" "$assets/builtin.mbx"
    else
        "$sdk/../examples/separation/build-mbx.sh" "$assets/builtin.mbx"
    fi
    if [[ -n "${LIM_MBX_SIGNING_KEY:-}" ]]; then
        python3 -B "$sdk/pack.py" sign "$assets/builtin.mbx" "$assets/builtin.mbx" --key "$LIM_MBX_SIGNING_KEY"
    else
        python3 -B "$sdk/pack.py" verify "$assets/builtin.mbx"
    fi
    sha256sum "$assets/builtin.mbx" | cut -d' ' -f1 > "$assets/builtin.sha256"
fi
# Keep optional preloads variant-local. Never pick up a package from a prior build.
rm -rf -- "$assets/mbx"
if [[ "${LIM_MBX_EMPTY:-0}" != 1 && -n "${LIM_EXTRA_MBX_DIR:-}" ]]; then
    mkdir "$assets/mbx"
    for file in "$LIM_EXTRA_MBX_DIR"/*.mbx "$LIM_EXTRA_MBX_DIR"/*.key.sha256; do
        [[ -f $file ]] || continue
        if [[ $file = *.mbx ]]; then
            python3 -B "$sdk/pack.py" verify "$file"
        fi
        cp -- "$file" "$assets/mbx/"
    done
fi
