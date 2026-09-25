#!/usr/bin/env bash
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/../.." && pwd)"
SDK="${ANDROID_HOME:-${HOME}/Android/Sdk}"
NDK="${ANDROID_NDK_HOME:-${SDK}/ndk/27.0.12077973}"
TOOLCHAIN="${NDK}/toolchains/llvm/prebuilt/linux-x86_64/bin"
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="${TOOLCHAIN}/aarch64-linux-android26-clang"
export CC_aarch64_linux_android="${TOOLCHAIN}/aarch64-linux-android26-clang"
export AR_aarch64_linux_android="${TOOLCHAIN}/llvm-ar"
cargo build --manifest-path "${ROOT}/Cargo.toml" -p miaobb-native-core --release --target aarch64-linux-android --example run_separation_job
install -Dm755 "${ROOT}/target/aarch64-linux-android/release/examples/run_separation_job" "${ROOT}/apps/mobile/android/app/src/debug/jniLibs/arm64-v8a/libmiaobb_worker_probe.so"
