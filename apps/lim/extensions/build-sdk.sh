#!/usr/bin/env bash
# Source-only MBX 2 author kit, with the same LIM Signals distribution as the app.
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd)
out=$(realpath -m "${1:-$PWD/miaobili-mbx-sdk-2.0.0.tar.gz}")
mkdir -p "$(dirname -- "$out")"
tar --exclude=node_modules --exclude='__pycache__' --exclude='*.apk' --exclude='*.jks' \
    --exclude='*.keystore' --exclude='*.pem' --exclude='*.mbx' --exclude='*.so' --exclude='*.dll' \
    --exclude='*Service.java' --exclude='*Test.java' --exclude='FastSeparator.java' --exclude='OpenClCache.java' \
    --exclude='AndroidManifest.xml' --exclude=build.sh \
    --transform='s|^|miaobili-mbx-sdk/|' -C "$root" -czf "$out" \
    package.json bun.lock tsconfig.json lim/DIST_ORIGIN.txt lim/bindings/js \
    extensions/{sdk/java/com/miaobili/extension/AudioEffect.java,sdk/controller.ts,sdk/panel.ts,tsconfig.json,README.md} \
    extensions/mbx/{README.md,pack.md,pack.py,mbx.h,mb_plugin.h,mb_video_v2.h,plugin.map,scene.json,build-examples.sh} \
    extensions/examples/{effects,interpolation,prism,rewind,separation,services,video}
printf 'Built %s\n' "$out"
