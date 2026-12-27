#!/usr/bin/env bash
set -euo pipefail
here=$(cd -- "$(dirname -- "$0")" && pwd)
dest=${1:-"$PWD/rewind.mbx"}
if (( $# > 0 )); then shift; fi
exec python3 -B "$here/../../mbx/pack.py" "$here" "$dest" "$@"
