#!/usr/bin/env bash
# Sign the existing R8 build with the same certificate as LIM 0.1.0–0.1.3.
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
bt="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}/build-tools/35.0.0"
expected=33337527e4e68ff5ceba33807a3d0fe542b2d1b1bd5de51da785bb470eb79eef

release_version() {
    local badging version
    badging=$("$bt/aapt" dump badging "$1")
    version=$(sed -n "s/^package: name='com.miaobili.lim' .*versionName='\([^']*\)'.*/\1/p" <<<"$badging")
    if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ || "$badging" == *application-debuggable* ]]; then
        echo "Expected a non-debuggable com.miaobili.lim release APK" >&2
        return 1
    fi
    echo "$version"
}

verify_release() {
    local report fingerprint
    report=$("$bt/apksigner" verify --verbose --print-certs "$1")
    fingerprint=$(sed -nE 's/^Signer #[0-9]+ certificate SHA-256 digest: //p' <<<"$report")
    if [[ "$fingerprint" != "$expected" ]]; then
        echo "LIM release certificate mismatch. Got $fingerprint, expected $expected" >&2
        return 1
    fi
    release_version "$1" >/dev/null
    "$bt/zipalign" -c -P 16 4 "$1"
    echo "Verified MiaoBili LIM Release SHA-256 $fingerprint"
}

if [[ $# == 2 && $1 == --verify ]]; then
    verify_release "$2"
    exit
elif [[ $# != 0 ]]; then
    echo "Usage: $0 [--verify APK]" >&2
    exit 2
fi

build="$root/shells/android/app/build/outputs"
src="$build/apk/release/app-release-unsigned.apk"
mapping="$build/mapping/release/mapping.txt"
store="${LIM_RELEASE_KEYSTORE:-$HOME/.local/share/miaobili-lim/signing/release.p12}"
pass="${LIM_RELEASE_PASSWORD_FILE:-$HOME/.config/miaobili-lim/signing/release.pass}"
for file in "$src" "$mapping" "$store" "$pass"; do
    [[ -s "$file" ]] || { echo "Missing release input: $file" >&2; exit 1; }
done
version=$(release_version "$src")
"$bt/zipalign" -c -P 16 4 "$src"
releases="$root/artifacts/releases/lim"
mkdir -p "$releases"
dest="$releases/$version"
[[ ! -e "$dest" ]] || { echo "Release already exists: $dest" >&2; exit 1; }
stage=$(mktemp -d "$releases/.sign.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
name="MiaoBili-LIM-$version-arm64-v8a-release.apk"
"$bt/apksigner" sign --ks "$store" --ks-key-alias miaobili-lim-release \
    --ks-pass "file:$pass" --v4-signing-enabled false --out "$stage/$name" "$src"
verify_release "$stage/$name"
cp "$mapping" "$stage/mapping.txt"
(cd "$stage" && sha256sum "$name" > SHA256SUMS)
mv -T "$stage" "$dest"
trap - EXIT
echo "$dest/$name"
