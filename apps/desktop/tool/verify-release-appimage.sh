#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
DESKTOP_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
REPOSITORY_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
APPIMAGE_PATH="${1:-${DESKTOP_ROOT}/release/miaoBBMusic-0.1.0.AppImage}"

if [[ ! -f "${APPIMAGE_PATH}" ]]; then
  echo "release AppImage does not exist: ${APPIMAGE_PATH}" >&2
  exit 1
fi
APPIMAGE_PATH="$(realpath "${APPIMAGE_PATH}")"

AUDIT_DIRECTORY="$(mktemp -d /tmp/miaobb-appimage-audit.XXXXXX)"
trap 'rm -rf "${AUDIT_DIRECTORY}"' EXIT
(
  cd "${AUDIT_DIRECTORY}"
  "${APPIMAGE_PATH}" --appimage-extract >/dev/null
)
APP_ROOT="${AUDIT_DIRECTORY}/squashfs-root"

for required_path in \
  "resources/web/index.html" \
  "resources/web/build-provenance.json" \
  "resources/native/miaobb-native-host" \
  "resources/native/media/ffmpeg" \
  "resources/native/media/ffprobe" \
  "resources/native/media/media-toolchain-notices/build.json" \
  "resources/native/media/media-toolchain-notices/COPYING.LGPLv2.1" \
  "resources/native/libwebgpu_dawn.so"; do
  if [[ ! -f "${APP_ROOT}/${required_path}" ]]; then
    echo "release AppImage is missing ${required_path}" >&2
    exit 1
  fi
done

node -e '
const fs = require("fs");
const manifest = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
if (manifest.product !== "miaoBBMusic" || manifest.version !== "0.1.0" ||
    !/^workspace-sha256:[a-f0-9]{64}$/.test(manifest.sourceRevision) ||
    !/^[a-f0-9]{64}$/.test(manifest.contractSchemaSha256)) process.exit(1);
' "${APP_ROOT}/resources/web/build-provenance.json" || {
  echo "release AppImage contains invalid build provenance" >&2
  exit 1
}
node "${REPOSITORY_ROOT}/tool/generate-release-provenance.mjs" \
  --verify "${APP_ROOT}/resources/web/build-provenance.json"

if ! readelf -d "${APP_ROOT}/resources/native/miaobb-native-host" | \
  rg -q 'RUNPATH.*\$ORIGIN'; then
  echo "Native host does not resolve bundled GPU libraries from its own directory" >&2
  exit 1
fi

python3 "${REPOSITORY_ROOT}/tool/playback-v1/verify-media-toolchain.py" \
  "${APP_ROOT}/resources/native/media" "${APP_ROOT}/resources/native/media/media-toolchain-notices"

TEST_MARKERS='MockNativeTransport|NativeMockHost|BV1MOCK|BV1FIXTURE|fixture-user|fixture-model|test-fixtures'
if rg -a -i "${TEST_MARKERS}" \
  "${APP_ROOT}/resources/web" \
  "${APP_ROOT}/resources/native" \
  "${APP_ROOT}/resources/app.asar"; then
  echo "release AppImage contains a test-only runtime marker" >&2
  exit 1
fi

sha256sum "${APPIMAGE_PATH}"
echo "verified release AppImage: ${APPIMAGE_PATH}"
