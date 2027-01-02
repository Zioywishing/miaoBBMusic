/**
 * Keep the returning pill in front of the page and behind the track, so the
 * track samples the same shadow as it does with the docked search button.
 * The host releases this subtree only after committing the last native sample.
 */

import {
  ClipScope,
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
import { searchPillMaterial } from '../features/search/SearchPill';
import { bindSearchGlassFlight, type SearchGlassFlightSpec } from '../domain/searchFlight';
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
  readonly slots: import('../domain/searchFlight').SearchSlots;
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
  // The hide slots outlive the leaving subtree, including the commit turn.
  const overlayHide = slots.overlayHide;
  bindMotionMapping(scope, (m) => {
    const returning = m.read(slots.visual, 3);
    const hidden = -32768;
    m.write(overlayHide, 1, 0, m.select(returning, 0, hidden), 0, 1, 0);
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
          searchBodyShift: slots.bodyShift,
          searchBodyAlpha: slots.bodyAlpha,
          searchBgAlpha: searchBgAlpha.handle,
          searchChromeShift: slots.chromeShift,
          searchChromeAlpha: searchChromeAlpha.handle,
          pillTranslation: pillTranslation.handle,
          pillShapeRect: pillShapeRect.handle,
          iconScale: iconScale.handle,
          toneAlpha: toneAlpha.handle,
          overlayHide: overlayHide,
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
          rimPlacement: 'inset',
          uniformOwner: 'external',
          groupOpacitySlot: null,
          blurToTint: searchPillMaterial(
            searchStore.flight,
            pillRequestedMode,
            store.chromeConfig,
            store.dpr,
          ),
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
        const draft = cur.editor?.text ?? (cur.draft || cur.query);
        if (draft.length > 0) {
          return { text: draft, isPlaceholder: false };
        }
        const ph = (cur.placeholder ?? SEARCH_PLACEHOLDER).trim();
        return ph.length > 0 ? { text: ph, isPlaceholder: true } : null;
      });

      const showInlineClear = computed<boolean>(() => {
        const display = barDisplayText();
        return display !== null && !display.isPlaceholder;
      });
      const showInlineSubmit = computed(() => showInlineClear() && current().showSubmit);

      const queryTextNode = Show({
        when: () => (barDisplayText() !== null ? true : null),
        children: () =>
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
                  // TextInput occupies the outer row with a 4dp inset on both sides.
                  gap: { width: t.LengthPercentage.length(6) },
                  padding: {
                    left: t.LengthPercentage.length(44),
                    right: t.LengthPercentage.length(showInlineSubmit() ? 4 : 8),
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
                layer: { opacity: slots.textAlpha },
              }),
            },
            // Match the original editor viewport. The dock may be taller than
            // the departing bar, so center this viewport before drawing the caret.
            LimNode(
              {
                style: (): TaffyStyle => ({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  flexGrow: 1,
                  flexShrink: 1,
                  margin: { right: t.LengthPercentageAuto.length(2) },
                  minSize: { width: t.Dimension.length(0) },
                  size: { height: t.Dimension.length(leavingRect()?.[3] ?? destRect()[3]) },
                  overflow: { x: t.Overflow.Hidden, y: t.Overflow.Hidden },
                }),
                // Match TextInput's child clip even at fractional flight offsets.
                // A node's own overlay extends beyond its content clip.
                visual: fixed<VisualSpec>({ clip: ClipScope.Children, hit: HitMode.IgnoreSubtree }),
              },
              LimNode(
                {
                  style: (): TaffyStyle => ({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Row,
                    alignItems: t.AlignItems.Center,
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                    size: { height: t.Dimension.length(leavingRect()?.[3] ?? destRect()[3]) },
                  }),
                  // The caret is already relative to this viewport, including
                  // horizontal scroll. Draw it after the text, with no second
                  // positioning box or opacity layer that could clip the stroke.
                  visual: (): VisualSpec => {
                    const editor = current().editor;
                    const viewport = { hit: HitMode.IgnoreSubtree } as const;
                    if (!editor || editor.caretOpacity <= 0 || editor.nativeOverlay)
                      return viewport;
                    const [x, y, width, height] = editor.caret;
                    return {
                      ...viewport,
                      overlay: [
                        {
                          op: 'shape',
                          geometry: { kind: 'Rect', rect: { x, y, width, height } },
                          paint: {
                            color: color4f(palette().accent, editor.caretOpacity),
                            antiAlias: true,
                          },
                        },
                      ],
                    };
                  },
                },
                Show({
                  when: () => !current().editor?.nativeOverlay,
                  children: (editorScope) =>
                    LimNode(
                      {
                        style: fixed<TaffyStyle>({ flexShrink: 0 }),
                        visual: (): VisualSpec => ({
                          hit: HitMode.IgnoreSubtree,
                          transform: skia().Matrix.translate(-(current().editor?.scrollX ?? 0), 0),
                        }),
                      },
                      Text(editorScope, {
                        text: () => barDisplayText()?.text ?? '',
                        fontSize: fixed(SEARCH_BAR_FONT_SIZE),
                        color: () => {
                          const p = palette();
                          return color4f(barDisplayText()?.isPlaceholder ? p.tertiary : p.ink);
                        },
                        maxLines: fixed(1),
                      }),
                    ),
                }),
              ),
            ),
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
                rimPlacement: 'inset',
                uniformOwner: 'self',
                groupOpacitySlot: searchChromeAlpha.handle,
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
                color: () => color4f(palette().secondary),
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
            shift: slots.bodyShift,
            opacity: slots.bodyAlpha,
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
            transform: overlayHide,
          }),
        },
        resultsFrozenBackdropNode,
        pillGlass,
        magnifierNode,
        queryTextNode,
        idleClosingButtonNode,
        resultsBackButtonNode,
        idleFrozenBodyNode,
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
