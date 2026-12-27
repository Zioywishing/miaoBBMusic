#!/usr/bin/env bash
# Developer transport only. Only the non-production host is debuggable at this ID.
set -euo pipefail
pkg=com.miaobili.lim.mbxlab.fixtures
bundle=${1:?Pass a trusted .mbx file}
[[ "$bundle" = *.mbx && -r "$bundle" ]]
sha=$(sha256sum -- "$bundle" | cut -d' ' -f1)
adb shell "am force-stop $pkg;run-as $pkg mkdir -p files"
adb shell -T "run-as $pkg tee files/import.mbx >/dev/null" < "$bundle"
adb shell -T "run-as $pkg tee files/import.sha256 >/dev/null" <<< "$sha"
adb shell "run-as $pkg sha256sum files/import.mbx" | grep -F "$sha"
