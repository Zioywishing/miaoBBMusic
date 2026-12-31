/**
 * Native sandboxed MBX 3 extension panel surface adapter over
 * `globalThis.__lim_extension_panel`.
 *
 * The isolated author QuickJS sub-VM (`src/extension_panel.rs`) executes strictly
 * inside Rust and records a clipped `sk::Picture` plus declarative hit zones.
 * TS only mounts the resulting reactive picture handle and positions hit overlays.
 */

import type { NodeHandle, ReactivePictureHandle, SlotHandle } from '@lim/ui-core';

export interface ExtensionPanelBindResult {
  readonly id: number;
  readonly picture: ReactivePictureHandle;
}

export interface LimExtensionPanelGlobal {
  bind(
    node: NodeHandle,
    pluginId: string,
    versionSlot: SlotHandle<'scalar'>,
    mount?: string | undefined,
    revision?: number | undefined,
  ): ExtensionPanelBindResult;
  update(
    id: number,
    pluginId: string,
    mount?: string | undefined,
    revision?: number | undefined,
  ): boolean;
  unbind(id: number): boolean;
}

interface ExtensionPanelGlobalScope {
  __lim_extension_panel?: LimExtensionPanelGlobal | undefined;
}

const g = globalThis as unknown as ExtensionPanelGlobalScope;

export function hostExtensionPanel(): LimExtensionPanelGlobal | null {
  return g.__lim_extension_panel ?? null;
}
