#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MOBILE_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

bash "${SCRIPT_DIR}/prepare-web-assets.sh"
cd "${MOBILE_ROOT}"
MIAOBB_MOBILE_TEST_FIXTURES=1 flutter build apk \
  --profile \
  --dart-define=MIAOBB_ENABLE_CDP=true \
  --target test_support/main_fixture.dart \
  --target-platform android-arm64 \
  "$@"
