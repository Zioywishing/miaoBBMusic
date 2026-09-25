#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MOBILE_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"

for variable_name in \
  MIAOBB_ANDROID_STORE_FILE \
  MIAOBB_ANDROID_STORE_PASSWORD \
  MIAOBB_ANDROID_KEY_ALIAS \
  MIAOBB_ANDROID_KEY_PASSWORD; do
  if [[ -z "${!variable_name:-}" ]]; then
    echo "required release signing variable is missing: ${variable_name}" >&2
    exit 2
  fi
done

if [[ ! -f "${MIAOBB_ANDROID_STORE_FILE}" ]]; then
  echo "release keystore does not exist: ${MIAOBB_ANDROID_STORE_FILE}" >&2
  exit 2
fi

# A release must not silently reuse a stale SPA/native contract provenance.
if [[ -z "${MIAOBB_WEB_DIST:-}" ]]; then
  npm --prefix "${MOBILE_ROOT}/../web" run build
else
  node "${MOBILE_ROOT}/../../tool/generate-release-provenance.mjs" \
    --verify "${MIAOBB_WEB_DIST}/build-provenance.json"
fi
bash "${SCRIPT_DIR}/prepare-web-assets.sh"
cd "${MOBILE_ROOT}"
flutter build apk --release --target-platform android-arm64 "$@"
bash "${SCRIPT_DIR}/verify-release-apk.sh"
