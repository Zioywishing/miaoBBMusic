#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
MOBILE_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
REPOSITORY_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
APK_PATH="${1:-${MOBILE_ROOT}/build/app/outputs/flutter-apk/app-release.apk}"

if [[ ! -f "${APK_PATH}" ]]; then
  echo "release APK does not exist: ${APK_PATH}" >&2
  exit 1
fi

APK_LIST="$(unzip -Z1 "${APK_PATH}")"
for required_entry in \
  assets/flutter_assets/assets/web/index.html \
  assets/flutter_assets/assets/web/build-provenance.json \
  lib/arm64-v8a/libmiaobb_native_host.so \
  lib/arm64-v8a/libmiaobb_ffmpeg.so \
  lib/arm64-v8a/libmiaobb_ffprobe.so \
  assets/media-toolchain-notices/build.json \
  assets/media-toolchain-notices/COPYING.LGPLv2.1 \
  lib/arm64-v8a/libc++_shared.so; do
  if ! grep -Fxq "${required_entry}" <<<"${APK_LIST}"; then
    echo "release APK is missing ${required_entry}" >&2
    exit 1
  fi
done

if grep -q '^lib/x86_64/' <<<"${APK_LIST}"; then
  echo "release APK must not contain the CPU-only x86_64 ABI" >&2
  exit 1
fi

if ! grep -Eq '^assets/flutter_assets/assets/web/assets/.+\.js$' <<<"${APK_LIST}"; then
  echo "release APK is missing the bundled SPA JavaScript chunks" >&2
  exit 1
fi

if grep -Eiq 'test_support|test/|main_fixture|libmiaobb_worker_probe' <<<"${APK_LIST}"; then
  echo "release APK contains test-only source files" >&2
  exit 1
fi

AUDIT_DIRECTORY="$(mktemp -d /tmp/miaobb-apk-audit.XXXXXX)"
trap 'rm -rf "${AUDIT_DIRECTORY}"' EXIT
unzip -qq "${APK_PATH}" -d "${AUDIT_DIRECTORY}"

node -e '
const fs = require("fs");
const manifest = JSON.parse(fs.readFileSync(process.argv[1], "utf8"));
if (manifest.product !== "miaoBBMusic" || manifest.version !== "0.1.0" ||
    !/^workspace-sha256:[a-f0-9]{64}$/.test(manifest.sourceRevision) ||
    !/^[a-f0-9]{64}$/.test(manifest.contractSchemaSha256)) process.exit(1);
' "${AUDIT_DIRECTORY}/assets/flutter_assets/assets/web/build-provenance.json" || {
  echo "release APK contains invalid build provenance" >&2
  exit 1
}
node "${REPOSITORY_ROOT}/tool/generate-release-provenance.mjs" \
  --verify "${AUDIT_DIRECTORY}/assets/flutter_assets/assets/web/build-provenance.json"

verify_elf_dependencies() {
  local abi="$1"
  local binary="$2"
  local dependency
  while IFS= read -r dependency; do
    case "${dependency}" in
      libc.so|libdl.so|liblog.so|libm.so|libandroid.so) continue ;;
    esac
    if [[ ! -f "${AUDIT_DIRECTORY}/lib/${abi}/${dependency}" ]]; then
      echo "${binary} depends on missing lib/${abi}/${dependency}" >&2
      exit 1
    fi
  done < <(readelf -d "${binary}" | sed -n 's/.*Shared library: \[\([^]]*\)\].*/\1/p')
}

verify_elf_dependencies \
  arm64-v8a \
  "${AUDIT_DIRECTORY}/lib/arm64-v8a/libmiaobb_native_host.so"
verify_elf_dependencies arm64-v8a "${AUDIT_DIRECTORY}/lib/arm64-v8a/libmiaobb_ffmpeg.so"
verify_elf_dependencies arm64-v8a "${AUDIT_DIRECTORY}/lib/arm64-v8a/libmiaobb_ffprobe.so"
python3 "${REPOSITORY_ROOT}/tool/playback-v1/verify-media-toolchain.py" \
  "${AUDIT_DIRECTORY}/lib/arm64-v8a" "${AUDIT_DIRECTORY}/assets/media-toolchain-notices" --android

TEST_MARKERS='MockNativeTransport|NativeMockHost|BV1MOCK|BV1FIXTURE|fixture-user|fixture-model|test-fixtures'
if rg -a -i "${TEST_MARKERS}" \
  "${AUDIT_DIRECTORY}/assets/flutter_assets" \
  "${AUDIT_DIRECTORY}/lib"; then
  echo "release APK contains a test-only runtime marker" >&2
  exit 1
fi

APKSIGNER="${ANDROID_HOME}/build-tools/36.1.0/apksigner"
ZIPALIGN="${ANDROID_HOME}/build-tools/36.1.0/zipalign"
"${ZIPALIGN}" -c -P 16 4 "${APK_PATH}"
"${APKSIGNER}" verify --verbose "${APK_PATH}"
sha256sum "${APK_PATH}"
echo "verified release APK: ${APK_PATH}"
