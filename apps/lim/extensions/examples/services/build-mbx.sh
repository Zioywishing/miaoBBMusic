#!/usr/bin/env bash
# Cross-build a universal MBX from Linux. Supply CC_WINDOWS for the optional Windows DLL.
set -euo pipefail
dest=$(realpath -m "${1:?output directory}")
mkdir -p "$dest"
cd "$(dirname "$0")"
sdk=$(realpath ../../mbx)
temp=$(mktemp -d)
trap 'rm -rf -- "$temp"' EXIT
cp provider/{main.ts,plugin.json} "$temp/"
ndk=${ANDROID_NDK_HOME:-${ANDROID_HOME:-$HOME/Android/Sdk}/ndk/28.2.13676358}
android="$ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/aarch64-linux-android27-clang"
compile_module() {
    local target=$1 compiler=$2 name=$3
    shift 3
    mkdir -p "$temp/native/$target"
    "$compiler" -std=c17 -Wall -Wextra -Werror -O2 -shared -I"$sdk" metrics.c -o "$temp/native/$target/$name" "$@" -lm
}
if [[ -x $android ]]; then
    compile_module android-arm64 "$android" libplugin.so -fPIC -fvisibility=hidden -Wl,-z,max-page-size=16384
fi
case "$(uname -m)" in
    x86_64) arch=x86_64 ;;
    aarch64) arch=arm64 ;;
    *) exit 2 ;;
esac
compile_module "linux-$arch" "${CC:-cc}" libplugin.so -fPIC -fvisibility=hidden
if [[ -n ${CC_WINDOWS:-} ]]; then
    compile_module windows-x86_64 "$CC_WINDOWS" plugin.dll -static-libgcc -s -Wl,--no-insert-timestamp,--image-base,0x180000000
fi
python3 -B "$sdk/pack.py" "$temp" "$dest/metrics.mbx"
python3 -B "$sdk/pack.py" client "$dest/meter.mbx"
