#!/usr/bin/env bash
set -euo pipefail

DEVICE_ID="${MIAOBB_ANDROID_DEVICE:-emulator-5554}"
CDP_PORT="${MIAOBB_CDP_PORT:-9223}"
PACKAGE_NAME="com.miaobb.music.miaobbmusic_mobile"

timeout 30 adb -s "${DEVICE_ID}" shell am force-stop "${PACKAGE_NAME}"
if [[ "${MIAOBB_PRESERVE_APP_DATA:-0}" != "1" ]]; then
  timeout 30 adb -s "${DEVICE_ID}" shell pm clear "${PACKAGE_NAME}" >/dev/null
fi
timeout 30 adb -s "${DEVICE_ID}" shell am start -n "${PACKAGE_NAME}/.MainActivity" >/dev/null

pid=""
for _ in $(seq 1 30); do
  pid="$(timeout 15 adb -s "${DEVICE_ID}" shell pidof "${PACKAGE_NAME}" 2>/dev/null | tr -d '\r' || true)"
  [[ -n "${pid}" ]] && break
done
if [[ -z "${pid}" ]]; then
  echo "Android application process did not start" >&2
  exit 1
fi

timeout 30 adb -s "${DEVICE_ID}" forward --remove "tcp:${CDP_PORT}" 2>/dev/null || true
timeout 30 adb -s "${DEVICE_ID}" forward "tcp:${CDP_PORT}" "localabstract:webview_devtools_remote_${pid}" >/dev/null

for _ in $(seq 1 180); do
  targets="$(curl --max-time 15 -fsS "http://127.0.0.1:${CDP_PORT}/json/list" 2>/dev/null || true)"
  if grep -q 'webSocketDebuggerUrl' <<<"${targets}"; then
    echo "${targets}"
    exit 0
  fi
  sleep 1
done

echo "WebView CDP target was not ready for Android PID ${pid}" >&2
exit 1
