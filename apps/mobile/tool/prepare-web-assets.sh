#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPOSITORY_ROOT="$(cd "${SCRIPT_DIR}/../../.." && pwd)"
WEB_DIST="${MIAOBB_WEB_DIST:-${REPOSITORY_ROOT}/apps/web/dist}"
ASSET_ROOT="${REPOSITORY_ROOT}/apps/mobile/assets/web"

if [[ ! -f "${WEB_DIST}/index.html" ]]; then
  echo "Web release output is missing: ${WEB_DIST}/index.html" >&2
  echo "Build apps/web before preparing the mobile package." >&2
  exit 1
fi

if ! find "${WEB_DIST}/assets" -maxdepth 1 -type f -name '*.js' -print -quit | grep -q .; then
  echo "Web release output has no JavaScript bundle: ${WEB_DIST}/assets" >&2
  exit 1
fi

mkdir -p "${ASSET_ROOT}"
rsync -a --delete "${WEB_DIST}/" "${ASSET_ROOT}/"

if rg -n -i 'MockNativeTransport|NativeMockHost|BV1MOCK|fixture-user|sourceMode.{0,4}fixture' "${ASSET_ROOT}"; then
  echo "Web release assets contain test-only mock or fixture markers" >&2
  exit 1
fi
