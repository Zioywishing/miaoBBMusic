/**
 * Real liquid-glass returning search overlay (`SearchTransitionOverlay`) mounted at chrome level
 * above `NavigationBar` during the 280 ms `Search -> Primary` flight.
 *
 * Drives all geometry, tone, icon scale, and handoff slots directly from Rust via
 * `bindSearchGlassFlight` (`role: 'returning'`) with zero per-frame JS re-entry:
 * - Outer hide wrapper (`overlayHide`) and `NavigationBar` search button (`navSearchHide`)
 *   flip atomically in the same frame on flight completion (zero double-button ghosting).
 * - Morphing pill `GlassSurface` continuously deforms real liquid glass (`DrawOp::Backdrop`)
 *   + outer GPU `<ElevationShadow level="small">` in `GlassSpace(dpr)` from the leaving search bar
 *   down to `dock.search` (`rect`), smoothly blending glass tone via `toneAlpha` (`1 -> 0`).
 * - Unified `<SearchMagnifier>` translates cleanly via `searchIconShift`, scales `20dp -> 25dp`
 *   around center via `iconScale`, and crossfades color/shadow via `toneAlpha` (`1 -> 0`),
 *   matching `SearchBarSection` at `0%` and `NavigationBar` at `100%` with zero color/icon jump.
 * - Idle close: retains real `16dp` draft or placeholder text, right-side `×` glass circle button
 *   (with `<ElevationShadow>`, scaling/fading via `searchChromeShift` + `searchChromeAlpha`), and
 *   optional `leavingDiscovery` snapshot sliding `+16dp` & fading via `searchBodyShift` + `searchBodyAlpha`.
 * - Results close: retains left-side `←` back button at `-6dp` offset scaling/fading via
 *   `searchChromeShift` + `searchChromeAlpha` (NEVER renders a right-side `×` button), real `16dp`
 *   query text, and optional `leavingResultsSummary` strip fading out cleanly.
 */

import {
  ClipScope,
  HitMode,
  NodeShapeKind,
  SlotKind,
  skia,
  taffy,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  For,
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
import { Column, Row } from '../components/Flex';
import {
  GlassSurface,
  type GlassSurfaceDynamicInfo,
  type GlassSurfaceMode,
} from '../components/GlassSurface';
import { Icon } from '../components/Icon';
import {
  SEARCH_MAGNIFIER_DARK_INK,
  SEARCH_MAGNIFIER_LIGHT_INK,
  SEARCH_MAGNIFIER_NAV_SIZE,
  SearchMagnifier,
} from '../components/SearchMagnifier';
import { Text } from '../components/Text';
import { computeGlassAreaPx, resolveWindowGlassMode } from '../contracts/window';
import { clampGlassDpr, computeGlassSpaceMatrix, type GlassBackdropSlots } from '../native/glass';
import { bindSearchGlassFlight, type SearchGlassFlightSpec } from '../native/glassMotion';
import { emitUiIntent } from '../native/uiIntents';
import {
  LeavingDiscoverySnapshotView,
  SEARCH_BAR_BACK_OFFSET_X,
  SEARCH_BAR_BACK_WIDTH,
  SEARCH_BAR_FONT_SIZE,
  SEARCH_BAR_IDLE_GAP,
  SEARCH_BAR_IDLE_HEIGHT,
  SEARCH_BAR_MAX_WIDTH,
  SEARCH_BAR_RESULTS_HEIGHT,
  SEARCH_PLACEHOLDER,
} from '../features/search/leavingSnapshot';
import type { ChromeStore, ReturningSearchMode, ReturningSearchProjection } from '../stores/chrome';
import type { SearchStore } from '../stores/search';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  color4f,
  edgeMargin,
  resolvePalette,
} from '../theme/tokens';

export interface SearchTransitionOverlayProps {
  readonly store: ChromeStore;
  readonly navSearchHideSlot: SlotHandle<'matrix'>;
  readonly interactions: InteractionRegistry;
  readonly searchStore?: SearchStore | undefined;
}

export interface SearchTransitionOverlayHandle {
  readonly node: LimChild;
  readonly active: () => boolean;
  readonly leavingSnapshotSlot: SlotHandle<'image'>;
}

const DEFAULT_FALLBACK_RECT: readonly [number, number, number, number] = [0, 0, 60, 60];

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

export function resolveReturningSearchMode(proj: ReturningSearchProjection): ReturningSearchMode {
  if (proj.mode === 'idle' || proj.mode === 'results') {
    return proj.mode;
  }
  if (proj.leavingResultsSummary != null) {
    return 'results';
  }
  if (proj.leavingDiscovery != null) {
    return 'idle';
  }
  if (proj.query.trim().length > 0 && proj.leavingRect == null) {
    return 'results';
  }
  if (proj.leavingRect != null && proj.leavingRect[3] <= SEARCH_BAR_RESULTS_HEIGHT + 1) {
    return 'results';
  }
  return 'idle';
}

export function SearchTransitionOverlay(
  scope: Scope,
  props: SearchTransitionOverlayProps,
): SearchTransitionOverlayHandle {
  const { store, navSearchHideSlot, interactions, searchStore } = props;
  const t = taffy();

  // Outer-scope Image slot exposed once at mount so Rust can write the real frozen leaving
  // Search frame directly; inner Show branches borrow this handle with zero SlotInUse on teardown.
  const leavingSnapshotSlot = createSlot(scope, SlotKind.Image, null);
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

      const palette = computed(() => resolvePalette(store.dark()));
      const returningMode = computed<ReturningSearchMode>(() =>
        resolveReturningSearchMode(current()),
      );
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
      const searchBgAlpha = createSlot(overlayScope, SlotKind.Scalar, 1);
      const searchChromeShift = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const searchChromeAlpha = createSlot(overlayScope, SlotKind.Scalar, 1);
      const pillTranslation = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const pillShapeRect = createSlot(overlayScope, SlotKind.Vec4, [0, 0, initW, initH]);
      const iconScale = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const toneAlpha = createSlot(overlayScope, SlotKind.Scalar, 0);
      const overlayHide = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());

      const pillGlassSlotsSig = signal<GlassBackdropSlots | null>(null);
      const pillSpaceScaleSig = signal<number>(1);
      // Resolve dynamic pill mode from max(destAreaPx, leavingAreaPx) envelope so software
      // rendering at high DPR (e.g. DPR=3) stays aligned with SearchBarSection on frame 0.
      const pillRequestedMode = computed<GlassSurfaceMode>(() => {
        const d = destRect();
        const lr = leavingRect();
        const dpr = clampGlassDpr(store.dpr());
        const destAreaPx = computeGlassAreaPx(d[2], d[3], dpr);
        const leavingAreaPx = lr !== null ? computeGlassAreaPx(lr[2], lr[3], dpr) : destAreaPx;
        return resolveWindowGlassMode(store.chromeConfig(), Math.max(destAreaPx, leavingAreaPx));
      });
      const pillEffectiveModeSig = signal<GlassSurfaceDynamicInfo['effectiveMode']>(
        untrack(pillRequestedMode),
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

      const targetNavLight = computed<boolean>(() =>
        store.synced() ? store.navLight() : current().light,
      );

      const flightSpec = computed<SearchGlassFlightSpec>(() => ({
        role: 'returning',
        destRect: destRect(),
        dpr: clampGlassDpr(store.dpr()),
        spaceScale: pillSpaceScaleSig(),
        light: targetNavLight(),
        navLight: targetNavLight(),
        searchLight: !store.dark(),
        iconBaseSize: SEARCH_MAGNIFIER_NAV_SIZE,
        performance:
          pillEffectiveModeSig() === 'performance' || pillRequestedMode() === 'performance',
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
          searchBgAlpha: searchBgAlpha.handle,
          searchChromeShift: searchChromeShift.handle,
          searchChromeAlpha: searchChromeAlpha.handle,
          pillTranslation: pillTranslation.handle,
          pillShapeRect: pillShapeRect.handle,
          iconScale: iconScale.handle,
          toneAlpha: toneAlpha.handle,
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
        mode: pillRequestedMode,
        chrome: store.chromeConfig,
        width: () => destRect()[2],
        height: () => destRect()[3],
        radius: () => Math.min(destRect()[2], destRect()[3]) * 0.5,
        light: targetNavLight,
        dark: store.dark,
        shadow: fixed('small'),
        dpr: store.dpr,
        viewportOrigin: () => {
          const d = destRect();
          return [d[0], d[1]] as const;
        },
        dynamic: {
          translationSlot: pillTranslation.handle,
          shapeRectSlot: pillShapeRect.handle,
          toneAlphaSlot: toneAlpha.handle,
          fromLight: targetNavLight,
          toLight: () => !store.dark(),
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
        SearchMagnifier(overlayScope, {
          size: fixed(SEARCH_MAGNIFIER_NAV_SIZE),
          fromColor: () =>
            targetNavLight() ? SEARCH_MAGNIFIER_LIGHT_INK : SEARCH_MAGNIFIER_DARK_INK,
          toColor: () => color4f(palette().ink),
          fromShadow: () => !targetNavLight(),
          toShadow: fixed(false),
          toneAlphaSlot: toneAlpha.handle,
          scaleSlot: iconScale.handle,
        }),
      );

      // Search bar leaving text:
      // - Results mode: real query (or draft) at 16dp in primary ink (never renders right `×`).
      // - Idle mode: prefers non-empty `current().draft`, else live `searchStore.draft()` /
      //   `current().query` in primary ink, or placeholder in tertiary ink, matching SearchBarSection 1:1.
      const barDisplayText = computed<{
        readonly text: string;
        readonly isPlaceholder: boolean;
      } | null>(() => {
        const cur = current();
        const mode = returningMode();
        if (mode === 'results') {
          const q = (
            cur.query ||
            cur.draft ||
            (searchStore !== undefined ? searchStore.query() || searchStore.draft() : '')
          ).trim();
          return q.length > 0 ? { text: q, isPlaceholder: false } : null;
        }
        const projDraft = (cur.draft ?? '').trim();
        const draft =
          projDraft.length > 0
            ? projDraft
            : (searchStore !== undefined ? searchStore.draft().trim() : '') || cur.query.trim();
        if (draft.length > 0) {
          return { text: draft, isPlaceholder: false };
        }
        const ph = (cur.placeholder ?? SEARCH_PLACEHOLDER).trim();
        return ph.length > 0 ? { text: ph, isPlaceholder: true } : null;
      });

      const showInlineClear = computed<boolean>(() => {
        const display = barDisplayText();
        return returningMode() === 'idle' && display !== null && !display.isPlaceholder;
      });
      const showInlineSubmit = computed<boolean>(() => {
        const display = barDisplayText();
        if (returningMode() !== 'idle' || display === null || display.isPlaceholder) {
          return false;
        }
        return searchStore !== undefined ? searchStore.showSubmitButton() : false;
      });

      const queryTextNode = Show({
        when: () => (barDisplayText() !== null ? true : null),
        children: (textScope) =>
          LimNode(
            {
              style: computed<TaffyStyle>(() => {
                const lr = leavingRect();
                const d = destRect();
                const baseW = lr !== null ? lr[2] : Math.min(store.width(), SEARCH_BAR_MAX_WIDTH);
                return {
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  gap: { width: t.LengthPercentage.length(2) },
                  position: t.Position.Absolute,
                  inset: {
                    left: t.LengthPercentageAuto.length(d[0] + 44),
                    top: t.LengthPercentageAuto.length(d[1]),
                  },
                  size: {
                    width: t.Dimension.length(Math.max(1, baseW - 48)),
                    height: t.Dimension.length(d[3]),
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
              text: () => barDisplayText()?.text ?? '',
              fontSize: fixed(SEARCH_BAR_FONT_SIZE),
              color: () => {
                const p = palette();
                return color4f(barDisplayText()?.isPlaceholder ? p.tertiary : p.ink);
              },
              maxLines: fixed(1),
              ellipsis: fixed(true),
              style: fixed({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
              }),
            }),
            Show({
              when: showInlineClear,
              children: (clearScope) =>
                LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      display: t.Display.Flex,
                      alignItems: t.AlignItems.Center,
                      justifyContent: t.JustifyContent.Center,
                      flexShrink: 0,
                      size: {
                        width: t.Dimension.length(HIT_TARGET_MIN),
                        height: t.Dimension.length(HIT_TARGET_MIN),
                      },
                    }),
                    visual: fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree }),
                  },
                  Icon(clearScope, {
                    name: fixed('close'),
                    size: fixed(14),
                    color: () => color4f(palette().tertiary),
                  }),
                ),
            }),
            Show({
              when: showInlineSubmit,
              children: (submitScope) =>
                LimNode(
                  {
                    style: fixed<TaffyStyle>({
                      display: t.Display.Flex,
                      alignItems: t.AlignItems.Center,
                      justifyContent: t.JustifyContent.Center,
                      flexShrink: 0,
                      size: {
                        width: t.Dimension.length(HIT_TARGET_MIN),
                        height: t.Dimension.length(HIT_TARGET_MIN),
                      },
                    }),
                    visual: fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree }),
                  },
                  Icon(submitScope, {
                    name: fixed('arrow-right'),
                    size: fixed(20),
                    color: () => color4f(palette().ink),
                  }),
                ),
            }),
          ),
      });

      // Idle companion chrome: right-side `×` glass circle button (NEVER rendered in Results mode).
      const idleClosingButtonNode = Show({
        when: () => (returningMode() === 'idle' ? leavingRect() : null),
        children: (closeScope, lrAcc) => {
          const btnSize = computed<number>(() => Math.max(1, lrAcc()[3]));
          const btnX = computed<number>(() => lrAcc()[0] + lrAcc()[2] + SEARCH_BAR_IDLE_GAP);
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
              chrome: store.chromeConfig,
              width: btnSize,
              height: btnSize,
              radius: () => btnSize() * 0.5,
              light: () => !store.dark(),
              dark: store.dark,
              shadow: fixed('small'),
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
                color: () => color4f(palette().ink),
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

      // Results companion chrome: left-side `←` back button at `-6dp` offset (NEVER renders `×`).
      const resultsBackButtonNode = Show({
        when: () => (returningMode() === 'results' ? leavingRect() : null),
        children: (backScope, lrAcc) => {
          const backX = computed<number>(
            () => lrAcc()[0] - SEARCH_BAR_BACK_WIDTH + SEARCH_BAR_BACK_OFFSET_X,
          );
          const backY = computed<number>(() => lrAcc()[1]);
          const backH = computed<number>(() => Math.max(1, lrAcc()[3]));

          return LimNode(
            {
              style: rootStyle,
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                transform: searchChromeShift.handle,
              }),
            },
            LimNode(
              {
                style: computed<TaffyStyle>(() => ({
                  display: t.Display.Flex,
                  alignItems: t.AlignItems.Center,
                  justifyContent: t.JustifyContent.Center,
                  position: t.Position.Absolute,
                  inset: {
                    left: t.LengthPercentageAuto.length(backX()),
                    top: t.LengthPercentageAuto.length(backY()),
                  },
                  size: {
                    width: t.Dimension.length(SEARCH_BAR_BACK_WIDTH),
                    height: t.Dimension.length(backH()),
                  },
                })),
                visual: fixed<VisualSpec>({
                  hit: HitMode.IgnoreSubtree,
                  layer: { opacity: searchChromeAlpha.handle },
                }),
              },
              Icon(backScope, {
                name: fixed('back'),
                size: fixed(20),
                color: () => color4f(palette().ink),
              }),
            ),
          );
        },
      });

      const fallbackContentLeft = computed<number>(() => {
        const w = store.width();
        const m = edgeMargin(w);
        const rail = w > NARROW_BREAKPOINT ? 60 + m : 0;
        return m + rail + store.safeLeft();
      });

      const fallbackContentWidth = computed<number>(() => {
        const w = store.width();
        const m = edgeMargin(w);
        return Math.max(1, w - fallbackContentLeft() - (m + store.safeRight()));
      });

      // Pure-TS frozen Idle body snapshot clipped strictly below the leaving search bar
      // (`leavingRect[1] + leavingRect[3]`), gliding `+16dp` and fading via `searchBodyAlpha`.
      const idleClipTop = computed<number>(() => {
        const h = Math.max(0, store.height());
        const lr = leavingRect();
        if (lr === null) return 0;
        return Math.max(0, Math.min(h, lr[1] + lr[3]));
      });

      const idleFrozenBodyNode = Show({
        when: () => returningMode() === 'idle',
        children: () =>
          LimNode({
            style: rootStyle,
            visual: (): VisualSpec => {
              const w = Math.max(1, store.width());
              const h = Math.max(1, store.height());
              const clipTop = idleClipTop();
              return {
                hit: HitMode.IgnoreSubtree,
                transform: searchBodyShift.handle,
                layer: { opacity: searchBodyAlpha.handle },
                shape: {
                  kind: NodeShapeKind.Rect,
                  rect: { x: 0, y: clipTop, width: w, height: Math.max(0, h - clipTop) },
                },
                clip: ClipScope.Content,
                content: [
                  {
                    op: 'image',
                    source: leavingSnapshotSlot.handle,
                    dst: { x: 0, y: 0, width: w, height: h },
                    sampling: 'linear',
                    bounds: { kind: 'Envelope', rect: { x: 0, y: 0, width: w, height: h } },
                  },
                ],
              };
            },
          }),
      });

      // Pure-TS frozen Results backdrop: masks `0 .. splitY` in `palette().bg` and clips
      // `splitY .. h` of `leavingSnapshotSlot`, fading atomically under `searchBgAlpha`.
      const resultsSplitY = computed<number>(() => {
        const h = Math.max(0, store.height());
        const lr = leavingRect();
        if (lr === null) return 0;
        return Math.max(0, Math.min(h, lr[1] + lr[3] + 6));
      });

      const resultsFrozenBackdropNode = Show({
        when: () => returningMode() === 'results',
        children: () =>
          LimNode(
            {
              style: rootStyle,
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                layer: { opacity: searchBgAlpha.handle },
              }),
            },
            Show({
              when: () => resultsSplitY() > 0,
              children: () =>
                LimNode({
                  style: computed<TaffyStyle>(() => ({
                    position: t.Position.Absolute,
                    inset: {
                      left: t.LengthPercentageAuto.length(0),
                      top: t.LengthPercentageAuto.length(0),
                    },
                    size: {
                      width: t.Dimension.length(Math.max(1, store.width())),
                      height: t.Dimension.length(resultsSplitY()),
                    },
                  })),
                  visual: (): VisualSpec => ({
                    hit: HitMode.IgnoreSubtree,
                    content: [
                      {
                        op: 'shape',
                        paint: { color: color4f(palette().bg), antiAlias: false },
                        bounds: { kind: 'Auto' },
                      },
                    ],
                  }),
                }),
            }),
            Show({
              when: () => resultsSplitY() < store.height(),
              children: () =>
                LimNode({
                  style: rootStyle,
                  visual: (): VisualSpec => {
                    const w = Math.max(1, store.width());
                    const h = Math.max(1, store.height());
                    const splitY = resultsSplitY();
                    return {
                      hit: HitMode.IgnoreSubtree,
                      shape: {
                        kind: NodeShapeKind.Rect,
                        rect: { x: 0, y: splitY, width: w, height: Math.max(0, h - splitY) },
                      },
                      clip: ClipScope.Content,
                      content: [
                        {
                          op: 'image',
                          source: leavingSnapshotSlot.handle,
                          dst: { x: 0, y: 0, width: w, height: h },
                          sampling: 'linear',
                          bounds: { kind: 'Envelope', rect: { x: 0, y: 0, width: w, height: h } },
                        },
                      ],
                    };
                  },
                }),
            }),
          ),
      });

      // Legacy fallback only when no frozen snapshot image is populated (avoids double-drawing).
      const leavingDiscoveryNode = Show({
        when: () =>
          returningMode() === 'idle' && leavingSnapshotSlot.get() === null
            ? (current().leavingDiscovery ?? null)
            : null,
        children: (bodyScope, snapshotAcc) => {
          const bodyBarWidth = computed<number>(() => {
            const snap = snapshotAcc();
            if (
              snap.barWidth !== undefined &&
              Number.isFinite(snap.barWidth) &&
              snap.barWidth > 0
            ) {
              return Math.min(snap.barWidth, SEARCH_BAR_MAX_WIDTH);
            }
            const lr = leavingRect();
            if (lr !== null) {
              return Math.min(lr[2] + lr[3] + SEARCH_BAR_IDLE_GAP, SEARCH_BAR_MAX_WIDTH);
            }
            return Math.min(fallbackContentWidth(), SEARCH_BAR_MAX_WIDTH);
          });
          const bodyLeft = computed<number>(() => {
            const snap = snapshotAcc();
            if (snap.bodyLeft !== undefined && Number.isFinite(snap.bodyLeft)) {
              return snap.bodyLeft;
            }
            const lr = leavingRect();
            if (lr !== null) return lr[0];
            return fallbackContentLeft() + (fallbackContentWidth() - bodyBarWidth()) * 0.5;
          });
          const bodyTop = computed<number>(() => {
            const snap = snapshotAcc();
            if (snap.bodyTop !== undefined && Number.isFinite(snap.bodyTop)) {
              return snap.bodyTop;
            }
            const lr = leavingRect();
            return lr !== null ? lr[1] + lr[3] + 12 : store.safeTop() + 76;
          });

          return LimNode(
            {
              style: rootStyle,
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                transform: searchBodyShift.handle,
                layer: { opacity: searchBodyAlpha.handle },
              }),
            },
            LimNode(
              {
                style: computed<TaffyStyle>(() => ({
                  position: t.Position.Absolute,
                  inset: {
                    left: t.LengthPercentageAuto.length(bodyLeft()),
                    top: t.LengthPercentageAuto.length(bodyTop()),
                  },
                  size: {
                    width: t.Dimension.length(bodyBarWidth()),
                  },
                })),
                visual: fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree }),
              },
              LeavingDiscoverySnapshotView(bodyScope, {
                snapshot: snapshotAcc,
                viewportWidth: store.width,
                barWidth: bodyBarWidth,
                palette,
              }),
            ),
          );
        },
      });

      // Legacy results summary fallback only when no frozen snapshot image is populated.
      const leavingResultsSummaryNode = Show({
        when: () =>
          returningMode() === 'results' && leavingSnapshotSlot.get() === null
            ? (current().leavingResultsSummary ?? null)
            : null,
        children: (resScope, summaryAcc) => {
          const bodyLeft = computed<number>(() => {
            const sum = summaryAcc();
            if (sum.bodyLeft !== undefined && Number.isFinite(sum.bodyLeft)) return sum.bodyLeft;
            return fallbackContentLeft();
          });
          const bodyWidth = computed<number>(() => {
            const sum = summaryAcc();
            if (
              sum.bodyWidth !== undefined &&
              Number.isFinite(sum.bodyWidth) &&
              sum.bodyWidth > 0
            ) {
              return sum.bodyWidth;
            }
            return fallbackContentWidth();
          });
          const bodyTop = computed<number>(() => {
            const sum = summaryAcc();
            if (sum.bodyTop !== undefined && Number.isFinite(sum.bodyTop)) return sum.bodyTop;
            const lr = leavingRect();
            return lr !== null ? lr[1] + lr[3] + 12 : store.safeTop() + 72;
          });
          const tabs = computed(() => summaryAcc().tabs ?? []);
          const statusText = computed(() => (summaryAcc().statusText ?? '').trim());

          return LimNode(
            {
              style: rootStyle,
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                transform: searchBodyShift.handle,
                layer: { opacity: searchBodyAlpha.handle },
              }),
            },
            Column(
              resScope,
              {
                width: bodyWidth,
                gap: 8,
                style: computed<TaffyStyle>(() => ({
                  position: t.Position.Absolute,
                  inset: {
                    left: t.LengthPercentageAuto.length(bodyLeft()),
                    top: t.LengthPercentageAuto.length(bodyTop()),
                  },
                })),
                visual: fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree }),
              },
              Show({
                when: () => tabs().length > 0,
                children: (tabsScope) =>
                  Row(
                    tabsScope,
                    {
                      width: '100%',
                      height: 36,
                      align: 'center',
                      gap: 18,
                      visual: fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree }),
                    },
                    For({
                      each: tabs,
                      key: (tab) => `leaving-tab:${tab.id}`,
                      children: (tabScope, tabAcc) =>
                        Column(
                          tabScope,
                          {
                            align: 'center',
                            gap: 4,
                            shrink: 0,
                            visual: fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree }),
                          },
                          Text(tabScope, {
                            text: () => tabAcc().label,
                            fontSize: fixed(14),
                            fontWeight: () => (tabAcc().active ? 600 : 400),
                            color: () => color4f(tabAcc().active ? palette().ink : palette().muted),
                            maxLines: fixed(1),
                          }),
                          Show({
                            when: () => tabAcc().active,
                            children: () =>
                              LimNode({
                                style: fixed<TaffyStyle>({
                                  size: {
                                    width: t.Dimension.length(18),
                                    height: t.Dimension.length(2),
                                  },
                                }),
                                visual: (): VisualSpec => ({
                                  hit: HitMode.IgnoreSubtree,
                                  shape: { kind: NodeShapeKind.SelfRRect, radius: 1 },
                                  content: [
                                    {
                                      op: 'shape',
                                      paint: { color: color4f(palette().accent), antiAlias: true },
                                    },
                                  ],
                                }),
                              }),
                          }),
                        ),
                    }),
                  ),
              }),
              Show({
                when: () => statusText() || null,
                children: (stScope, textAcc) =>
                  Text(stScope, {
                    text: textAcc,
                    fontSize: fixed(12.5),
                    color: () => color4f(palette().muted),
                    maxLines: fixed(1),
                  }),
              }),
            ),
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
        resultsFrozenBackdropNode,
        idleFrozenBodyNode,
        leavingDiscoveryNode,
        leavingResultsSummaryNode,
        pillGlass,
        magnifierNode,
        queryTextNode,
        idleClosingButtonNode,
        resultsBackButtonNode,
      );
    },
  });

  return {
    node,
    active: () => untrack(isReturningActive),
    leavingSnapshotSlot: leavingSnapshotSlot.handle,
  };
}
