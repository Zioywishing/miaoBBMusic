#!/usr/bin/env bash
set -euo pipefail

# Build from anywhere with a JDK 17+, Gradle 9.1, SDK 35 and NDK r28c.
# SKIA_BINARIES_URL may point to a local file://.../skia-binaries-{key}.tar.gz.
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
export ANDROID_HOME="${ANDROID_HOME:-${ANDROID_SDK_ROOT:-$HOME/Android/Sdk}}"
export ANDROID_NDK_HOME="${ANDROID_NDK_HOME:-$ANDROID_HOME/ndk/28.2.13676358}"
export ANDROID_NDK="$ANDROID_NDK_HOME"
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$root/target}"
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-2}"
toolchain="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64"
target=aarch64-linux-android
abi=arm64-v8a
variant=debug
profile=debug
build="$root/shells/android/app/build"
options=()
case "${1:-debug}" in
    debug) ;;
    fixtures)
        options=(--features fixtures)
        variant=fixtures
        media="${LIM_FIXTURE_MEDIA:-$root/artifacts/lim-migration/fixture-media.mp4}"
        asset="$build/generated/fixtureAssets/fixture-media.mp4"
        mkdir -p "$(dirname "$asset")"
        if [[ -s "$media" ]]; then
            install -m644 "$media" "$asset"
        elif [[ -n "${LIM_FIXTURE_MEDIA:-}" ]]; then
            echo "Missing synthetic test clip at $media" >&2
            exit 1
        else
            ffmpeg -nostdin -y -loglevel error -f lavfi -i testsrc2=size=640x360:rate=24 \
                -f lavfi -i sine=frequency=440:sample_rate=44100 -t 30 -c:v libx264 -threads 2 \
                -pix_fmt yuv420p -c:a aac -af volume=0.1 -movflags +faststart "$asset"
        fi
        ;;
    beta) options=(--release); profile=release; variant=beta ;;
    release) options=(--release); profile=release; variant=release ;;
    *) echo "Usage: $0 [debug|fixtures|beta|release]" >&2; exit 2 ;;
esac

if [[ "${LIM_OPTIMIZED:-0}" == 1 && "$profile" != release ]]; then
    options+=(--release)
    profile=release
fi

if [[ "${LIM_PROFILE:-0}" == 1 ]]; then
    [[ "$variant" != release && "$variant" != beta ]] || { echo "Profiling is for debuggable variants only" >&2; exit 2; }
    options+=(--features profiling)
fi

gradle="${GRADLE:-}"
if [[ -z "$gradle" ]]; then
    for bin in "${GRADLE_USER_HOME:-$HOME/.gradle}"/wrapper/dists/gradle-9.1.0-{all,bin}/*/gradle-9.1.0/bin/gradle; do
        if [[ -x "$bin" ]]; then gradle="$bin"; break; fi
    done
fi
gradle="${gradle:-gradle}"
command -v "$gradle" >/dev/null || { echo "Set GRADLE to the Gradle 9.1.0 executable" >&2; exit 1; }

export CC_aarch64_linux_android="$toolchain/bin/${target}26-clang"
export CXX_aarch64_linux_android="$toolchain/bin/${target}26-clang++"
export AR_aarch64_linux_android="$toolchain/bin/llvm-ar"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CC_aarch64_linux_android"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="${CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS:+$CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS }-C link-arg=-Wl,-z,max-page-size=16384"
export LIBCLANG_PATH="$toolchain/lib" CLANG_PATH="$toolchain/bin/clang"
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--target=${target}26 --sysroot=$toolchain/sysroot"
[[ -x "$CC_aarch64_linux_android" ]] || { echo "Missing NDK compiler at $CC_aarch64_linux_android" >&2; exit 1; }

# Optimized debug APKs use the Rust release profile but retain the test identity.
MIAOBILI_ANDROID_VARIANT="$variant" cargo +1.95.0 build --manifest-path "$root/Cargo.toml" --lib --target "$target" --locked "${options[@]}"
library=libmiaobili_lim.so
native="$CARGO_TARGET_DIR/$target/$profile/$library"
nm_out="$("$toolchain/bin/llvm-nm" -D --defined-only "$native")"
if ! grep -F ' Java_com_miaobili_lim_LimGlView_nativeDraw' <<<"$nm_out" >/dev/null \
    || ! grep -F ' Java_com_miaobili_lim_LimGlView_nativeResize' <<<"$nm_out" >/dev/null; then
    echo "Missing LIM Android JNI entry points (LimGlView_nativeDraw / LimGlView_nativeResize) in $native" >&2
    exit 1
fi
install -Dm755 "$native" "$build/generated/jniLibs/$variant/$abi/$library"
"$root/extensions/mbx/stage-host.sh" "$variant"

check_elf_16k() {
    local so="$1"
    local readelf_out aligns align align_dec
    readelf_out="$("$toolchain/bin/llvm-readelf" -lW "$so")"
    aligns="$(awk '$1 == "LOAD" { print $NF }' <<<"$readelf_out")"
    if [[ -z "$aligns" ]]; then
        echo "No ELF LOAD program headers found in $so" >&2
        exit 1
    fi
    while IFS= read -r align; do
        align_dec=$((align))
        if (( align_dec < 16384 )); then
            echo "ELF LOAD segment alignment $align (< 0x4000 / 16 KiB) in $so" >&2
            exit 1
        fi
    done <<<"$aligns"
}

check_elf_16k "$build/generated/jniLibs/$variant/$abi/$library"
for extra_so in libmbxrunner.so libmbxvideo.so; do
    extra_path="$build/generated/jniLibs/$variant/$abi/$extra_so"
    if [[ -f "$extra_path" ]]; then
        check_elf_16k "$extra_path"
    fi
done

"$gradle" --max-workers=2 -p "$root/shells/android" ":app:assemble${variant^}"

apk="$build/outputs/apk/$variant/app-$variant.apk"
if [[ "$variant" == release || "$variant" == beta ]]; then apk="${apk%.apk}-unsigned.apk"; fi
unzip -Z1 "$apk" | grep -Fx "lib/$abi/$library" >/dev/null
unzip -Z1 "$apk" | grep -Fx "lib/$abi/libmbxrunner.so" >/dev/null
if [[ "${LIM_MBX_EMPTY:-0}" != 1 && ( -n "${LIM_BUILTIN_MBX:-}" || "${LIM_BUNDLE_SEPARATION:-0}" == 1 ) ]]; then
    unzip -Z1 "$apk" | grep -Fx 'assets/builtin.mbx' >/dev/null
fi
if [[ "$variant" == fixtures ]]; then
    unzip -Z1 "$apk" | grep -Fx 'assets/fixture-media.mp4' >/dev/null
elif unzip -Z1 "$apk" | grep -Fx 'assets/fixture-media.mp4' >/dev/null; then
    echo "Unexpected fixture media in $apk" >&2
    exit 1
fi
"$ANDROID_HOME/build-tools/35.0.0/zipalign" -c -P 16 4 "$apk"
echo "$apk"
