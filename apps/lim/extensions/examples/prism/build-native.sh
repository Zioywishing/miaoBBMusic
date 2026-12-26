#!/usr/bin/env bash
set -euo pipefail
mkdir -p "$1/arm64-v8a"
"$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android27-clang++" \
    -std=c++17 -shared -fPIC -O3 -fno-exceptions -fno-rtti -static-libstdc++ \
    -Wl,-z,max-page-size=16384 -Wl,-soname,libprism.so -Wl,--no-undefined \
    prism.cpp -lm -o "$1/arm64-v8a/libprism.so"
