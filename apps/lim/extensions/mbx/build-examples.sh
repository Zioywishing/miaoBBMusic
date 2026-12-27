#!/usr/bin/env bash
# Run on Linux. Set CC_WINDOWS to a MinGW compiler to include the Windows component.
set -euo pipefail
dest=$(realpath -m -- "${1:?output directory}")
mkdir -p "$dest"
cd -- "$(dirname -- "$0")"
for pkg in separation prism video rewind interpolation; do
    "../examples/$pkg/build-mbx.sh" "$dest/$pkg.mbx"
done
../examples/effects/build-mbx.sh "$dest"
for kind in dual task; do
    ../examples/prism/build-mbx.sh "$dest/$kind.mbx" --example "$kind"
done
python3 -B pack.py ../examples/rewind/demo "$dest/cuenotes.mbx"
../examples/services/build-mbx.sh "$dest"
for pkg in separation prism video rewind interpolation dual task cuenotes meter metrics pitch equalizer dynamics reverb gain; do
    python3 -B pack.py verify "$dest/$pkg.mbx"
done
