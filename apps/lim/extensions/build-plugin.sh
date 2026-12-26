#!/usr/bin/env bash
# Package an independent service APK. There is no dependency on the app's
# Cargo workspace, Gradle configuration, signing key, or installed version.
set -euo pipefail
here=$(cd -- "$(dirname -- "$0")" && pwd)
source_dir=$(cd -- "${1:-$here/examples/prism}" && pwd)
out=$(realpath -m "${2:-$PWD/$(basename "$source_dir").apk}")
sdk="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
bt="$sdk/build-tools/${BUILD_TOOLS:-35.0.0}"
api="$sdk/platforms/android-35/android.jar"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$sdk/ndk/28.2.13676358}"
work=$(mktemp -d)
trap 'rm -rf -- "$work"' EXIT
mkdir -p "$work"/{assets/miaobili,java,dex} "$(dirname -- "$out")"
cp "$source_dir/plugin.json" "$work/assets/miaobili/"
bun build "$source_dir/panel.ts" --target=browser --format=iife --minify \
    --outfile "$work/assets/miaobili/panel.js"
(( $(wc -c < "$work/assets/miaobili/panel.js") <= 262144 )) || { echo 'Panel exceeds 256 KiB' >&2; exit 1; }
(( $(wc -c < "$work/assets/miaobili/plugin.json") <= 16384 )) || { echo 'Manifest exceeds 16 KiB' >&2; exit 1; }

# A native build is optional. Only build plugin sources you trust.
if [[ -x "$source_dir/build-native.sh" ]]; then
    (cd "$source_dir" && ./build-native.sh "$work/lib")
fi
mapfile -d '' files < <(find "$source_dir" "$here/sdk/java" -name '*.java' -print0)
javac --release 17 -encoding UTF-8 -cp "$api" -d "$work/java" "${files[@]}"
jar --create --file "$work/plugin.jar" -C "$work/java" .
"$bt/d8" --lib "$api" --min-api 27 --output "$work/dex" "$work/plugin.jar"
"$bt/aapt2" link -I "$api" --manifest "$source_dir/AndroidManifest.xml" \
    -A "$work/assets" -o "$work/base.apk"
(cd "$work/dex" && zip -q ../base.apk classes*.dex)
if [[ -d "$work/lib" ]]; then (cd "$work" && zip -qr base.apk lib); fi
"$bt/zipalign" -P 16 -f 4 "$work/base.apk" "$work/aligned.apk"

if [[ -n "${PLUGIN_KEYSTORE:-}" ]]; then
    : "${PLUGIN_ALIAS:?Set PLUGIN_ALIAS}" "${PLUGIN_STORE_PASS:?Set PLUGIN_STORE_PASS}"
    export PLUGIN_KEY_PASS="${PLUGIN_KEY_PASS:-$PLUGIN_STORE_PASS}"
else
    # Per-developer test key, separate from the Android application key.
    PLUGIN_KEYSTORE="${XDG_DATA_HOME:-$HOME/.local/share}/miaobili/extensions/debug.jks"
    PLUGIN_ALIAS=extension-debug
    export PLUGIN_STORE_PASS=android PLUGIN_KEY_PASS=android
    if [[ ! -e "$PLUGIN_KEYSTORE" ]]; then
        (umask 077
         mkdir -p "$(dirname "$PLUGIN_KEYSTORE")"
         keytool -genkeypair -keystore "$PLUGIN_KEYSTORE" -alias "$PLUGIN_ALIAS" \
            -storepass:env PLUGIN_STORE_PASS -keypass:env PLUGIN_KEY_PASS \
            -dname "CN=MiaoBili Extension Development" -keyalg RSA -keysize 2048 -validity 10000)
    fi
fi
"$bt/apksigner" sign --ks "$PLUGIN_KEYSTORE" --ks-key-alias "$PLUGIN_ALIAS" \
    --ks-pass env:PLUGIN_STORE_PASS --key-pass env:PLUGIN_KEY_PASS \
    --v4-signing-enabled false --out "$work/signed.apk" "$work/aligned.apk"
"$bt/apksigner" verify "$work/signed.apk"
install -m644 "$work/signed.apk" "$out"
printf 'Built %s\n' "$out"
