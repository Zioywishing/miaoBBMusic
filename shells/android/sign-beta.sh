#!/usr/bin/env bash
# Sign the existing R8 beta build with the independent MiaoBili LIM Beta certificate.
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
bt="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}/build-tools/35.0.0"
expected=7afa2ce5c6eb0d57ce26e53d29c0f82d0a9b4a40dc72736c01606046a05b3a92
release_fp=33337527e4e68ff5ceba33807a3d0fe542b2d1b1bd5de51da785bb470eb79eef

beta_version() {
    local badging version
    badging=$("$bt/aapt" dump badging "$1")
    version=$(sed -n "s/^package: name='com.miaobili.lim.beta' .*versionName='\([^']*\)'.*/\1/p" <<<"$badging")
    if [[ ! "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+-beta([.-][0-9A-Za-z]+)?$ || "$badging" == *application-debuggable* ]]; then
        echo "Expected a non-debuggable com.miaobili.lim.beta APK" >&2
        return 1
    fi
    echo "$version"
}

verify_beta() {
    local report fingerprint
    report=$("$bt/apksigner" verify --verbose --print-certs "$1")
    fingerprint=$(sed -nE 's/^Signer #[0-9]+ certificate SHA-256 digest: //p' <<<"$report")
    if [[ "$fingerprint" == "$release_fp" ]]; then
        echo "Refusing to accept release certificate on a beta APK" >&2
        return 1
    fi
    if [[ "$fingerprint" != "$expected" ]]; then
        echo "LIM beta certificate mismatch. Got $fingerprint, expected $expected" >&2
        return 1
    fi
    beta_version "$1" >/dev/null
    "$bt/zipalign" -c -P 16 4 "$1"
    echo "Verified MiaoBili LIM Beta SHA-256 $fingerprint"
}

force=0
if [[ $# == 2 && $1 == --verify ]]; then
    verify_beta "$2"
    exit
elif [[ $# == 1 && $1 == --force ]]; then
    force=1
elif [[ $# != 0 ]]; then
    echo "Usage: $0 [--force | --verify APK]" >&2
    exit 2
fi

build="$root/shells/android/app/build/outputs"
src="$build/apk/beta/app-beta-unsigned.apk"
mapping="$build/mapping/beta/mapping.txt"
store="${LIM_BETA_KEYSTORE:-$HOME/.local/share/miaobili-lim/signing/beta.p12}"
pass="${LIM_BETA_PASSWORD_FILE:-$HOME/.config/miaobili-lim/signing/beta.pass}"
for file in "$src" "$mapping" "$store" "$pass"; do
    [[ -s "$file" ]] || { echo "Missing beta signing input: $file" >&2; exit 1; }
done
version=$(beta_version "$src")
"$bt/zipalign" -c -P 16 4 "$src"
releases="$root/artifacts/releases/lim-beta"
mkdir -p "$releases"
dest="$releases/$version"
if [[ -e "$dest" ]]; then
    if [[ "$force" == 1 ]]; then
        rm -rf -- "$dest"
    else
        echo "Beta release already exists: $dest (pass --force to replace)" >&2
        exit 1
    fi
fi
stage=$(mktemp -d "$releases/.sign.XXXXXXXX")
trap 'rm -rf -- "$stage"' EXIT
name="MiaoBili-LIM-$version-arm64-v8a.apk"
"$bt/apksigner" sign --ks "$store" --ks-key-alias miaobili-lim-beta \
    --ks-pass "file:$pass" --v4-signing-enabled false --out "$stage/$name" "$src"
verify_beta "$stage/$name"
cp "$mapping" "$stage/mapping.txt"
(cd "$stage" && sha256sum "$name" > SHA256SUMS)
mv -T "$stage" "$dest"
trap - EXIT
echo "$dest/$name"
