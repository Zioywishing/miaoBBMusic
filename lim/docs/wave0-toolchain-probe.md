# Wave 0 Toolchain Probe Report — Android ARM64 & Web Emscripten

**Author**: Wave 0 Agent A2+A3  
**Date**: 2026-12-17  
**Baseline**: `lim-ui-core 0.1.0` (`taffy 0.16.1`, `skia-safe 0.158.0`, `skia-bindings 0.158.0`), `rquickjs 0.15.0` (`bindgen` feature)  
**Scope**: Real end-to-end cross-compilation, linking, ELF/ABI inspection, and Wasm Node execution proofs prior to Wave 2.

---

## 1. Executive Summary

Both non-macOS target toolchains are **VERIFIED GREEN** with real linked artifacts combining `lim-ui-core` + `skia-safe 0.158` + `rquickjs 0.15` (`bindgen`) in the same binary:

| Target | Toolchain | `skia-safe 0.158` Features | `rquickjs 0.15` (`bindgen`) | Artifact & Size | Verification Result |
|---|---|---|---|---|---|
| `aarch64-linux-android` (`minSdk 26`) | NDK `28.2.13676358` + Android SDK `ninja` | `ganesh, gl, egl, textlayout` (full Skia source build) | `JSValue` = 16-byte struct (`align 8`) | `liblim_android_probe.so`: **6.4 MB** unstripped / **4.8 MB** stripped (**2.08 MB** gzip) | **PASS** — ELF64 aarch64, all 4 `LOAD` segments `Align 0x4000` (16KB), single export `lim_android_probe_run`, 0 unresolved QuickJS/Skia symbols |
| `aarch64-linux-android` (`minSdk 26`) | NDK `27.2.12479018` + Homebrew `llvm@20` `libclang` | `ganesh, gl, vulkan, textlayout` (**prebuilt `skia-binaries` cache**) | `JSValue` = 16-byte struct (`align 8`) | `liblim_android_probe_prebuilt.so`: **6.5 MB** unstripped (12.0s clean build!) | **PASS** — Prebuilt Skia download succeeded, all 4 `LOAD` segments `Align 0x4000` (16KB), `libEGL.so` + `libGLESv2.so` linked cleanly |
| `wasm32-unknown-emscripten` | Homebrew Emscripten `7.0.2-git` (`em++` linker) + Homebrew `llvm@20` `libclang` | `ganesh, gl, textlayout` (**prebuilt `skia-binaries` cache**) | `JSValue = u64` (32-bit NaN-boxing) | `lim_web_probe.wasm`: **3.6 MB** (**1.38 MB** gzip) + `lim-web-probe.js`: **101 KB** | **PASS** — Linked with `em++` (incl. Ganesh WebGL2 symbols) and **executed live in Node v26.14.0** (QuickJS + `UiEngine` + SkSL + `FontCollection` all passed) |

---

## 2. Host & Toolchain Environment Observed

| Component | Path / Version |
|---|---|
| Host OS / Arch | macOS `arm64-apple-darwin` |
| Rust Toolchain | `rustc 1.95.0 (59807616e 2026-04-14)` |
| Installed Rust Targets | `aarch64-apple-darwin`, `aarch64-linux-android`, `wasm32-unknown-emscripten`, `wasm32-unknown-unknown` |
| Android NDK (Primary) | `/Users/zyb/Library/Android/sdk/ndk/28.2.13676358` (ships universal arm64+x86_64 `libclang.dylib`) |
| Android NDK (Compat) | `/Users/zyb/Library/Android/sdk/ndk/27.2.12479018` (**no** `libclang.dylib` in toolchain `lib/`) |
| Ninja (for Skia source builds) | `/Users/zyb/Library/Android/sdk/cmake/3.22.1/bin/ninja` (not in default `PATH`) |
| Emscripten | `/opt/homebrew/opt/emscripten/libexec` (`emcc 7.0.2-git`, bundled Clang `24.0.0git`, `EXPECTED_LLVM_VERSION = 24`) |
| Host `libclang` | `/opt/homebrew/opt/llvm@20/lib/libclang.dylib` (Mach-O arm64, LLVM 20.1.8) |
| Node.js | `v26.14.0` (`/opt/homebrew/opt/node/bin/node`) |

---

## 3. Critical Engineering Findings & Resolved Friction (for Wave 2)

### Finding 1 — Android `skia-safe` `"egl"` Feature Causes Prebuilt Cache Miss (404) & Is Redundant on Android
- Enabling `features = ["ganesh", "gl", "egl", "textlayout"]` on `aarch64-linux-android` requests:
  `skia-binaries-92f4495fa0fd94959e3b-aarch64-linux-android-egl-ganesh-gl-jpegd-jpege-pdf-textlayout.tar.gz`, which **returns HTTP 404** and falls back to a full Skia source build (requiring `SKIA_NINJA_COMMAND=/Users/zyb/Library/Android/sdk/cmake/3.22.1/bin/ninja`, ~1m56s).
- Root cause verified in `skia-bindings-0.158.0/skia/BUILD.gn:982-995`:
  ```gn
  if (skia_use_gl) {
    if (is_android) {
      sources += [
        "src/gpu/ganesh/gl/egl/GrGLMakeEGLInterface.cpp",
        "src/gpu/ganesh/gl/egl/GrGLMakeNativeInterface_egl.cpp",
      ]
      sources += skia_android_gl_sources
    } else if (skia_use_egl) { ... }
  ```
  On Android (`is_android == true`), `features = ["ganesh", "gl", "textlayout"]` (or `["ganesh", "gl", "vulkan", "textlayout"]`) **already compiles Android's EGL interface**, links `-lEGL -lGLESv2`, exposes `skia_safe::gpu::gl::Interface::new_native()` (backed by `GrGLMakeNativeInterface_egl.cpp`), AND **hits the official prebuilt `skia-binaries` cache** (~12s clean build, zero `ninja` required).
- **Wave 2 Recommendation**: On `aarch64-linux-android`, depend on `skia-safe` with `features = ["ganesh", "gl", "vulkan", "textlayout"]` (or `["ganesh", "gl", "textlayout"]`) — **do NOT enable `"egl"` on Android** unless explicitly calling `skia_safe::gpu::interfaces::make_egl()` and opting into Skia source builds.

### Finding 2 — NDK 28.2 vs NDK 27.2 `libclang.dylib` Difference
- NDK `28.2.13676358` ships a universal (`arm64` + `x86_64`) `libclang.dylib` under `toolchains/llvm/prebuilt/darwin-x86_64/lib/`.
- NDK `27.2.12479018` does **not** ship `libclang.dylib` there; pointing `LIBCLANG_PATH` to NDK 27.2's `lib/` fails `bindgen`.
- Setting `LIBCLANG_PATH=/opt/homebrew/opt/llvm@20/lib` works cleanly for **NDK 27.2**, **NDK 28.2**, and **Emscripten 7.0.2**.
- Always use target-scoped env vars (`CC_aarch64_linux_android`, `BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android`, `CC_wasm32_unknown_emscripten`, `BINDGEN_EXTRA_CLANG_ARGS_wasm32_unknown_emscripten`) so host proc-macros are never polluted with cross-target flags.

### Finding 3 — Web Emscripten Must Link with `em++` (Not `emcc`)
- Linking `lim-ui-core` + `skia-safe` with `linker = ".../emcc"` fails in `wasm-ld` with undefined C++ symbols (`operator new(unsigned long)`, `operator delete(void*, unsigned long)` from `libskparagraph.FontCollection.o`) because `emcc` does not link `libc++`/`libc++abi` by default.
- Switching the Cargo target linker to `linker = "/opt/homebrew/opt/emscripten/libexec/em++"` (or passing `-sDEFAULT_TO_CXX`) resolves all C++ symbols cleanly on the first try.

### Finding 4 — Emscripten LLVM 24 vs Host `llvm@20` `libclang` (Section 16.3 Risk Closed)
- `skia-bindings 0.158.0` hits the official prebuilt cache (`skia-binaries-92f4495fa0fd94959e3b-wasm32-unknown-emscripten-ganesh-gl-jpegd-jpege-pdf-textlayout.tar.gz`), so Skia's own bindgen/GN path does not run at all when using the standard feature set.
- `rquickjs-sys 0.15.0` runs `bindgen` using `LIBCLANG_PATH=/opt/homebrew/opt/llvm@20/lib` against Emscripten `7.0.2`'s `cache/sysroot/include` headers with `--target=wasm32-unknown-emscripten -DEMSCRIPTEN=1 -D__EMSCRIPTEN__=1 -fvisibility=default --sysroot=$EMSDK/cache/sysroot -isystem$EMSDK/cache/sysroot/include`.
- Generated bindings produce `pub type JSValue = u64;` (32-bit NaN-boxing ABI), matching QuickJS C objects compiled by `emcc 7.0.2`, proven by live execution of `Promise`, `Float32Array`, `BigInt`, Unicode/Emoji, native Rust callbacks, and JS exception catching inside Node.

### Finding 5 — `rquickjs 0.15` API Notes Observed
- Microtask/Promise draining on `Ctx` uses `ctx.drain_jobs()` (not `Runtime::execute_pending_job()`).
- `TypedArray::as_slice()` is `unsafe` (caller guarantees no JS mutation while borrowing the slice).

---

## 4. Android ARM64 (`aarch64-linux-android`, `minSdk 26`) — Verified Recipe & Outputs

Probe crate location: `/tmp/lim-w0-android-probe/` (NDK 28.2 + `egl` source build) and `/tmp/lim-w0-android-probe-ndk27/` (NDK 27.2 + `vulkan` prebuilt fast path).

### 4.1 `.cargo/config.toml` Snippet (NDK 28.2 Primary)

```toml
[target.aarch64-linux-android]
linker = "/Users/zyb/Library/Android/sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/darwin-x86_64/bin/aarch64-linux-android26-clang"
ar = "/Users/zyb/Library/Android/sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/darwin-x86_64/bin/llvm-ar"
rustflags = [
    "-C", "link-arg=-Wl,-z,max-page-size=16384",
]
```

*(For NDK 27.2 compatibility, replace `28.2.13676358` with `27.2.12479018`.)*

### 4.2 Reproducible Build Commands

**A. Recommended Fast Path (Prebuilt Skia `ganesh, gl, vulkan, textlayout`, ~12s clean build, NDK 28.2 or 27.2):**

```bash
export ANDROID_NDK=/Users/zyb/Library/Android/sdk/ndk/28.2.13676358
export NDK_TOOLCHAIN="$ANDROID_NDK/toolchains/llvm/prebuilt/darwin-x86_64"
export CC_aarch64_linux_android="$NDK_TOOLCHAIN/bin/aarch64-linux-android26-clang"
export CXX_aarch64_linux_android="$NDK_TOOLCHAIN/bin/aarch64-linux-android26-clang++"
export AR_aarch64_linux_android="$NDK_TOOLCHAIN/bin/llvm-ar"
export LIBCLANG_PATH="/opt/homebrew/opt/llvm@20/lib"
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=$NDK_TOOLCHAIN/sysroot --target=aarch64-linux-android26"

cargo build --release --target aarch64-linux-android
```

**B. Full Skia Source Build Path (required only when enabling non-cached features like `"egl"`):**

Add `SKIA_NINJA_COMMAND` (and optionally use NDK 28.2's own `LIBCLANG_PATH="$NDK_TOOLCHAIN/lib"`):

```bash
export ANDROID_NDK=/Users/zyb/Library/Android/sdk/ndk/28.2.13676358
export NDK_TOOLCHAIN="$ANDROID_NDK/toolchains/llvm/prebuilt/darwin-x86_64"
export CC_aarch64_linux_android="$NDK_TOOLCHAIN/bin/aarch64-linux-android26-clang"
export CXX_aarch64_linux_android="$NDK_TOOLCHAIN/bin/aarch64-linux-android26-clang++"
export AR_aarch64_linux_android="$NDK_TOOLCHAIN/bin/llvm-ar"
export LIBCLANG_PATH="$NDK_TOOLCHAIN/lib"
export BINDGEN_EXTRA_CLANG_ARGS_aarch64_linux_android="--sysroot=$NDK_TOOLCHAIN/sysroot --target=aarch64-linux-android26"
export SKIA_NINJA_COMMAND="/Users/zyb/Library/Android/sdk/cmake/3.22.1/bin/ninja"

cargo build --release --target aarch64-linux-android
```

### 4.3 Real Observed Verification Outputs (NDK 28.2, `ganesh+gl+egl+textlayout`)

**Artifact sizes:**
```text
6.4M  /tmp/lim-w0-android-probe/target/aarch64-linux-android/release/liblim_android_probe.so (unstripped)
4.8M  /tmp/lim-w0-android-probe/liblim_android_probe.stripped.so (llvm-strip)
2,180,489 bytes (~2.08 MB) gzipped stripped .so
```

**`file` output:**
```text
/tmp/lim-w0-android-probe/target/aarch64-linux-android/release/liblim_android_probe.so: ELF 64-bit LSB shared object, ARM aarch64, version 1 (SYSV), dynamically linked, not stripped
```

**`llvm-readelf -l` (16KB page-size compliance verified — ALL 4 `LOAD` segments `Align 0x4000`):**
```text
Program Headers:
  Type           Offset   VirtAddr           PhysAddr           FileSiz  MemSiz   Flg Align
  PHDR           0x000040 0x0000000000000040 0x0000000000000040 0x000230 0x000230 R   0x8
  LOAD           0x000000 0x0000000000000000 0x0000000000000000 0x117d3c 0x117d3c R   0x4000
  LOAD           0x117d40 0x000000000011bd40 0x000000000011bd40 0x389f50 0x389f50 R E 0x4000
  LOAD           0x4a1c90 0x00000000004a9c90 0x00000000004a9c90 0x01bf98 0x01c370 RW  0x4000
  LOAD           0x4bdc28 0x00000000004c9c28 0x00000000004c9c28 0x0020b0 0x0052a8 RW  0x4000
  DYNAMIC        0x4bcb10 0x00000000004c4b10 0x00000000004c4b10 0x0001d0 0x0001d0 RW  0x8
  GNU_RELRO      0x4a1c90 0x00000000004a9c90 0x00000000004a9c90 0x01bf98 0x01c370 R   0x1
  GNU_EH_FRAME   0x089db4 0x0000000000089db4 0x0000000000089db4 0x014884 0x014884 R   0x4
  GNU_STACK      0x000000 0x0000000000000000 0x0000000000000000 0x000000 0x000000 RW  0x0
  NOTE           0x000270 0x0000000000000270 0x0000000000000270 0x000098 0x000098 R   0x4
```

**`llvm-readelf -d` (`NEEDED` shared libraries — zero `libc++_shared.so` dependency, `c++_static` + `c++abi` linked cleanly):**
```text
  0x0000000000000001 (NEEDED)       Shared library: [liblog.so]
  0x0000000000000001 (NEEDED)       Shared library: [libEGL.so]
  0x0000000000000001 (NEEDED)       Shared library: [libGLESv2.so]
  0x0000000000000001 (NEEDED)       Shared library: [libdl.so]
  0x0000000000000001 (NEEDED)       Shared library: [libm.so]
  0x0000000000000001 (NEEDED)       Shared library: [libc.so]
  0x000000000000001e (FLAGS)        BIND_NOW
  0x000000006ffffffb (FLAGS_1)      NOW
```

**`llvm-nm -D` & internal symbol checks:**
```text
=== llvm-nm -D --defined-only ===
000000000011fd4c T lim_android_probe_run

=== llvm-nm -D -u (QuickJS/Skia unresolved check) ===
ZERO unresolved QuickJS/Skia symbols!

=== Internal resolved QuickJS + Skia + Ganesh EGL + TextLayout symbols (llvm-nm) ===
000000000043059c t C_FontCollection_new
00000000003f7424 t C_GrDirectContext_MakeGL
00000000003f73b8 t C_GrGLInterface_MakeNativeInterface
0000000000430578 t C_GrGLInterfaces_MakeEGL
00000000003f6d70 t C_SkSurfaces_Raster
0000000000154dc8 t JS_Eval
00000000001266f4 t JS_NewRuntime
```

**Generated `rquickjs-sys` `JSValue` layout (`aarch64-linux-android`):**
```rust
pub struct JSValue {
    pub u: JSValueUnion,
    pub tag: i64,
}
const _: () = {
    ["Size of JSValue"][::core::mem::size_of::<JSValue>() - 16usize];
    ["Alignment of JSValue"][::core::mem::align_of::<JSValue>() - 8usize];
    ["Offset of field: JSValue::u"][::core::mem::offset_of!(JSValue, u) - 0usize];
    ["Offset of field: JSValue::tag"][::core::mem::offset_of!(JSValue, tag) - 8usize];
};
```

### 4.4 Real Observed Verification Outputs (NDK 27.2 Compat + Prebuilt `ganesh+gl+vulkan+textlayout`)

```text
Finished `release` profile [optimized] target(s) in 12.01s
TRYING TO DOWNLOAD AND INSTALL SKIA BINARIES: 0.158.0/92f4495fa0fd94959e3b-aarch64-linux-android-ganesh-gl-jpegd-jpege-pdf-textlayout-vulkan
DOWNLOAD AND INSTALL SUCCEEDED

LOAD  0x000000 0x0000000000000000 0x0000000000000000 0x1186dc 0x1186dc R   0x4000
LOAD  0x1186e0 0x000000000011c6e0 0x000000000011c6e0 0x38ec90 0x38ec90 R E 0x4000
LOAD  0x4a7370 0x00000000004af370 0x00000000004af370 0x01bfc0 0x01cc90 RW  0x4000
LOAD  0x4c3330 0x00000000004cf330 0x00000000004cf330 0x0020b0 0x0052b0 RW  0x4000

NEEDED: [liblog.so], [libEGL.so], [libGLESv2.so], [libdl.so], [libm.so], [libc.so]
00000000001206e4 T lim_android_probe_run
6.5M liblim_android_probe_prebuilt.so
```

---

## 5. Web Emscripten (`wasm32-unknown-emscripten`) — Verified Recipe & Outputs

Probe crate location: `/tmp/lim-w0-web-probe/`.

### 5.1 `.cargo/config.toml` Snippet

```toml
[target.wasm32-unknown-emscripten]
linker = "/opt/homebrew/opt/emscripten/libexec/em++"
rustflags = [
    "-C", "link-arg=-sALLOW_MEMORY_GROWTH=1",
    "-C", "link-arg=-sINITIAL_MEMORY=67108864",
    "-C", "link-arg=-sSTACK_SIZE=2097152",
    "-C", "link-arg=-sUSE_WEBGL2=1",
    "-C", "link-arg=-sFULL_ES3=1",
    "-C", "link-arg=-sENVIRONMENT=node,web",
]
```

*(For production browser-only bundles in `shells/web`, change `-sENVIRONMENT=web` and add `-sMODULARIZE=1 -sEXPORT_ES6=1` as needed.)*

### 5.2 Reproducible Build & Node Execution Commands

```bash
export EMSDK=/opt/homebrew/opt/emscripten/libexec
export CC_wasm32_unknown_emscripten="$EMSDK/emcc"
export CXX_wasm32_unknown_emscripten="$EMSDK/em++"
export AR_wasm32_unknown_emscripten="$EMSDK/emar"
export LIBCLANG_PATH="/opt/homebrew/opt/llvm@20/lib"
export BINDGEN_EXTRA_CLANG_ARGS_wasm32_unknown_emscripten="--target=wasm32-unknown-emscripten -DEMSCRIPTEN=1 -D__EMSCRIPTEN__=1 -fvisibility=default --sysroot=$EMSDK/cache/sysroot -isystem$EMSDK/cache/sysroot/include"

cargo build --release --target wasm32-unknown-emscripten
node target/wasm32-unknown-emscripten/release/lim-web-probe.js
```

### 5.3 Real Observed Build & Live Node Execution Outputs

**`skia-bindings` prebuilt cache download:**
```text
TRYING TO DOWNLOAD AND INSTALL SKIA BINARIES: 0.158.0/92f4495fa0fd94959e3b-wasm32-unknown-emscripten-ganesh-gl-jpegd-jpege-pdf-textlayout
  FROM: https://github.com/rust-skia/skia-binaries/releases/download/0.158.0/skia-binaries-92f4495fa0fd94959e3b-wasm32-unknown-emscripten-ganesh-gl-jpegd-jpege-pdf-textlayout.tar.gz
DOWNLOAD AND INSTALL SUCCEEDED
```

**Generated `rquickjs-sys` `JSValue` layout (`wasm32-unknown-emscripten`):**
```rust
pub type JSValue = u64;
pub type JSCFunction = ::core::option::Option<
    unsafe extern "C" fn(
        ctx: *mut JSContext,
        this_val: JSValue,
        argc: ::core::ffi::c_int,
        argv: *mut JSValue,
    ) -> JSValue,
>;
```

**Artifact sizes (with Ganesh WebGL2 `make_web_gl` + `make_gl` forced into link graph):**
```text
101K  target/wasm32-unknown-emscripten/release/lim-web-probe.js
3.6M  target/wasm32-unknown-emscripten/release/lim_web_probe.wasm
1,442,927 bytes (~1.38 MB) gzipped .wasm
```

**Real `node v26.14.0` execution output (exit code `0`):**
```json
{
  "status": "ok",
  "target": "wasm32-unknown-emscripten",
  "quickjs": {
    "arith": 3,
    "float32_sum": 11.00,
    "bigint": "4611686018427387911",
    "emoji": "LIM 玻璃 🔬",
    "native_fn": 42,
    "promise_val": 42,
    "promise_jobs": 2,
    "exception_caught": true
  },
  "ui_engine": {
    "draw_calls": 1,
    "pixel_rgba": [26, 128, 230, 255]
  },
  "sksl": {
    "compiled": true,
    "uniform_size": 16,
    "pixel_rgba": [204, 64, 102, 255]
  },
  "textlayout": {
    "font_fallback_enabled": true
  }
}
```

Verification breakdown of observed pixels:
- `lim-ui-core` `UiEngine` laid out a `32x32` child node inside a `64x64` viewport via Taffy `0.16.1`, compiled the `RenderPlan`, replayed onto `skia_safe::surfaces::raster_n32_premul((64, 64))` with `Color4f(0.1, 0.5, 0.9, 1.0)`, and read back `[26, 128, 230, 255]` at `(16, 16)`.
- SkSL `RuntimeEffect::make_for_shader` compiled and executed `uniform half4 u_color = (0.8, 0.25, 0.4, 1.0)` on CPU Skia inside Wasm, reading back `[204, 64, 102, 255]` at `(8, 8)`.
- `rquickjs 0.15` executed JS arithmetic, `Float32Array` zero-copy slice readback, `BigInt`, UTF-8/Emoji strings, Rust host function callbacks, chained `Promise` microtasks (`ctx.drain_jobs()`), and JS `TypeError` exception catching cleanly inside Wasm.

---

## 6. Wave 2 Integration Checklist

1. **`bindings/lim-rquickjs/Cargo.toml`**: Enable `rquickjs` `bindgen` conditionally via `[target.'cfg(any(target_os = "android", target_os = "emscripten"))'.dependencies]` so `aarch64-apple-darwin` keeps fast bundled bindings while Android and Emscripten automatically run `bindgen`.
2. **Android `skia-safe` features**: Use `features = ["ganesh", "gl", "vulkan", "textlayout"]` (without `"egl"`) to hit official `skia-binaries 0.158.0` prebuilts; use `skia_safe::gpu::gl::Interface::new_native()` for the GLES/EGL fallback path. Keep `-C link-arg=-Wl,-z,max-page-size=16384` mandatory in `shells/android`.
3. **Web Emscripten linker**: Always configure `linker = ".../em++"` (never `emcc`) with `-sUSE_WEBGL2=1 -sFULL_ES3=1 -sALLOW_MEMORY_GROWTH=1 -sSTACK_SIZE=2097152`.
4. **CI / Dev env bootstrap**: Provide a thin shell wrapper or `.env` recipe setting target-scoped `CC_*`/`CXX_*`/`AR_*`/`BINDGEN_EXTRA_CLANG_ARGS_*`, `ANDROID_NDK`, `EMSDK`, and `LIBCLANG_PATH=/opt/homebrew/opt/llvm@20/lib` without polluting host `CC`/`CFLAGS`.
