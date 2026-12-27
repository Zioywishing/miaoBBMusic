#!/usr/bin/env bash
# Offline, standalone. Neither an Android app nor a Java plugin.
set -euo pipefail
umask 077
dest=$(realpath -m -- "$1")
mkdir -p "$(dirname "$dest")"
cd -- "$(dirname -- "$0")"
sdk=$(realpath ../../mbx)
target=${FAST_TARGET:-"$PWD/../../../../../target"}
tools="${ANDROID_NDK_HOME:?Set ANDROID_NDK_HOME}/toolchains/llvm/prebuilt/${NDK_HOST_TAG:-linux-x86_64}/bin"
headers=${MNN_INCLUDE:-"$target/mnn-headers/include"}
if [[ ! -f "$headers/MNN/Interpreter.hpp" && -z ${MNN_INCLUDE:-} ]]; then headers="$target/mnn-source/include"; fi
work=$(mktemp -d "$(dirname "$dest")/mbx.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
bash build-native.sh "$work/native" --assets-only
arm="$work/native/android-arm64"
mv "$work/native/arm64-v8a" "$arm"
"$tools/aarch64-linux-android27-clang++" -std=c++17 -O3 -fPIC -shared \
    -Wall -Wextra -Werror -fvisibility=hidden -fvisibility-inlines-hidden -ffp-contract=off \
    -isystem "$headers" -isystem "${MNN_CONVERTER_INCLUDE:-$target/mnn-source/tools/converter/include}" -I"$sdk" -Wl,--no-undefined,-soname,libplugin.so,-z,max-page-size=16384 \
    -Wl,--version-script="$sdk/plugin.map" mbx.cpp -L"$arm" -lMNNConvertDeps -lMNN -llog -lm -o "$arm/libplugin.so"
"$tools/llvm-strip" --strip-unneeded "$arm/libplugin.so"
test "$("$tools/llvm-nm" -D --defined-only --format=posix "$arm/libplugin.so" | cut -d' ' -f1)" = mbx_query
bun build ./panel.ts --target=browser --format=iife --minify --outfile "$work/panel.js"
python3 -IB - "$work" "$dest" <<'PY'
import hashlib, json, os, pathlib, sys, zipfile
work, dest = map(pathlib.Path, sys.argv[1:])
manifest = json.loads(pathlib.Path('plugin.json').read_text())
manifest.update(id='dev.miaobili.separation', version='2.1.0', name='人声分离',
                native={'abi':2, 'preload':['libc++_shared.so','libMNN.so','libMNNConvertDeps.so'],
                        "interfaces": ["audio.window"],'mixPresets':True})
# Use the same source pins as the web plugin, but include only supported DSP profiles.
catalog = pathlib.Path(os.environ.get('FAST_CATALOG', '../../../../../plugins/separation/models.json'))
profiles = ['uvr-karaoke-fast', 'uvr-karaoke-v2', 'uvr-inst-hq3']
models = {m['id']: m for m in json.loads(catalog.read_text())}
manifest["graphPresets"]=json.loads(pathlib.Path('../effects/graph-presets.json').read_text().replace('$owner',manifest['id']))
manifest['models'] = [{k:models[id][k] for k in ('id','name','filename','url','size_bytes','sha256')} for id in profiles]
for profile in manifest['models']:
    if profile['url'].startswith('https://huggingface.co/'):
        profile['mirror'] = profile['url'].replace('https://huggingface.co/', 'https://hf-mirror.com/', 1)
    if profile['id'] == 'uvr-inst-hq3':
        profile['name'] = 'UVR Inst HQ 3 · 高负载'
    m = models[profile['id']]
    assert hashlib.sha256((work/'assets/fast/licenses'/m['license_filename']).read_bytes()).hexdigest() == m['license_sha256']
manifest['description'] = '选择模型后下载或导入一次，即可离线分离人声和伴奏。HQ 3 在部分设备上可能跟不上实时播放。需要 ARM64 和 OpenCL。'
(work/'plugin.json').write_text(json.dumps(manifest, ensure_ascii=False, indent=2)+'\n')
files = sorted(p for p in work.rglob('*') if p.is_file())
if any(p.suffix in ('.onnx', '.mnn', '.f32', '.f64') for p in files):
    raise SystemExit('Model weights and reference tensors must stay outside the release MBX.')
with zipfile.ZipFile(work/'pending.zip','w') as z:
    for p in files:
        z.writestr(zipfile.ZipInfo(p.relative_to(work).as_posix()), p.read_bytes(),
                   compress_type=zipfile.ZIP_DEFLATED, compresslevel=5)
os.replace(work/'pending.zip', dest)
print(hashlib.sha256(dest.read_bytes()).hexdigest(), dest, dest.stat().st_size)
PY
