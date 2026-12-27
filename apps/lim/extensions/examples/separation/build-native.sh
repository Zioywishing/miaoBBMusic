#!/usr/bin/env bash
# MBX ships only native libraries and notices. Legacy standalone test APKs use fixtures.
set -euo pipefail
cd -- "$(dirname -- "$0")"
target=${FAST_TARGET:-"$PWD/../../../../../target"}
assets="$(dirname -- "$1")/assets/fast"
licenses="$assets/licenses"
arm="$1/arm64-v8a"
mkdir -p "$arm" "$licenses"
ndk=${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME}
tools="$ndk/toolchains/llvm/prebuilt/${NDK_HOST_TAG:-linux-x86_64}/bin"
headers=${MNN_INCLUDE:-"$target/mnn-headers/include"}
if [[ ! -f "$headers/MNN/Interpreter.hpp" && -z ${MNN_INCLUDE:-} ]]; then headers="$target/mnn-source/include"; fi
android="$target/plugin-toolchain/separation/android"
models="$target/plugin-pipeline/fixture-data/plugins/org.miaobb.separation/versions/1.0.0/models"
archive="$target/plugins/org.miaobb.separation-1.0.0-android-arm64.mbplugin"

# A flat local bundle is enough when building outside the repository. Never
# download a missing model or substitute an unpatched MNN build.
stage() {
    local path=$1 dest=$2 sha=$3 entry=${4:-}
    if [[ -n ${FAST_ASSETS:-} ]]; then path="$FAST_ASSETS/$(basename -- "$path")"; fi
    if [[ -r "$path" ]]; then
        cp -- "$path" "$dest"
    elif [[ -z ${FAST_ASSETS:-} && -n "$entry" && -r "$archive" ]]; then
        unzip -p "$archive" "$entry" > "$dest"
    else
        echo "Missing local input: $path" >&2
        exit 1
    fi
    [[ $(sha256sum "$dest" | cut -d' ' -f1) == "$sha" ]] || {
        echo "Incorrect SHA-256 for $(basename "$path")" >&2; exit 1;
    }
}
# The standalone kit carries the exact stripped library shipped in the verified MBX.
mnn_source=7bd8c46c8e756d5b8cea55d9530d07fe7bbfb52d89050a11078f9f0def558489
mnn_stripped=e07ca03220c11be749cedbc0192e0c9df301a59c2c015d58d05d2517c07be6e1
if [[ -n ${FAST_ASSETS:-} && -r "$FAST_ASSETS/libMNN.so" ]] &&
    [[ $(sha256sum "$FAST_ASSETS/libMNN.so" | cut -d' ' -f1) == "$mnn_stripped" ]]; then
    stage "$android/libMNN.so" "$arm/libMNN.so" "$mnn_stripped"
else
    stage "$android/libMNN.so" "$arm/libMNN.so" "$mnn_source" native/libMNN.so
    chmod u+w "$arm/libMNN.so"
    "$tools/llvm-strip" --strip-unneeded "$arm/libMNN.so"
fi
stage "$android/libc++_shared.so" "$arm/libc++_shared.so" 46b51d661454b9cfaf42c1dc90893b5ad601b7a7ffc2e09d44bb3cc9d20e7ae2 native/libc++_shared.so
stage "$models/UVR_MDXNET_KARA.LICENSE" "$licenses/UVR_MDXNET_KARA.LICENSE" 243174e0ad588d53859d4fbc6261bbaab57b5801386bd7f776a182240c774c89 models/UVR_MDXNET_KARA.LICENSE
stage "$target/mnn-source/LICENSE.txt" "$licenses/MNN.txt" a830d59c4f98d110e0540d0581efada06192ba6e798434307d1794b07a290302 licenses/MNN.txt
cp "$ndk/NOTICE" "$licenses/NDK.txt"
if [[ ${2:-} == --assets-only ]]; then
    converter="$target/mnn-android-gpu/tools/converter/OFF/arm64-v8a/libMNNConvertDeps.so"
    dest="$arm/libMNNConvertDeps.so"
    if [[ -n ${FAST_ASSETS:-} && -r "$FAST_ASSETS/libMNNConvertDeps.so" ]]; then
        stage "$converter" "$dest" b99dc97efc0bad26540a086abdcb9baa73a7bb516447f14b79b309ee827425e1
    else
        stage "$converter" "$dest" 989ba7d7246307362337c2f5a69be9cc3e25160b27c17189c722706cc8d4dde7
        chmod u+w "$dest"
        "$tools/llvm-strip" --strip-unneeded "$dest"
    fi
    cp licenses/*.LICENSE "$licenses/"
    exit 0
fi
stage "$target/kara.mnn" "$assets/kara.mnn" 5a4d97e51579be342817f6db0f87e8b840b191e93e0e08c7dbfbd82154407223
stage "$target/mnn-input.f32" "$assets/input.f32" 815fd04e10f5df7d47b5220d4a6e7d268c09f91159ff2d7055ab96b55f4636a4
stage "$target/mnn-reference.f32" "$assets/reference.f32" fad2f13672d72e0695cb4179738eaf3bcb68ed020ba125c40f920cccf40ffcd3
"$tools/aarch64-linux-android27-clang++" -std=c++17 -O3 -fPIC -shared \
    -Wall -Wextra -Werror -fvisibility=hidden -fvisibility-inlines-hidden -ffp-contract=off \
    -isystem "$headers" -Wl,--no-undefined,-soname,libseparation.so,-z,max-page-size=16384 \
    separation.cpp -L"$arm" -lMNN -landroid -lm -o "$arm/libseparation.so"
"$tools/llvm-strip" --strip-unneeded "$arm/libseparation.so"
