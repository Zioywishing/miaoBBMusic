/**
 * Real liquid-glass returning search overlay (`SearchTransitionOverlay`) mounted at chrome level
 * above `NavigationBar` during the 280 ms `Search -> Primary` flight.
 *
 * Drives all geometry and handoff slots directly from Rust via `bindSearchGlassFlight`
 * (`role: 'returning'`) with zero per-frame JS re-entry:
 * - Outer hide wrapper (`overlayHide`) and `NavigationBar` search button (`navSearchHide`)
 *   flip atomically in the same frame on flight completion (zero double-button ghosting).
 * - Morphing pill `GlassSurface` continuously deforms real liquid glass (`DrawOp::Backdrop`)
 *   in `GlassSpace(dpr)` from the leaving search bar down to `dock.search` (`rect`).
 * - Magnifying glass `Icon('search')` translates cleanly via `searchIconShift` without stretching.
 * - Fading leaving query text (if non-empty) follows `searchTextShift` + `searchBodyAlpha`.
 * - Closing `GlassSurface` button (`Icon('close')`) scales and fades via `searchChromeShift` +
 *   `searchChromeAlpha` (with `opacitySlot` inside the `GlassSurface` SaveLayer so its backdrop
 *   samples the real background instead of an empty offscreen layer).
 */

import {
  HitMode,
  SlotKind,
  skia,
  taffy,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  Show,
  computed,
  createSlot,
  effect,
  fixed,
  signal,
  untrack,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { GlassSurface, type GlassSurfaceDynamicInfo } from '../components/GlassSurface';
import { Icon } from '../components/Icon';
import { Text } from '../components/Text';
import { clampGlassDpr, computeGlassSpaceMatrix, type GlassBackdropSlots } from '../native/glass';
import { bindSearchGlassFlight, type SearchGlassFlightSpec } from '../native/glassMotion';
import { emitUiIntent } from '../native/uiIntents';
import type { ChromeStore, ReturningSearchProjection } from '../stores/chrome';
import { color4f, resolvePalette } from '../theme/tokens';

export interface SearchTransitionOverlayProps {
  readonly store: ChromeStore;
  readonly navSearchHideSlot: SlotHandle<'matrix'>;
  readonly interactions: InteractionRegistry;
}

export interface SearchTransitionOverlayHandle {
  readonly node: LimChild;
  readonly active: () => boolean;
}

const DEFAULT_FALLBACK_RECT: readonly [number, number, number, number] = [0, 0, 60, 60];
const SEARCH_BAR_MAX_WIDTH = 672;
const SEARCH_BAR_IDLE_HEIGHT = 52;
const CLOSE_BUTTON_GAP_DP = 12;

function sanitizeRect(
  rect: readonly [number, number, number, number] | null | undefined,
): readonly [number, number, number, number] {
  if (!rect || rect.length !== 4) return DEFAULT_FALLBACK_RECT;
  const x = Number.isFinite(rect[0]) ? rect[0] : 0;
  const y = Number.isFinite(rect[1]) ? rect[1] : 0;
  const w = Number.isFinite(rect[2]) && rect[2] > 0 ? rect[2] : 1;
  const h = Number.isFinite(rect[3]) && rect[3] > 0 ? rect[3] : 1;
  return [x, y, w, h];
}

export function SearchTransitionOverlay(
  scope: Scope,
  props: SearchTransitionOverlayProps,
): SearchTransitionOverlayHandle {
  const { store, navSearchHideSlot, interactions } = props;
  const t = taffy();

  const isReturningActive = computed<boolean>(() => store.returningSearch()?.active === true);

  const node = Show({
    when: isReturningActive,
    children: (overlayScope) => {
      // Cache last valid returning payload so disposal/teardown reads remain well-formed.
      let lastValid: ReturningSearchProjection = untrack(store.returningSearch) ?? {
        active: true,
        rect: DEFAULT_FALLBACK_RECT,
        leavingRect: null,
        light: !untrack(store.dark),
        query: '',
      };

      const current = computed<ReturningSearchProjection>(() => {
        const next = store.returningSearch();
        if (next !== null && next.active) {
          lastValid = next;
        }
        return lastValid;
      });

      const destRect = computed<readonly [number, number, number, number]>(() =>
        sanitizeRect(current().rect),
      );
      const leavingRect = computed<readonly [number, number, number, number] | null>(() => {
        const raw = current().leavingRect;
        return raw != null ? sanitizeRect(raw) : null;
      });

      const initDest = untrack(destRect);
      const initLeaving = untrack(leavingRect);
      const initW = initLeaving !== null ? initLeaving[2] : initDest[2];
      const initH = initLeaving !== null ? initLeaving[3] : initDest[3];

      const searchShift = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const searchIconShift = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const searchTextShift = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const searchBodyShift = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const searchBodyAlpha = createSlot(overlayScope, SlotKind.Scalar, 1);
      const searchChromeShift = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const searchChromeAlpha = createSlot(overlayScope, SlotKind.Scalar, 1);
      const pillTranslation = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const pillShapeRect = createSlot(overlayScope, SlotKind.Vec4, [0, 0, initW, initH]);
      const overlayHide = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());

      const pillGlassSlotsSig = signal<GlassBackdropSlots | null>(null);
      const pillSpaceScaleSig = signal<number>(1);
      const pillEffectiveModeSig = signal<GlassSurfaceDynamicInfo['effectiveMode']>(
        untrack(store.glassMode),
      );

      const handlePillSlotsChange = (
        slots: GlassBackdropSlots | null,
        info: GlassSurfaceDynamicInfo,
      ): void => {
        if (overlayScope.disposed || overlayScope.closing) {
          flightHandle?.update(untrack(flightSpec), null);
          return;
        }
        pillGlassSlotsSig(slots);
        pillSpaceScaleSig(info.spaceScale);
        pillEffectiveModeSig(info.effectiveMode);
      };

      const envelopeWidth = computed<number>(() => {
        const d = destRect();
        const lr = leavingRect();
        return Math.max(d[2], lr !== null ? lr[2] : Math.min(store.width(), SEARCH_BAR_MAX_WIDTH));
      });
      const envelopeHeight = computed<number>(() => {
        const d = destRect();
        const lr = leavingRect();
        return Math.max(d[3], lr !== null ? lr[3] : SEARCH_BAR_IDLE_HEIGHT);
      });

      const flightSpec = computed<SearchGlassFlightSpec>(() => ({
        role: 'returning',
        destRect: destRect(),
        dpr: clampGlassDpr(store.dpr()),
        spaceScale: pillSpaceScaleSig(),
        light: current().light,
        performance:
          pillEffectiveModeSig() === 'performance' || store.glassMode() === 'performance',
      }));

      let flightHandle: ReturnType<typeof bindSearchGlassFlight> | null = null;
      flightHandle = bindSearchGlassFlight(
        overlayScope,
        {
          searchShift: searchShift.handle,
          searchIconShift: searchIconShift.handle,
          searchTextShift: searchTextShift.handle,
          searchBodyShift: searchBodyShift.handle,
          searchBodyAlpha: searchBodyAlpha.handle,
          searchChromeShift: searchChromeShift.handle,
          searchChromeAlpha: searchChromeAlpha.handle,
          pillTranslation: pillTranslation.handle,
          pillShapeRect: pillShapeRect.handle,
          overlayHide: overlayHide.handle,
          navSearchHide: navSearchHideSlot,
          glassSlots: untrack(pillGlassSlotsSig),
        },
        untrack(flightSpec),
      );

      effect(overlayScope, () => {
        const spec = flightSpec();
        const glassSlots = pillGlassSlotsSig();
        if (flightHandle !== null && flightHandle.id !== null) {
          flightHandle.update(spec, glassSlots);
        } else {
          // Pure-JS fallback when `__lim_glass_motion` is absent in unit tests.
          const s = spec.spaceScale;
          const [dx, dy, dw, dh] = spec.destRect;
          pillShapeRect.set([0, 0, dw * s, dh * s]);
          const mat = computeGlassSpaceMatrix(dx, dy, s);
          pillTranslation.set(mat ?? skia().Matrix.identity());
        }
      });

      const searchButtonInteractive = useInteractive(overlayScope, interactions, {
        onClick: () => {
          emitUiIntent({ kind: 'go', route: 'search' });
        },
        trackPress: false,
        trackHover: false,
        a11y: {
          role: A11yRole.Button,
          label: '搜索',
        },
      });

      const rootStyle = computed<TaffyStyle>(() => ({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
        size: {
          width: t.Dimension.length(store.width()),
          height: t.Dimension.length(store.height()),
        },
      }));

      const destAnchorStyle = computed<TaffyStyle>(() => {
        const [rx, ry, rw, rh] = destRect();
        return {
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(rx),
            top: t.LengthPercentageAuto.length(ry),
          },
          size: {
            width: t.Dimension.length(rw),
            height: t.Dimension.length(rh),
          },
        };
      });

      const pillGlass = GlassSurface(overlayScope, {
        mode: store.glassMode,
        width: () => destRect()[2],
        height: () => destRect()[3],
        radius: () => Math.min(destRect()[2], destRect()[3]) * 0.5,
        light: () => current().light,
        dpr: store.dpr,
        viewportOrigin: () => {
          const d = destRect();
          return [d[0], d[1]] as const;
        },
        dynamic: {
          translationSlot: pillTranslation.handle,
          shapeRectSlot: pillShapeRect.handle,
          envelopeWidth,
          envelopeHeight,
          onSlotsChange: handlePillSlotsChange,
        },
        style: destAnchorStyle,
      });

      const magnifierNode = LimNode(
        {
          style: computed<TaffyStyle>(() => {
            const [rx, ry, rw, rh] = destRect();
            return {
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(rx),
                top: t.LengthPercentageAuto.length(ry),
              },
              size: {
                width: t.Dimension.length(rw),
                height: t.Dimension.length(rh),
              },
            };
          }),
          visual: fixed<VisualSpec>({
            hit: HitMode.Auto,
            transform: searchIconShift.handle,
          }),
          attach: searchButtonInteractive.attach,
        },
        Icon(overlayScope, {
          name: fixed('search'),
          size: fixed(22),
          color: () => color4f(current().light ? '#17191f' : '#ffffff'),
        }),
      );

      const queryTextNode = Show({
        when: () => current().query.trim() || null,
        children: (textScope, queryText) =>
          LimNode(
            {
              style: computed<TaffyStyle>(() => {
                const lr = leavingRect();
                const d = destRect();
                const baseX = lr !== null ? lr[0] : d[0];
                const baseY = lr !== null ? lr[1] : d[1];
                const baseW = lr !== null ? lr[2] : Math.min(store.width(), SEARCH_BAR_MAX_WIDTH);
                const baseH = lr !== null ? lr[3] : Math.max(48, d[3]);
                return {
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  position: t.Position.Absolute,
                  inset: {
                    left: t.LengthPercentageAuto.length(baseX + 44),
                    top: t.LengthPercentageAuto.length(baseY),
                  },
                  size: {
                    width: t.Dimension.length(Math.max(1, baseW - 56)),
                    height: t.Dimension.length(baseH),
                  },
                };
              }),
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                transform: searchTextShift.handle,
                layer: { opacity: searchBodyAlpha.handle },
              }),
            },
            Text(textScope, {
              text: queryText,
              fontSize: fixed(15),
              color: () => color4f(resolvePalette(store.dark()).ink),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
          ),
      });

      const closingButtonNode = Show({
        when: leavingRect,
        children: (closeScope, lrAcc) => {
          const btnSize = computed<number>(() => Math.max(1, lrAcc()[3]));
          const btnX = computed<number>(() => lrAcc()[0] + lrAcc()[2] + CLOSE_BUTTON_GAP_DP);
          const btnY = computed<number>(() => lrAcc()[1]);

          const initSize = untrack(btnSize);
          const closeTranslation = createSlot(
            closeScope,
            SlotKind.Matrix,
            skia().Matrix.identity(),
          );
          const closeShapeRect = createSlot(closeScope, SlotKind.Vec4, [0, 0, initSize, initSize]);
          const closeSpaceScaleSig = signal<number>(1);

          effect(closeScope, () => {
            const s = closeSpaceScaleSig();
            const sz = btnSize();
            const bx = btnX();
            const by = btnY();
            closeShapeRect.set([0, 0, sz * s, sz * s]);
            const mat = computeGlassSpaceMatrix(bx, by, s);
            closeTranslation.set(mat ?? skia().Matrix.identity());
          });

          const closeGlass = GlassSurface(
            closeScope,
            {
              mode: store.glassMode,
              width: btnSize,
              height: btnSize,
              radius: () => btnSize() * 0.5,
              light: () => !store.dark(),
              dpr: store.dpr,
              viewportOrigin: () => [btnX(), btnY()] as const,
              dynamic: {
                translationSlot: closeTranslation.handle,
                shapeRectSlot: closeShapeRect.handle,
                opacitySlot: searchChromeAlpha.handle,
                envelopeWidth: btnSize,
                envelopeHeight: btnSize,
                onSlotsChange: (_slots, info) => {
                  if (!closeScope.disposed && !closeScope.closing) {
                    closeSpaceScaleSig(info.spaceScale);
                  }
                },
              },
              style: computed<TaffyStyle>(() => ({
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(btnX()),
                  top: t.LengthPercentageAuto.length(btnY()),
                },
              })),
            },
            LimNode(
              {
                style: computed<TaffyStyle>(() => ({
                  display: t.Display.Flex,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  size: {
                    width: t.Dimension.length(btnSize()),
                    height: t.Dimension.length(btnSize()),
                  },
                })),
                visual: fixed<VisualSpec>({
                  hit: HitMode.IgnoreSubtree,
                  layer: { opacity: searchChromeAlpha.handle },
                }),
              },
              Icon(closeScope, {
                name: fixed('close'),
                size: fixed(20),
                color: () => color4f(resolvePalette(store.dark()).ink),
              }),
            ),
          );

          // Full-viewport (0, 0) wrapper so `searchChromeShift` scales cleanly around
          // `(lr.right + 12 + lr.height * 0.5, lr.center_y)` in window coordinates.
          return LimNode(
            {
              style: rootStyle,
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                transform: searchChromeShift.handle,
              }),
            },
            closeGlass,
          );
        },
      });

      return LimNode(
        {
          style: rootStyle,
          visual: fixed<VisualSpec>({
            hit: HitMode.PassThroughSelf,
            transform: overlayHide.handle,
          }),
        },
        pillGlass,
        magnifierNode,
        queryTextNode,
        closingButtonNode,
      );
    },
  });

  return {
    node,
    active: () => untrack(isReturningActive),
  };
}
