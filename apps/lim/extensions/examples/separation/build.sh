#!/usr/bin/env bash
# Offline single-APK build. No Gradle/Cargo workspace or application key.
set -euo pipefail
umask 077
here=$(cd -- "$(dirname -- "$0")" && pwd)
kit=$(cd -- "$here/../../.." && pwd)
if [[ -z ${FAST_OUT:-} && ! -d "$kit/../../apps/lim" ]]; then
    echo "Outside the repo, set FAST_OUT, FAST_ASSETS and MNN_INCLUDE." >&2
    exit 1
fi
if (( $# > 1 )) || [[ -n ${1:-} && $1 != --verify ]]; then
    echo "Usage: build.sh [--verify]" >&2
    exit 2
fi
mkdir -p "${FAST_OUT:-"$kit/../../artifacts/lim-migration/final-e2e/separation-cache"}"
out=$(cd -- "${FAST_OUT:-"$kit/../../artifacts/lim-migration/final-e2e/separation-cache"}" && pwd)
export TMPDIR="$out" XDG_DATA_HOME="$out/.private" NODE_DISABLE_COMPILE_CACHE=1
# Reuse this plugin's local development identity for upgrades from 1.0.1.
previous="$kit/../../artifacts/lim-migration/separation-next/.private"
if [[ -z ${PLUGIN_KEYSTORE:-} && -f "$previous/miaobili/extensions/debug.jks" ]]; then
    export XDG_DATA_HOME="$previous"
fi
export JAVA_TOOL_OPTIONS="${JAVA_TOOL_OPTIONS:-} -XX:-UsePerfData -Djava.io.tmpdir=\"$out\""
for name in FAST_TARGET FAST_ASSETS MNN_INCLUDE; do
    if [[ -n ${!name:-} ]]; then
        resolved=$(realpath -e -- "${!name}")
        export "$name=$resolved"
    fi
done
[[ -x "$kit/node_modules/.bin/tsc" ]] || { echo "Missing local LIM SDK dependencies" >&2; exit 1; }
"$kit/node_modules/.bin/tsc" -p "$here/tsconfig.json"
work=$(mktemp -d "$out/package.XXXXXXXX")
trap 'rm -rf -- "$work"' EXIT
bash "$kit/extensions/build-plugin.sh" "$here" "$work/separation.apk"
chmod 600 "$work/separation.apk"
python3 -IB "$here/tests/audit.py" "$work/separation.apk" > "$work/apk.json"
if [[ ${1:-} == --verify ]]; then
    FAST_OUT="$work" bash "$here/tests/cache_test.sh"
    FAST_OUT="$work" bash "$here/tests/verify.sh" > "$work/numeric.json"
    mv "$work/numeric.json" "$out/numeric.json"
fi
mv "$work/apk.json" "$work/separation.apk" "$out/"
(cd "$out" && sha256sum separation.apk > SHA256SUMS && cat SHA256SUMS)
printf 'Verified %s\n' "$out/separation.apk"
