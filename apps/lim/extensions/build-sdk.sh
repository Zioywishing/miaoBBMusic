#!/usr/bin/env bash
# Standalone author kit: ship a fixed LIM Signals distribution and source only.
set -euo pipefail
root=$(cd -- "$(dirname -- "$0")/.." && pwd)
out=$(realpath -m "${1:-$PWD/miaobili-extension-sdk.tar.gz}")
mkdir -p "$(dirname -- "$out")"
tar --exclude=node_modules --exclude='*.apk' --exclude='*.jks' --exclude='*.keystore' \
    --transform='s|^|miaobili-extension-sdk/|' -C "$root" -czf "$out" \
    package.json bun.lock tsconfig.json lim/DIST_ORIGIN.txt lim/bindings/js \
    extensions/{sdk,examples/prism,examples/separation,tests,tsconfig.json,README.md,build-plugin.sh}
printf 'Built %s\n' "$out"
