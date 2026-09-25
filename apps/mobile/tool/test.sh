#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPOSITORY_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"

cargo build \
  --manifest-path "${REPOSITORY_ROOT}/Cargo.toml" \
  --package miaobb-native-host \
  --features test-fixtures

cd "${REPOSITORY_ROOT}/apps/mobile"
LD_LIBRARY_PATH="${REPOSITORY_ROOT}/target/debug${LD_LIBRARY_PATH:+:${LD_LIBRARY_PATH}}" \
  flutter test "$@"
