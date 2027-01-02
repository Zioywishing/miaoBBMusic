/**
 * Real liquid-glass returning search overlay (`SearchTransitionOverlay`) mounted at chrome level
 * above `NavigationBar` during the 280 ms `Search -> Primary` flight.
 *
 * Drives all geometry, tone, icon scale, and handoff slots from a shared clock via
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
 *   captured body sliding `+16dp` & fading via `searchBodyShift` + `searchBodyAlpha`.
 * - Results close: retains left-side `←` back button at `-6dp` offset scaling/fading via
 *   `searchChromeShift` + `searchChromeAlpha` (NEVER renders a right-side `×` button), real `16dp`
 *   query text, and captured results fading out cleanly.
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
import { bindSearchGlassFlight, type SearchGlassFlightSpec } from '../features/search/searchFlight';
import { bindMotionMapping } from '../native/motionMapping';
import { emitUiIntent } from '../native/uiIntents';
import {
  LeavingDiscoverySnapshotView,
  SEARCH_BAR_BACK_OFFSET_X,
  SEARCH_BAR_BACK_WIDTH,
  SEARCH_BAR_FONT_SIZE,
  SEARCH_BAR_IDLE_GAP,
  SEARCH_BAR_IDLE_HEIGHT,
  SEARCH_BAR_MAX_WIDTH,
  type ReturningSearchMode,
  type ReturningSearchProjection,
  SEARCH_PLACEHOLDER,
} from '../features/search/leavingSnapshot';
import type { ChromeStore } from '../stores/chrome';
import type { SearchStore } from '../stores/search';
import { HIT_TARGET_MIN, color4f, resolvePalette } from '../theme/tokens';

export interface SearchTransitionOverlayProps {
  readonly store: ChromeStore;
  readonly navSearchHideSlot: SlotHandle<'matrix'>;
  readonly interactions: InteractionRegistry;
  readonly searchStore: SearchStore;
}

export interface SearchTransitionOverlayHandle {
  readonly node: LimChild;
  readonly active: () => boolean;
  readonly flying: () => boolean;
  readonly slots: import('../features/search/searchFlight').SearchSlots;
  readonly searchHeaderHideSlot: SlotHandle<'matrix'>;
  readonly leavingSnapshotSlot: SlotHandle<'image'>;
}

export function SearchTransitionOverlay(
  scope: Scope,
  props: SearchTransitionOverlayProps,
): SearchTransitionOverlayHandle {
  const { store, navSearchHideSlot, interactions, searchStore } = props;
  const t = taffy();

  // Outer-scope Image slot exposed once at mount so Rust can write the real frozen leaving
  // Search frame directly; inner Show branches borrow this handle with zero SlotInUse on teardown.
  const searchHeaderHideSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  scope.onCleanup(searchStore.bindHeaderHideSlot(searchHeaderHideSlot.handle));
  const leavingSnapshotSlot = createSlot(scope, SlotKind.Image, null);
  const slots = searchStore.flight.mount(scope);
  // Remain valid across disposal of the leaving subtree. The same native
  // evaluation transfers the final pixel and the pointer target to the dock.
  const overlayHide = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  bindMotionMapping(scope, (m) => {
    const returning = m.read(slots.visual, 3);
    const hidden = -32768;
    m.write(overlayHide.handle, 1, 0, m.select(returning, 0, hidden), 0, 1, 0);
    m.write(
      navSearchHideSlot,
      1,
      0,
      store.route() === 'search' ? hidden : m.select(returning, hidden, 0),
      0,
      1,
      0,
    );
  });
  const isReturningActive = computed(() => searchStore.flight.leaving() !== null);

  const node = Show({
    when: isReturningActive,
    children: (overlayScope) => {
      // Cache last valid returning payload so disposal/teardown reads remain well-formed.
      const initial = untrack(searchStore.flight.leaving)!;
      const current = computed<ReturningSearchProjection>(
        (previous) => searchStore.flight.leaving() ?? previous ?? initial,
      );
      const palette = computed(() => resolvePalette(store.dark()));
      const returningMode = computed<ReturningSearchMode>(() => current().mode);
      const destRect = computed(() => current().rect);
      const leavingRect = computed(() => current().leavingRect ?? null);

      const initDest = untrack(destRect);
      const initLeaving = untrack(leavingRect);
      const initW = initLeaving !== null ? initLeaving[2] : initDest[2];
      const initH = initLeaving !== null ? initLeaving[3] : initDest[3];

      const searchShift = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const searchIconShift = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const searchBodyShift = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const searchBodyAlpha = createSlot(overlayScope, SlotKind.Scalar, 1);
      const searchBgAlpha = createSlot(overlayScope, SlotKind.Scalar, 1);
      const searchChromeAlpha = createSlot(overlayScope, SlotKind.Scalar, 1);
      const pillTranslation = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const pillShapeRect = createSlot(overlayScope, SlotKind.Vec4, [0, 0, initW, initH]);
      const iconScale = createSlot(overlayScope, SlotKind.Matrix, skia().Matrix.identity());
      const toneAlpha = createSlot(overlayScope, SlotKind.Scalar, 0);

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
        mode: returningMode(),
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

      bindSearchGlassFlight(
        overlayScope,
        searchStore.flight,
        {
          searchShift: searchShift.handle,
          searchIconShift: searchIconShift.handle,
          searchTextShift: slots.textShift,
          searchBodyShift: searchBodyShift.handle,
          searchBodyAlpha: searchBodyAlpha.handle,
          searchBgAlpha: searchBgAlpha.handle,
          searchChromeShift: slots.chromeShift,
          searchChromeAlpha: searchChromeAlpha.handle,
          pillTranslation: pillTranslation.handle,
          pillShapeRect: pillShapeRect.handle,
          iconScale: iconScale.handle,
          toneAlpha: toneAlpha.handle,
          overlayHide: overlayHide.handle,
          navSearchHide: navSearchHideSlot,
          glassSlots: untrack(pillGlassSlotsSig),
        },
        flightSpec,
        pillGlassSlotsSig,
      );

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
          style: () => ({
            ...destAnchorStyle(),
            display: t.Display.Flex,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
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

      // Keep the same editor content even if a late projection updates the store.
      const barDisplayText = computed(() => {
        const cur = current();
        if (cur.mode === 'results') {
          const q = (cur.query || cur.draft).trim();
          return q.length > 0 ? { text: q, isPlaceholder: false } : null;
        }
        const draft = cur.draft.trim() || cur.query.trim();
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
        return current().showSubmit;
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
                  padding: {
                    left: t.LengthPercentage.length(44),
                    right: t.LengthPercentage.length(4),
                  },
                  position: t.Position.Absolute,
                  inset: {
                    left: t.LengthPercentageAuto.length(d[0]),
                    top: t.LengthPercentageAuto.length(d[1]),
                  },
                  size: {
                    width: t.Dimension.length(baseW),
                    height: t.Dimension.length(d[3]),
                  },
                };
              }),
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                transform: slots.textShift,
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
                transform: slots.chromeShift,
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
                transform: slots.chromeShift,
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

      const snapshot = {
        source: leavingSnapshotSlot.handle,
        style: rootStyle,
        viewportWidth: store.width,
        viewportHeight: store.height,
      };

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
        children: (s) =>
          LeavingDiscoverySnapshotView(s, {
            ...snapshot,
            clipTop: idleClipTop,
            shift: searchBodyShift.handle,
            opacity: searchBodyAlpha.handle,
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
              children: (s) =>
                LeavingDiscoverySnapshotView(s, { ...snapshot, clipTop: resultsSplitY }),
            }),
          ),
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
    flying: () => untrack(searchStore.flight.active),
    slots,
    searchHeaderHideSlot: searchHeaderHideSlot.handle,
    leavingSnapshotSlot: leavingSnapshotSlot.handle,
  };
}
