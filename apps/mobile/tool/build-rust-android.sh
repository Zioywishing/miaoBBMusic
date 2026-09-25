#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPOSITORY_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
ANDROID_NDK_ROOT="${ANDROID_NDK_HOME:-${ANDROID_HOME}/ndk/27.0.12077973}"
ANDROID_TOOLCHAIN="${ANDROID_NDK_ROOT}/toolchains/llvm/prebuilt/linux-x86_64/bin"
ANDROID_AR="${ANDROID_TOOLCHAIN}/llvm-ar"
ANDROID_SYSROOT_LIB="${ANDROID_TOOLCHAIN}/../sysroot/usr/lib"
RUST_PROFILE="${1:-debug}"
RUST_MODE="${2:-production}"

if [[ "${RUST_PROFILE}" == "release" ]]; then
  CARGO_PROFILE_ARGS=(--release)
  OUTPUT_PROFILE="release"
elif [[ "${RUST_PROFILE}" == "debug" ]]; then
  CARGO_PROFILE_ARGS=()
  OUTPUT_PROFILE="debug"
else
  echo "unsupported Rust profile: ${RUST_PROFILE}" >&2
  exit 2
fi

if [[ "${RUST_MODE}" == "test-fixtures" ]]; then
  if [[ "${RUST_PROFILE}" == "release" ]]; then
    echo "test fixtures are forbidden in release Native libraries" >&2
    exit 2
  fi
  CARGO_FEATURE_ARGS=(--features test-fixtures)
elif [[ "${RUST_MODE}" == "production" ]]; then
  CARGO_FEATURE_ARGS=()
else
  echo "unsupported Rust mode: ${RUST_MODE}" >&2
  exit 2
fi

export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="${ANDROID_TOOLCHAIN}/aarch64-linux-android26-clang"
export CC_aarch64_linux_android="${ANDROID_TOOLCHAIN}/aarch64-linux-android26-clang"
export AR_aarch64_linux_android="${ANDROID_AR}"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="${ANDROID_TOOLCHAIN}/x86_64-linux-android26-clang"
export CC_x86_64_linux_android="${ANDROID_TOOLCHAIN}/x86_64-linux-android26-clang"
export AR_x86_64_linux_android="${ANDROID_AR}"

if [[ "${RUST_MODE}" == "production" ]]; then
  python3 "${REPOSITORY_ROOT}/tool/build-media-toolchain.py" android
  cargo build --manifest-path "${REPOSITORY_ROOT}/Cargo.toml" --package miaobb-native-host --target aarch64-linux-android "${CARGO_PROFILE_ARGS[@]}" "${CARGO_FEATURE_ARGS[@]}"
else
  cargo build --manifest-path "${REPOSITORY_ROOT}/Cargo.toml" --package miaobb-native-host --target x86_64-linux-android "${CARGO_PROFILE_ARGS[@]}" "${CARGO_FEATURE_ARGS[@]}"
fi
if [[ "${RUST_MODE}" == "production" ]]; then
  install -Dm755 \
    "${REPOSITORY_ROOT}/target/aarch64-linux-android/${OUTPUT_PROFILE}/libmiaobb_native_host.so" \
    "${REPOSITORY_ROOT}/apps/mobile/android/app/src/main/jniLibs/arm64-v8a/libmiaobb_native_host.so"
  install -Dm755 \
    "${ANDROID_SYSROOT_LIB}/aarch64-linux-android/libc++_shared.so" \
    "${REPOSITORY_ROOT}/apps/mobile/android/app/src/main/jniLibs/arm64-v8a/libc++_shared.so"
  rm -f \
    "${REPOSITORY_ROOT}/apps/mobile/android/app/src/main/jniLibs/x86_64/libmiaobb_native_host.so" \
    "${REPOSITORY_ROOT}/apps/mobile/android/app/src/main/jniLibs/x86_64/libc++_shared.so"
else
  install -Dm755 \
    "${REPOSITORY_ROOT}/target/x86_64-linux-android/${OUTPUT_PROFILE}/libmiaobb_native_host.so" \
    "${REPOSITORY_ROOT}/apps/mobile/android/app/src/main/jniLibs/x86_64/libmiaobb_native_host.so"
fi
