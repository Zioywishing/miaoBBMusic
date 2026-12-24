#!/usr/bin/env bash
set -euo pipefail

# Builds starter for Android ARM64 (aarch64-linux-android, minSdk 26, 16KB page-aligned)
# reproducing NDK 28.2 / 27.2 recipe, copies libstarter.so into
# shells/android/app/src/main/jniLibs/arm64-v8a/libstarter.so, and verifies ELF LOAD
# segment alignment (Align 0x4000) via llvm-readelf -l.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
MANIFEST_PATH="$REPO_ROOT/Cargo.toml"
OUT_DIR="$SCRIPT_DIR/app/src/main/jniLibs/arm64-v8a"
OUT_SO="$OUT_DIR/libstarter.so"

PROFILE="release"
DO_STRIP=""
CUSTOM_NDK=""

while [[ $# -gt 0 ]]; do
    case "$1" in
        --release)
            PROFILE="release"
            shift
            ;;
        --debug)
            PROFILE="debug"
            shift
            ;;
        --strip)
            DO_STRIP=1
            shift
            ;;
        --no-strip)
            DO_STRIP=0
            shift
            ;;
        --ndk)
            if [[ $# -lt 2 ]]; then
                echo "error: --ndk requires a path argument" >&2
                exit 1
            fi
            CUSTOM_NDK="$2"
            shift 2
            ;;
        -h|--help)
            cat <<'EOF'
Usage: ./build-android-so.sh [--release | --debug] [--strip | --no-strip] [--ndk <path>]

Options:
  --release     Build release profile (default; strips unneeded symbols by default)
  --debug       Build debug profile (keeps symbols by default)
  --strip       Force strip debug/unneeded symbols from copied jniLibs .so using NDK llvm-strip
  --no-strip    Keep unstripped symbols in copied jniLibs .so
  --ndk <path>  Override Android NDK root path (defaults to NDK 28.2, fallback 27.2)
EOF
            exit 0
            ;;
        *)
            echo "error: unknown option '$1'" >&2
            exit 1
            ;;
    esac
done

if [[ -z "$DO_STRIP" ]]; then
    if [[ "$PROFILE" == "release" ]]; then
        DO_STRIP=1
    else
        DO_STRIP=0
    fi
fi

if [[ ! -f "$MANIFEST_PATH" ]]; then
    echo "error: missing $MANIFEST_PATH" >&2
    exit 1
fi

SDK_ROOT="${ANDROID_SDK_ROOT:-${ANDROID_HOME:-$HOME/Library/Android/sdk}}"

# Resolve Android NDK (prefer explicit --ndk / ANDROID_NDK, then verified NDK 28.2, then 27.2).
if [[ -n "$CUSTOM_NDK" ]]; then
    ANDROID_NDK="$CUSTOM_NDK"
elif [[ -n "${ANDROID_NDK:-}" ]]; then
    ANDROID_NDK="$ANDROID_NDK"
elif [[ -n "${ANDROID_NDK_HOME:-}" ]]; then
    ANDROID_NDK="$ANDROID_NDK_HOME"
elif [[ -d "$SDK_ROOT/ndk/28.2.13676358" ]]; then
    ANDROID_NDK="$SDK_ROOT/ndk/28.2.13676358"
elif [[ -d "$SDK_ROOT/ndk/27.2.12479018" ]]; then
    ANDROID_NDK="$SDK_ROOT/ndk/27.2.12479018"
else
    LATEST_NDK="$(ls -d "$SDK_ROOT"/ndk/* 2>/dev/null | sort -V | tail -n 1 || true)"
    if [[ -z "$LATEST_NDK" ]]; then
        echo "error: Android NDK not found under $SDK_ROOT/ndk; set ANDROID_NDK or pass --ndk" >&2
        exit 1
    fi
    ANDROID_NDK="$LATEST_NDK"
fi

case "$(uname -s)" in
    Darwin) HOST_TAG="darwin-x86_64" ;;
    Linux)  HOST_TAG="linux-x86_64" ;;
    *)
        echo "error: unsupported host OS $(uname -s)" >&2
        exit 1
        ;;
esac

NDK_TOOLCHAIN="$ANDROID_NDK/toolchains/llvm/prebuilt/$HOST_TAG"
if [[ ! -d "$NDK_TOOLCHAIN" ]]; then
    echo "error: NDK LLVM toolchain directory not found at $NDK_TOOLCHAIN" >&2
    exit 1
fi

CLANG_BIN="$NDK_TOOLCHAIN/bin/aarch64-linux-android26-clang"
CLANGXX_BIN="$NDK_TOOLCHAIN/bin/aarch64-linux-android26-clang++"
AR_BIN="$NDK_TOOLCHAIN/bin/llvm-ar"
READELF_BIN="$NDK_TOOLCHAIN/bin/llvm-readelf"
STRIP_BIN="$NDK_TOOLCHAIN/bin/llvm-strip"

for bin in "$CLANG_BIN" "$CLANGXX_BIN" "$AR_BIN" "$READELF_BIN"; do
    if [[ ! -x "$bin" ]]; then
        echo "error: required NDK tool missing or not executable: $bin" >&2
        exit 1
    fi
done

# Resolve LIBCLANG_PATH (Homebrew llvm@20 works for BOTH NDK 27.2 and 28.2;
# NDK 28.2 also ships universal libclang.dylib in $NDK_TOOLCHAIN/lib).
if [[ -z "${LIBCLANG_PATH:-}" ]]; then
    if [[ -f "/opt/homebrew/opt/llvm@20/lib/libclang.dylib" ]]; then
        export LIBCLANG_PATH="/opt/homebrew/opt/llvm@20/lib"
    elif [[ -f "$NDK_TOOLCHAIN/lib/libclang.dylib" || -f "$NDK_TOOLCHAIN/lib/libclang.so" ]]; then
        export LIBCLANG_PATH="$NDK_TOOLCHAIN/lib"
    fi
fi

# Auto-detect Android SDK ninja if a Skia source fallback build is ever needed.
if [[ -z "${SKIA_NINJA_COMMAND:-}" ]]; then
    SDK_NINJA="$(ls "$SDK_ROOT"/cmake/*/bin/ninja 2>/dev/null | sort -V | tail -n 1 || true)"
    if [[ -n "$SDK_NINJA" && -x "$SDK_NINJA" ]]; then
        export SKIA_NINJA_COMMAND="$SDK_NINJA"
    fi
fi

# Target-scoped environment variables (never pollute host CC/CFLAGS for proc-macros).
export ANDROID_NDK
export CC_aarch64_linux_android="$CLANG_BIN"
export CXX_aarch64_linux_android="$CLANGXX_BIN"
export AR_aarch64_linux_android="$AR_BIN"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$CLANG_BIN"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_AR="$AR_BIN"
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=$NDK_TOOLCHAIN/sysroot --target=aarch64-linux-android26"

PAGE_SIZE_FLAG="-C link-arg=-Wl,-z,max-page-size=16384"
if [[ "${CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS:-}" != *"max-page-size=16384"* ]]; then
    export CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS="${CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS:-} $PAGE_SIZE_FLAG"
fi

echo "==> Building starter (aarch64-linux-android, profile=$PROFILE, features=android-gl)"
echo "    ANDROID_NDK   = $ANDROID_NDK"
echo "    LIBCLANG_PATH = ${LIBCLANG_PATH:-<default>}"
echo "    RUSTFLAGS     = $CARGO_TARGET_AARCH64_LINUX_ANDROID_RUSTFLAGS"

CARGO_ARGS=(
    rustc
    --manifest-path "$MANIFEST_PATH"
    --target aarch64-linux-android
    --features android-gl
    --lib
    --crate-type cdylib
)
if [[ "$PROFILE" == "release" ]]; then
    CARGO_ARGS+=(--release)
fi

cargo "${CARGO_ARGS[@]}"

# Locate built libstarter.so (works whether starter is in workspace or standalone).
CANDIDATE_SO=""
SEARCH_PATHS=()
if [[ -n "${CARGO_TARGET_DIR:-}" ]]; then
    SEARCH_PATHS+=("$CARGO_TARGET_DIR/aarch64-linux-android/$PROFILE/libstarter.so")
fi
SEARCH_PATHS+=(
    "$REPO_ROOT/target/aarch64-linux-android/$PROFILE/libstarter.so"
)

for path in "${SEARCH_PATHS[@]}"; do
    if [[ -f "$path" ]]; then
        CANDIDATE_SO="$path"
        break
    fi
done

if [[ -z "$CANDIDATE_SO" ]]; then
    echo "error: built libstarter.so not found in:" >&2
    printf '  - %s\n' "${SEARCH_PATHS[@]}" >&2
    exit 1
fi

mkdir -p "$OUT_DIR"
cp "$CANDIDATE_SO" "$OUT_SO"

if [[ "$DO_STRIP" -eq 1 && -x "$STRIP_BIN" ]]; then
    "$STRIP_BIN" --strip-unneeded "$OUT_SO"
fi

echo "==> Copied to $OUT_SO"
ls -lh "$OUT_SO"

echo "==> Verifying 16KB page-size alignment (llvm-readelf -l):"
READELF_OUT="$("$READELF_BIN" -l "$OUT_SO")"
echo "$READELF_OUT" | grep -E "Type|LOAD"

LOAD_ALIGNS="$(echo "$READELF_OUT" | awk '$1 == "LOAD" { print $NF }')"
if [[ -z "$LOAD_ALIGNS" ]]; then
    echo "error: no LOAD program headers found in $OUT_SO" >&2
    exit 1
fi

FAILED_ALIGN=0
while IFS= read -r align; do
    align_dec=$((align))
    if (( align_dec < 16384 )); then
        echo "error: LOAD segment has Align $align (< 0x4000 / 16KB)!" >&2
        FAILED_ALIGN=1
    fi
done <<< "$LOAD_ALIGNS"

if [[ "$FAILED_ALIGN" -ne 0 ]]; then
    exit 1
fi

echo "==> PASS: all ELF LOAD segments are >= 0x4000 (16KB page-size compliant)."
echo "==> Dynamic NEEDED libraries (llvm-readelf -d):"
"$READELF_BIN" -d "$OUT_SO" | grep NEEDED || true
