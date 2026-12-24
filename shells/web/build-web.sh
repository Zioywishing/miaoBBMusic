#!/usr/bin/env bash
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/../.." && pwd)"
DIST_DIR="${SCRIPT_DIR}/dist"
APP_MANIFEST="${REPO_ROOT}/Cargo.toml"

PROFILE="release"
CARGO_PROFILE_ARGS=("--release")
if [[ "${1:-}" == "--debug" ]]; then
  PROFILE="debug"
  CARGO_PROFILE_ARGS=()
elif [[ -n "${1:-}" ]]; then
  echo "Usage: $0 [--debug]" >&2
  exit 2
fi

# macOS Homebrew Emscripten 7.0.2 + LLVM 20 libclang environment.
export EMSDK="${EMSDK:-/opt/homebrew/opt/emscripten/libexec}"
export LIBCLANG_PATH="${LIBCLANG_PATH:-/opt/homebrew/opt/llvm@20/lib}"

if [[ ! -x "${EMSDK}/em++" ]]; then
  echo "error: Emscripten em++ not found at '${EMSDK}/em++' (set EMSDK to override)" >&2
  exit 1
fi
if [[ ! -d "${EMSDK}/cache/sysroot/include" ]]; then
  echo "error: Emscripten sysroot headers not found at '${EMSDK}/cache/sysroot/include'" >&2
  exit 1
fi
if [[ ! -d "${LIBCLANG_PATH}" ]]; then
  echo "error: LIBCLANG_PATH directory not found at '${LIBCLANG_PATH}'" >&2
  exit 1
fi
if [[ ! -f "${APP_MANIFEST}" ]]; then
  echo "error: starter manifest not found at '${APP_MANIFEST}'" >&2
  exit 1
fi

# Thin linker wrapper: Rust 1.95's wasm32-unknown-emscripten target spec appends
# `-fwasm-exceptions` unconditionally, whereas prebuilt `skia-binaries 0.158.0`
# (`libpng`/`libfreetype2`) uses Emscripten JS SjLj (`emscripten_longjmp` + `invoke_*`).
# With `-C panic=abort`, Rust emits zero Wasm EH unwind frames, so stripping `-fwasm-exceptions`
# lets `em++` link genuine `-sSUPPORT_LONGJMP=emscripten` cleanly.
LINKER_WRAPPER="$(mktemp "${TMPDIR:-/tmp}/lim-emxx-XXXXXX")"
trap 'rm -f "${LINKER_WRAPPER}"' EXIT
cat > "${LINKER_WRAPPER}" <<EOF
#!/usr/bin/env bash
args=()
for arg in "\$@"; do
  if [[ "\$arg" != "-fwasm-exceptions" ]]; then
    args+=("\$arg")
  fi
done
exec "${EMSDK}/em++" "\${args[@]}"
EOF
chmod +x "${LINKER_WRAPPER}"

# Strictly target-scoped env vars so host build scripts & proc-macros are never polluted.
export CC_wasm32_unknown_emscripten="${EMSDK}/emcc"
export CXX_wasm32_unknown_emscripten="${EMSDK}/em++"
export AR_wasm32_unknown_emscripten="${EMSDK}/emar"
export CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_LINKER="${LINKER_WRAPPER}"
export BINDGEN_EXTRA_CLANG_ARGS_wasm32_unknown_emscripten="--target=wasm32-unknown-emscripten -DEMSCRIPTEN=1 -D__EMSCRIPTEN__=1 -fvisibility=default --sysroot=${EMSDK}/cache/sysroot -isystem${EMSDK}/cache/sysroot/include"

# Locked Emscripten C exports matching shells/web/index.html
EXPORTED_FUNCTIONS="_app_resize,_app_frame,_app_async_tick,_app_next_wakeup_ms,_app_pointer,_app_context,_app_destroy"


# Must link via em++ (not emcc) so Skia/SkParagraph C++ symbols resolve cleanly.
WEB_OPT_FLAGS=""
if [[ "${PROFILE}" == "release" ]]; then
  WEB_OPT_FLAGS="-C link-arg=-Oz -C link-arg=-sASSERTIONS=0"
fi

export CARGO_TARGET_WASM32_UNKNOWN_EMSCRIPTEN_RUSTFLAGS="\
-C panic=abort \
${WEB_OPT_FLAGS} \
-C link-arg=-sUSE_WEBGL2=1 \
-C link-arg=-sFULL_ES3=1 \
-C link-arg=-sSUPPORT_LONGJMP=emscripten \
-C link-arg=-sALLOW_MEMORY_GROWTH=1 \
-C link-arg=-sINITIAL_MEMORY=67108864 \
-C link-arg=-sSTACK_SIZE=2097152 \
-C link-arg=-sENVIRONMENT=web \
-C link-arg=-sMODULARIZE=1 \
-C link-arg=-sEXPORT_ES6=1 \
-C link-arg=-sEXPORT_NAME=createStarterModule \
-C link-arg=-sINVOKE_RUN=0 \
-C link-arg=-sEXPORTED_FUNCTIONS=${EXPORTED_FUNCTIONS}"

echo "[build-web] Compiling starter (${PROFILE}, wasm32-unknown-emscripten, --features web-gl, --bin starter)..."
cargo build \
  ${CARGO_PROFILE_ARGS[@]+"${CARGO_PROFILE_ARGS[@]}"} \
  --target wasm32-unknown-emscripten \
  --manifest-path "${APP_MANIFEST}" \
  --features web-gl \
  --bin starter

TARGET_ROOT="${CARGO_TARGET_DIR:-${REPO_ROOT}/target}"
OUT_DIR="${TARGET_ROOT}/wasm32-unknown-emscripten/${PROFILE}"

mkdir -p "$DIST_DIR"
cp "$OUT_DIR/starter.js" "$OUT_DIR/starter.wasm" "$SCRIPT_DIR/index.html" "$REPO_ROOT/assets/lim.svg" "$DIST_DIR/"
