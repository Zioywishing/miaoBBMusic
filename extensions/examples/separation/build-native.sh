#!/usr/bin/env bash
# Stage only the runtime libraries and license notices for the MBX.
set -euo pipefail
cd -- "$(dirname -- "$0")"
target=${FAST_TARGET:-"$PWD/../../../target"}
assets="$(dirname -- "$1")/assets/fast"
licenses="$assets/licenses"
arm="$1/arm64-v8a"
mkdir -p "$arm" "$licenses"
ndk=${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME}
tools="$ndk/toolchains/llvm/prebuilt/${NDK_HOST_TAG:-linux-x86_64}/bin"
android="$target/plugin-toolchain/separation/android"

# A flat local bundle is enough when building outside the repository. Never
# download a missing model or substitute an unpatched MNN build.
stage() {
    local path=$1 dest=$2 sha=$3
    if [[ -n ${FAST_ASSETS:-} ]]; then path="$FAST_ASSETS/$(basename -- "$path")"; fi
    if [[ -r "$path" ]]; then
        cp -- "$path" "$dest"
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
    stage "$android/libMNN.so" "$arm/libMNN.so" "$mnn_source"
    chmod u+w "$arm/libMNN.so"
    "$tools/llvm-strip" --strip-unneeded "$arm/libMNN.so"
fi
stage "$android/libc++_shared.so" "$arm/libc++_shared.so" 46b51d661454b9cfaf42c1dc90893b5ad601b7a7ffc2e09d44bb3cc9d20e7ae2
stage "$target/mnn-source/LICENSE.txt" "$licenses/MNN.txt" a830d59c4f98d110e0540d0581efada06192ba6e798434307d1794b07a290302
cp "$ndk/NOTICE" "$licenses/NDK.txt"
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
