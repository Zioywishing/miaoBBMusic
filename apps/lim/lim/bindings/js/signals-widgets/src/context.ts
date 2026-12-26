/**
 * Injectable Widget Context (`@lim/signals-widgets`).
 *
 * Supplies viewport, root node, interaction/text-input registries, font scaling, high-contrast,
 * focus ring slot, and color palette cleanly without coupling any widget to a specific app.
 */

import type { Color4f, NodeHandle, RuntimeEffectHandle, SlotKind } from '@lim/ui-core';
import type { Accessor, LimSlotRef } from '@lim/signals-runtime';
import type { InteractionRegistry } from './interactionRegistry';
import type { TextInputRegistry } from './textInputBridge';

export enum LimColorScheme {
  Dark = 'dark',
  Light = 'light',
}

export interface LimWidgetPalette {
  readonly inkPrimary: Color4f;
  readonly inkSecondary: Color4f;
  readonly inkTertiary: Color4f;
  readonly accent: Color4f;
  readonly hairlineFocus: Color4f;
}

export const DEFAULT_DARK_PALETTE: LimWidgetPalette = Object.freeze<LimWidgetPalette>({
  inkPrimary: [0.953, 0.949, 0.933, 1.0],
  inkSecondary: [0.647, 0.635, 0.608, 1.0],
  inkTertiary: [0.478, 0.467, 0.443, 1.0],
  accent: [0.894, 0.722, 0.478, 1.0],
  hairlineFocus: [0.894, 0.722, 0.478, 0.65],
});

export const DEFAULT_LIGHT_PALETTE: LimWidgetPalette = Object.freeze<LimWidgetPalette>({
  inkPrimary: [0.078, 0.082, 0.094, 1.0],
  inkSecondary: [0.353, 0.345, 0.329, 1.0],
  inkTertiary: [0.522, 0.514, 0.494, 1.0],
  accent: [0.686, 0.478, 0.212, 1.0],
  hairlineFocus: [0.686, 0.478, 0.212, 0.65],
});

export interface LimViewportMetrics {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly safeAreaLeft: Accessor<number>;
  readonly safeAreaTop: Accessor<number>;
  readonly safeAreaRight: Accessor<number>;
  readonly safeAreaBottom: Accessor<number>;
}

export interface LimWidgetsContext {
  readonly viewportId: number;
  readonly rootNode: NodeHandle;
  readonly interactions: InteractionRegistry;
  readonly textInputs: TextInputRegistry;
  readonly viewport: LimViewportMetrics;
  readonly defaultFontFamily?: string | undefined;
  readonly fontScale?: Accessor<number> | undefined;
  readonly highContrast?: Accessor<boolean> | undefined;
  readonly colorScheme?: Accessor<LimColorScheme> | undefined;
  readonly focusRingRectSlot?: LimSlotRef<SlotKind.Vec4> | undefined;
  readonly focusRingEffect?: RuntimeEffectHandle | undefined;
  readonly focusRingZIndex?: number | undefined;
  readonly selectionOverlayZIndex?: number | undefined;
  readonly resolvePalette?:
    | ((scheme: LimColorScheme, highContrast: boolean) => LimWidgetPalette)
    | undefined;
}

let activeWidgetsContext: LimWidgetsContext | null = null;

export function setLimWidgetsContext(ctx: LimWidgetsContext | null): void {
  activeWidgetsContext = ctx;
}

export function getLimWidgetsContext(): LimWidgetsContext | null {
  return activeWidgetsContext;
}

export function useLimWidgetsContext(): LimWidgetsContext {
  if (activeWidgetsContext === null) {
    throw new Error(
      '[@lim/signals-widgets] LimWidgetsContext has not been initialized. Call setLimWidgetsContext() during app mount.',
    );
  }
  return activeWidgetsContext;
}

export function resolveWidgetPalette(
  ctx: LimWidgetsContext | null,
  scheme: LimColorScheme,
  highContrast: boolean,
): LimWidgetPalette {
  if (ctx?.resolvePalette) {
    return ctx.resolvePalette(scheme, highContrast);
  }
  return scheme === LimColorScheme.Light ? DEFAULT_LIGHT_PALETTE : DEFAULT_DARK_PALETTE;
}
