#!/usr/bin/env bash
# build-mbx.sh DEST [--example dual|task] [pack.py signing options ...]
# The existing build-native.sh continues to build the standalone APK's JNI library.
set -euo pipefail
umask 077
dest=$(realpath -m -- "${1:-prism.mbx}")
if (( $# )); then shift; fi
kind=prism
if [[ ${1:-} == --example ]]; then kind=${2:?dual or task}; shift 2; fi
mkdir -p -- "$(dirname -- "$dest")"
cd -- "$(dirname -- "$0")"
sdk=$(realpath ../../mbx)
ndk=${ANDROID_NDK_HOME:-"${ANDROID_HOME:-$HOME/Android/Sdk}/ndk/28.2.13676358"}
tools="$ndk/toolchains/llvm/prebuilt/${NDK_HOST_TAG:-linux-x86_64}/bin"
work=$(mktemp -d "$(dirname -- "$dest")/prism.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
arm="$work/native/android-arm64"
mkdir -p "$arm"

case "$kind" in
    prism)
        source=mbx.cpp
        bun build ./panel.ts --target=browser --format=iife --minify --outfile "$work/panel.js"
        python3 -IB - "$work/plugin.json" <<'PY'
import json, pathlib, sys
manifest = json.loads(pathlib.Path("plugin.json").read_text())
manifest.update(id="dev.miaobili.prism", version="1.0.0", panel="panel.js",
                native={"abi": 2, "interfaces": ["audio.block"], "preload": []})
pathlib.Path(sys.argv[1]).write_text(json.dumps(manifest, ensure_ascii=False, indent=2) + "\n")
PY
        ;;
    dual|task)
        source="fixtures/$kind.cpp"
        cp -- "fixtures/$kind.json" "$work/plugin.json"
        if [[ $kind == dual ]]; then
            python3 -IB - "$work/plugin.json" <<'PYTHON'
import json,pathlib,sys
p=pathlib.Path(sys.argv[1])
manifest=json.loads(p.read_text())
manifest['graphPresets']=json.loads(pathlib.Path('../effects/graph-presets.json').read_text().replace('$owner',manifest['id']))
p.write_text(json.dumps(manifest,ensure_ascii=False)+'\n')
PYTHON
        fi
        ;;
    *) echo "Unknown example: $kind" >&2; exit 2 ;;
esac

"$tools/aarch64-linux-android27-clang++" -std=c++17 -O3 -fPIC -shared \
    -Wall -Wextra -Werror -fvisibility=hidden -fvisibility-inlines-hidden \
    -fno-exceptions -fno-rtti -static-libstdc++ -ffp-contract=off -I"$sdk" \
    -Wl,--no-undefined,-soname,libplugin.so,-z,max-page-size=16384 \
    -Wl,--version-script="$sdk/plugin.map" "$source" -lm -o "$arm/libplugin.so"
"$tools/llvm-strip" --strip-unneeded "$arm/libplugin.so"
test "$("$tools/llvm-nm" -D --defined-only --format=posix "$arm/libplugin.so" | cut -d' ' -f1)" = mbx_query
python3 -B "$sdk/pack.py" "$work" "$dest" "$@"
