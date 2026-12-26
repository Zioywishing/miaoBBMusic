export * from './types';
export { getLimCore, engine, taffy, skia, hexColor4f } from './core';

import type { LimCoreGlobal } from './types';

declare global {
  // Installed by `bindings/lim-rquickjs` into the QuickJS global object.
  // eslint-disable-next-line no-var
  var __lim_core: LimCoreGlobal | undefined;
}
