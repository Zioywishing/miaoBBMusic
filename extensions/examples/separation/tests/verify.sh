#!/usr/bin/env bash
set -euo pipefail
umask 077
here=$(cd -- "$(dirname -- "$0")" && pwd)
root=$(cd -- "$here/../../../.." && pwd)
target=${FAST_TARGET:-"$root/target"}
out=${FAST_OUT:-"$root/artifacts/lim-migration/final-e2e/separation-cache"}
export TMPDIR="$out" OPENBLAS_NUM_THREADS=1 NODE_DISABLE_COMPILE_CACHE=1
unset NODE_COMPILE_CACHE
ulimit -c 0
lib="$target/mnn-sdk/linux_x64/mnn_3.6.2_linux_x64_cpu_opencl_vulkan/lib/Release"
mkdir -p "$out"
tmp=$(mktemp -d "$out/test.XXXXXXXX")
trap 'rm -f "$tmp/desktop"; rmdir "$tmp"' EXIT
c++ -std=c++17 -O3 -ffp-contract=off -Wall -Wextra -Werror -DFAST_DESKTOP_TEST \
  -isystem "$target/mnn-headers/include" "$here/desktop.cpp" -L"$lib" -Wl,-rpath,"$lib" -lMNN -o "$tmp/desktop"
"$target/gpu-model-tools/bin/python" -IB "$here/verify.py" "$tmp/desktop" "${FAST_FIXTURES:-$target/separation-fixtures}"
