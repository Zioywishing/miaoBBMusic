/**
 * Lazy host text-font initialization hook (`globalThis.__limEnsureTextFonts`).
 *
 * On Linux, SkParagraph resolves its default paragraph style (`"sans-serif"`)
 * before shaping the first text run, causing Fontconfig to open hundreds of
 * generic faces per weight. Calling `ensureTextFonts()` right before mounting
 * the first `LimText` installs a lightweight local `"sans-serif"` alias in the
 * host `TextAdapterStore` without paying Fontconfig initialization cost on
 * text-free startup/skeleton frames.
 */

interface FontGlobalScope {
  readonly __limEnsureTextFonts?: (() => void) | undefined;
}

let ensured = false;

export function ensureTextFonts(): void {
  if (ensured) return;
  const hook = (globalThis as unknown as FontGlobalScope).__limEnsureTextFonts;
  if (typeof hook === 'function') {
    ensured = true;
    hook();
  }
}
