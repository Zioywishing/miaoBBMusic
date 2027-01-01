/**
 * Search bar, direct-jump preview card, and suggestion dropdown for the Search page.
 *
 * Uses Wave 3.1-A `<TextInput>` (`ActiveTextFieldBridge`) as the single editing authority
 * (read-only `syncQueryForSuggest` for host suggestion debounce) and reuses shared
 * `IconActionButton`, `PillButton`, `Spinner`, `GlassSurface`, and `Card` primitives.
 */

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
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  SlotKind,
  skia,
  taffy,
  type DrawOp,
  type NodeShape,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Card,
  Column,
  GlassSurface,
  Icon,
  IconActionButton,
  PillButton,
  Row,
  ScrollView,
  Spinner,
  Text,
  TextInput,
  type GlassSurfaceMode,
  type TextInputInstance,
} from '../../components';
import type { GlassSurfaceDynamicInfo } from '../../components/GlassSurface';
import {
  SEARCH_MAGNIFIER_BAR_SIZE,
  SEARCH_MAGNIFIER_DARK_INK,
  SEARCH_MAGNIFIER_LIGHT_INK,
  SearchMagnifier,
} from '../../components/SearchMagnifier';
import type { WindowChromeConfig } from '../../contracts/window';
import { computeGlassSpaceMatrix, type GlassBackdropSlots } from '../../native/glass';
import type { SearchDirectJumpView, SearchStore } from '../../stores/search';
import {
  SEARCH_BAR_BACK_OFFSET_X,
  SEARCH_BAR_BACK_WIDTH,
  SEARCH_BAR_FONT_SIZE,
  SEARCH_BAR_IDLE_GAP,
  SEARCH_BAR_IDLE_HEIGHT,
  SEARCH_BAR_MAX_WIDTH,
  SEARCH_BAR_RESULTS_HEIGHT,
  SEARCH_PLACEHOLDER,
} from '../../features/search/leavingSnapshot';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../../theme/tokens';

export {
  SEARCH_BAR_BACK_OFFSET_X,
  SEARCH_BAR_BACK_WIDTH,
  SEARCH_BAR_FONT_SIZE,
  SEARCH_BAR_IDLE_GAP,
  SEARCH_BAR_IDLE_HEIGHT,
  SEARCH_BAR_MAX_WIDTH,
  SEARCH_BAR_RESULTS_HEIGHT,
  SEARCH_PLACEHOLDER,
};
export const SEARCH_SUGGESTIONS_MAX_HEIGHT = 234;
export const SEARCH_SUGGESTIONS_MIN_HEIGHT = 58;

/**
 * Computes the resting glass pill input width aligned 1:1 with `src/projections/search.rs::search_bar_rect`
 * across desktop, mobile, and ultra-narrow split-screen viewports.
 */
export function computeSearchBarPillWidth(barWidth: number, idle: boolean): number {
  const bw = Number.isFinite(barWidth) && barWidth > 0 ? barWidth : 0;
  const reserved = idle ? SEARCH_BAR_IDLE_HEIGHT + SEARCH_BAR_IDLE_GAP : SEARCH_BAR_BACK_WIDTH;
  return Math.max(1, bw - reserved);
}

export interface SearchBarFlightSlots {
  readonly searchShift: SlotHandle<'matrix'>;
  readonly searchIconShift: SlotHandle<'matrix'>;
  readonly searchTextShift: SlotHandle<'matrix'>;
  readonly searchChromeShift: SlotHandle<'matrix'>;
  readonly searchChromeAlpha: SlotHandle<'scalar'>;
  readonly pillTranslation: SlotHandle<'matrix'>;
  readonly pillShapeRect: SlotHandle<'vec4'>;
  readonly iconScale?: SlotHandle<'matrix'> | undefined;
  readonly toneAlpha?: SlotHandle<'scalar'> | undefined;
}

export interface SearchBarSectionProps {
  readonly store: SearchStore;
  readonly barWidth: Accessor<number>;
  readonly dark: Accessor<boolean>;
  readonly dpr: Accessor<number>;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly chrome?: Accessor<WindowChromeConfig | null | undefined> | undefined;
  readonly navLight?: Accessor<boolean> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly flightSlots?: SearchBarFlightSlots | undefined;
  readonly pillOrigin?: Accessor<readonly [number, number]> | undefined;
  readonly onPillSlotsChange?:
    | ((slots: GlassBackdropSlots | null, info: GlassSurfaceDynamicInfo) => void)
    | undefined;
  readonly renderChromeExternally?: boolean | undefined;
  readonly onTextInputController?: ((handle: TextInputInstance) => void) | undefined;
}

export interface SearchBarChromeLayerProps {
  readonly store: SearchStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly fieldX: Accessor<number>;
  readonly barY: Accessor<number>;
  readonly pillWidth: Accessor<number>;
  readonly dark: Accessor<boolean>;
  readonly dpr: Accessor<number>;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly chrome?: Accessor<WindowChromeConfig | null | undefined> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly searchChromeShift: SlotHandle<'matrix'>;
  readonly searchChromeAlpha: SlotHandle<'scalar'>;
}

export interface DirectJumpCardProps {
  readonly jump: Accessor<SearchDirectJumpView>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onOpen: () => void;
  readonly onRetry?: (() => void) | undefined;
}

export interface SuggestionsCardProps {
  readonly store: SearchStore;
  readonly maxHeight: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

function buildPanelVisual(opts: {
  readonly radius: number;
  readonly fillHex: string;
  readonly fillAlpha?: number | undefined;
  readonly borderHex?: string | undefined;
  readonly borderAlpha?: number | undefined;
  readonly hit: NonNullable<VisualSpec['hit']>;
  readonly pressed?: boolean | undefined;
}): VisualSpec {
  const shape: NodeShape =
    opts.radius > 0 ? { kind: 'SelfRRect', radius: opts.radius } : { kind: 'SelfBox' };
  const underlay: DrawOp[] = [
    {
      op: 'shape',
      paint: { color: color4f(opts.fillHex, opts.fillAlpha), antiAlias: true },
    },
  ];
  if (opts.borderHex !== undefined) {
    underlay.push({
      op: 'shape',
      geometry: { kind: 'SelfRRect', radius: Math.max(0, opts.radius), inset: 0.5 },
      paint: {
        style: 'Stroke',
        strokeWidth: 1,
        color: color4f(opts.borderHex, opts.borderAlpha),
        antiAlias: true,
      },
    });
  }
  return {
    shape,
    hit: opts.hit,
    underlay,
    ...(opts.pressed ? { layer: { opacity: 0.88 } } : {}),
  };
}

export function SearchBarSection(scope: Scope, props: SearchBarSectionProps): LimChild {
  const t = taffy();
  const flightSlots = props.flightSlots;
  const externalChrome = props.renderChromeExternally === true;
  const navLight: Accessor<boolean> = props.navLight ?? (() => !props.dark());

  const barHeight = computed(() =>
    props.store.idle() ? SEARCH_BAR_IDLE_HEIGHT : SEARCH_BAR_RESULTS_HEIGHT,
  );
  const pillWidth = computed(() => computeSearchBarPillWidth(props.barWidth(), props.store.idle()));
  const pillRadius = computed(() => barHeight() * 0.5);
  const pillEnvelopeWidth = computed(() =>
    Math.max(pillWidth(), computeSearchBarPillWidth(props.barWidth(), false)),
  );
  const pillEnvelopeHeight = computed(() => Math.max(barHeight(), 60));

  const backSlotNode = Show({
    when: () => !props.store.idle(),
    children: (backScope) => {
      if (externalChrome) {
        return LimNode({
          style: fixed<TaffyStyle>({
            flexShrink: 0,
            size: {
              width: t.Dimension.length(SEARCH_BAR_BACK_WIDTH),
              height: t.Dimension.length(SEARCH_BAR_RESULTS_HEIGHT),
            },
          }),
          visual: fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree }),
        });
      }
      return IconActionButton(backScope, {
        icon: fixed('back'),
        size: fixed(SEARCH_BAR_BACK_WIDTH),
        visualSize: fixed(HIT_TARGET_MIN),
        iconSize: fixed(20),
        tone: fixed('ghost'),
        label: fixed('返回'),
        palette: props.palette,
        reduced: props.reduced,
        interactions: props.interactions,
        pressInScroll: false,
        style: fixed({
          position: t.Position.Relative,
          inset: {
            left: t.LengthPercentageAuto.length(SEARCH_BAR_BACK_OFFSET_X),
          },
          size: {
            width: t.Dimension.length(SEARCH_BAR_BACK_WIDTH),
            height: t.Dimension.length(SEARCH_BAR_RESULTS_HEIGHT),
          },
        }),
        onClick: () => props.store.cancel(),
      });
    },
  });

  const submitButton = Show({
    when: props.store.showSubmitButton,
    children: (submitScope) =>
      IconActionButton(submitScope, {
        icon: fixed('arrow-right'),
        size: fixed(HIT_TARGET_MIN),
        visualSize: fixed(HIT_TARGET_MIN),
        iconSize: fixed(20),
        tone: fixed('ghost'),
        label: fixed('搜索'),
        palette: props.palette,
        reduced: props.reduced,
        interactions: props.interactions,
        pressInScroll: false,
        onClick: () => props.store.submit(),
      }),
  });

  const pillFocusInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.store.focus(),
    trackPress: false,
    trackHover: false,
  });

  const pillHitBackdrop = LimNode({
    style: fixed<TaffyStyle>({
      position: t.Position.Absolute,
      inset: {
        left: t.LengthPercentageAuto.length(0),
        top: t.LengthPercentageAuto.length(0),
      },
      size: {
        width: t.Dimension.percent(1),
        height: t.Dimension.percent(1),
      },
    }),
    visual: fixed<VisualSpec>({
      hit: HitMode.Auto,
      ...(flightSlots !== undefined ? { transform: flightSlots.searchShift } : {}),
    }),
    attach: pillFocusInteractive.attach,
  });

  // Unified vector `<SearchMagnifier>` centered at `x + 26` (`16 + 20/2`), driven by
  // `searchIconShift`, `iconScale` (`25dp -> 20dp`), and `toneAlpha` (`0 -> 1`) so opening from
  // NavigationBar has zero color jump and zero icon swap.
  const searchIconNode = LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        size: {
          width: t.Dimension.length(SEARCH_MAGNIFIER_BAR_SIZE),
          height: t.Dimension.length(SEARCH_MAGNIFIER_BAR_SIZE),
        },
      }),
      visual: fixed<VisualSpec>({
        hit: HitMode.IgnoreSubtree,
        ...(flightSlots !== undefined ? { transform: flightSlots.searchIconShift } : {}),
      }),
    },
    flightSlots?.toneAlpha !== undefined
      ? SearchMagnifier(scope, {
          size: fixed(SEARCH_MAGNIFIER_BAR_SIZE),
          fromColor: () => (navLight() ? SEARCH_MAGNIFIER_LIGHT_INK : SEARCH_MAGNIFIER_DARK_INK),
          toColor: () => color4f(props.palette().ink),
          fromShadow: () => !navLight(),
          toShadow: fixed(false),
          toneAlphaSlot: flightSlots.toneAlpha,
          ...(flightSlots.iconScale !== undefined ? { scaleSlot: flightSlots.iconScale } : {}),
        })
      : SearchMagnifier(scope, {
          size: fixed(SEARCH_MAGNIFIER_BAR_SIZE),
          color: () => color4f(props.palette().ink),
          ...(flightSlots?.iconScale !== undefined ? { scaleSlot: flightSlots.iconScale } : {}),
        }),
  );

  // Input + clear + submit group driven by `searchTextShift` + `searchChromeAlpha`
  // (`6d8dfca:src/ui.rs:1118-1147`), keeping text unstretched during pill expansion.
  const textAndSubmitGroup = Row(
    scope,
    {
      grow: 1,
      shrink: 1,
      minWidth: 0,
      height: '100%',
      align: 'center',
      gap: 2,
      visual: fixed<VisualSpec>({
        hit: HitMode.PassThroughSelf,
        ...(flightSlots !== undefined
          ? {
              transform: flightSlots.searchTextShift,
              layer: { opacity: flightSlots.searchChromeAlpha },
            }
          : {}),
      }),
    },
    TextInput(scope, {
      value: props.store.draft,
      focused: props.store.editing,
      imeAction: 'search',
      onChange: (text, source) =>
        source === 'host' ? props.store.syncDraftFromHost(text) : props.store.setDraft(text),
      onSubmit: (text) => props.store.submit(text, true),
      onFocus: () => props.store.focus(),
      onBlur: () => props.store.blur(),
      onClear: () => props.store.clearInput(),
      clearable: fixed(true),
      placeholder: fixed(SEARCH_PLACEHOLDER),
      variant: 'ghost',
      height: barHeight,
      fontSize: fixed(SEARCH_BAR_FONT_SIZE),
      palette: props.palette,
      interactions: props.interactions,
      reduced: props.reduced,
      a11yLabel: fixed(SEARCH_PLACEHOLDER),
      style: fixed({
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
      }),
      onController: props.onTextInputController,
    }),
    submitButton,
  );

  const inputGlassPill = GlassSurface(
    scope,
    {
      ...(props.glassMode !== undefined ? { mode: props.glassMode } : {}),
      ...(props.chrome !== undefined ? { chrome: props.chrome } : {}),
      width: pillWidth,
      height: barHeight,
      radius: pillRadius,
      light: () => !props.dark(),
      dark: props.dark,
      shadow: fixed('small'),
      dpr: props.dpr,
      ...(props.pillOrigin !== undefined ? { viewportOrigin: props.pillOrigin } : {}),
      ...(flightSlots !== undefined
        ? {
            dynamic: {
              translationSlot: flightSlots.pillTranslation,
              shapeRectSlot: flightSlots.pillShapeRect,
              ...(flightSlots.toneAlpha !== undefined
                ? {
                    toneAlphaSlot: flightSlots.toneAlpha,
                    fromLight: navLight,
                    toLight: () => !props.dark(),
                  }
                : {}),
              envelopeWidth: pillEnvelopeWidth,
              envelopeHeight: pillEnvelopeHeight,
              onSlotsChange: props.onPillSlotsChange,
            },
          }
        : {}),
      style: fixed({
        flexShrink: 0,
        alignItems: t.AlignItems.Center,
      }),
    },
    pillHitBackdrop,
    Row(
      scope,
      {
        width: '100%',
        height: '100%',
        align: 'center',
        padding: { left: 16, right: 4 },
        gap: 4,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      searchIconNode,
      textAndSubmitGroup,
    ),
  );

  const idleCloseSlotNode = Show({
    when: props.store.idle,
    children: (closeScope) => {
      if (externalChrome) {
        return LimNode({
          style: fixed<TaffyStyle>({
            flexShrink: 0,
            size: {
              width: t.Dimension.length(SEARCH_BAR_IDLE_HEIGHT),
              height: t.Dimension.length(SEARCH_BAR_IDLE_HEIGHT),
            },
          }),
          visual: fixed<VisualSpec>({ hit: HitMode.IgnoreSubtree }),
        });
      }
      const interactive = useInteractive(closeScope, props.interactions, {
        onClick: () => props.store.cancel(),
        trackPress: true,
        trackHover: true,
        a11y: { role: A11yRole.Button, label: '取消搜索' },
      });
      return GlassSurface(
        closeScope,
        {
          ...(props.glassMode !== undefined ? { mode: props.glassMode } : {}),
          ...(props.chrome !== undefined ? { chrome: props.chrome } : {}),
          width: fixed(SEARCH_BAR_IDLE_HEIGHT),
          height: fixed(SEARCH_BAR_IDLE_HEIGHT),
          radius: fixed(SEARCH_BAR_IDLE_HEIGHT * 0.5),
          light: () => !props.dark(),
          dark: props.dark,
          shadow: fixed('small'),
          dpr: props.dpr,
          style: fixed({ flexShrink: 0 }),
        },
        LimNode(
          {
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              size: {
                width: t.Dimension.length(SEARCH_BAR_IDLE_HEIGHT),
                height: t.Dimension.length(SEARCH_BAR_IDLE_HEIGHT),
              },
            }),
            visual: (): VisualSpec => ({
              shape: { kind: 'SelfRRect', radius: SEARCH_BAR_IDLE_HEIGHT * 0.5 },
              hit: HitMode.Auto,
              ...(interactive.pressed() ? { layer: { opacity: 0.72 } } : {}),
            }),
            attach: interactive.attach,
          },
          Icon(closeScope, {
            name: fixed('close'),
            size: fixed(20),
            color: () => color4f(props.palette().ink),
          }),
        ),
      );
    },
  });

  return Row(
    scope,
    {
      width: props.barWidth,
      height: barHeight,
      align: 'center',
      gap: () => (props.store.idle() ? SEARCH_BAR_IDLE_GAP : 0),
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    backSlotNode,
    inputGlassPill,
    idleCloseSlotNode,
  );
}

/**
 * Full-page `(0, 0)` companion chrome overlay for `idleCloseButton` and `backButton`.
 *
 * Keeps `searchChromeShift` in page-origin coordinates so its pivot scales around each button's
 * exact center (`6d8dfca:src/search_ui.rs:682`), and passes `searchChromeAlpha` into
 * `GlassSurface.dynamic.opacitySlot` so the idle close glass backdrop samples the real blurred
 * background rather than an empty enclosing SaveLayer.
 */
export function SearchBarChromeLayer(scope: Scope, props: SearchBarChromeLayerProps): LimChild {
  const t = taffy();

  const backButton = Show({
    when: () => !props.store.idle(),
    children: (backScope) =>
      LimNode(
        {
          style: computed<TaffyStyle>(() => ({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(props.fieldX() + SEARCH_BAR_BACK_OFFSET_X),
              top: t.LengthPercentageAuto.length(props.barY()),
            },
            size: {
              width: t.Dimension.length(SEARCH_BAR_BACK_WIDTH),
              height: t.Dimension.length(SEARCH_BAR_RESULTS_HEIGHT),
            },
          })),
          visual: fixed<VisualSpec>({
            hit: HitMode.PassThroughSelf,
            layer: { opacity: props.searchChromeAlpha },
          }),
        },
        IconActionButton(backScope, {
          icon: fixed('back'),
          size: fixed(SEARCH_BAR_BACK_WIDTH),
          visualSize: fixed(HIT_TARGET_MIN),
          iconSize: fixed(20),
          tone: fixed('ghost'),
          label: fixed('返回'),
          palette: props.palette,
          reduced: props.reduced,
          interactions: props.interactions,
          pressInScroll: false,
          style: fixed({
            size: {
              width: t.Dimension.length(SEARCH_BAR_BACK_WIDTH),
              height: t.Dimension.length(SEARCH_BAR_RESULTS_HEIGHT),
            },
          }),
          onClick: () => props.store.cancel(),
        }),
      ),
  });

  const idleCloseButton = Show({
    when: props.store.idle,
    children: (closeScope) => {
      const btnX = computed<number>(() => props.fieldX() + props.pillWidth() + SEARCH_BAR_IDLE_GAP);
      const btnY = computed<number>(() => props.barY());
      const closeTranslation = createSlot(closeScope, SlotKind.Matrix, skia().Matrix.identity());
      const closeShapeRect = createSlot(closeScope, SlotKind.Vec4, [
        0,
        0,
        SEARCH_BAR_IDLE_HEIGHT,
        SEARCH_BAR_IDLE_HEIGHT,
      ]);
      const closeSpaceScale = signal<number>(1);

      effect(closeScope, () => {
        const s = closeSpaceScale();
        const bx = btnX();
        const by = btnY();
        closeShapeRect.set([0, 0, SEARCH_BAR_IDLE_HEIGHT * s, SEARCH_BAR_IDLE_HEIGHT * s]);
        const mat = computeGlassSpaceMatrix(bx, by, s);
        closeTranslation.set(mat ?? skia().Matrix.identity());
      });

      const interactive = useInteractive(closeScope, props.interactions, {
        onClick: () => props.store.cancel(),
        trackPress: true,
        trackHover: true,
        a11y: { role: A11yRole.Button, label: '取消搜索' },
      });

      return GlassSurface(
        closeScope,
        {
          ...(props.glassMode !== undefined ? { mode: props.glassMode } : {}),
          ...(props.chrome !== undefined ? { chrome: props.chrome } : {}),
          width: fixed(SEARCH_BAR_IDLE_HEIGHT),
          height: fixed(SEARCH_BAR_IDLE_HEIGHT),
          radius: fixed(SEARCH_BAR_IDLE_HEIGHT * 0.5),
          light: () => !props.dark(),
          dark: props.dark,
          shadow: fixed('small'),
          dpr: props.dpr,
          viewportOrigin: () => [btnX(), btnY()] as const,
          dynamic: {
            translationSlot: closeTranslation.handle,
            shapeRectSlot: closeShapeRect.handle,
            opacitySlot: props.searchChromeAlpha,
            envelopeWidth: fixed(SEARCH_BAR_IDLE_HEIGHT),
            envelopeHeight: fixed(SEARCH_BAR_IDLE_HEIGHT),
            onSlotsChange: (_slots, info) => {
              if (!closeScope.disposed && !closeScope.closing) {
                closeSpaceScale(info.spaceScale);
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
            style: fixed<TaffyStyle>({
              display: t.Display.Flex,
              alignItems: t.AlignItems.Center,
              justifyContent: t.JustifyContent.Center,
              size: {
                width: t.Dimension.length(SEARCH_BAR_IDLE_HEIGHT),
                height: t.Dimension.length(SEARCH_BAR_IDLE_HEIGHT),
              },
            }),
            visual: (): VisualSpec => ({
              shape: { kind: 'SelfRRect', radius: SEARCH_BAR_IDLE_HEIGHT * 0.5 },
              hit: HitMode.Auto,
              layer: { opacity: interactive.pressed() ? 0.72 : props.searchChromeAlpha },
            }),
            attach: interactive.attach,
          },
          Icon(closeScope, {
            name: fixed('close'),
            size: fixed(20),
            color: () => color4f(props.palette().ink),
          }),
        ),
      );
    },
  });

  return LimNode(
    {
      style: computed<TaffyStyle>(() => ({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
        size: {
          width: t.Dimension.length(props.width()),
          height: t.Dimension.length(props.height()),
        },
      })),
      visual: fixed<VisualSpec>({
        hit: HitMode.PassThroughSelf,
        transform: props.searchChromeShift,
      }),
    },
    backButton,
    idleCloseButton,
  );
}

export function DirectJumpCard(scope: Scope, props: DirectJumpCardProps): LimChild {
  const t = taffy();

  const barInteractive = useInteractive(scope, props.interactions, {
    onClick: () => {
      if (!props.jump().busy) {
        props.onOpen();
      }
    },
    trackPress: true,
    trackHover: true,
    a11y: () => {
      const cur = props.jump();
      return {
        role: A11yRole.Button,
        label: cur.title,
        description: cur.badge,
        disabled: cur.busy,
      };
    },
  });

  const leadingKind = computed<'video' | 'pgc' | 'live' | 'short-busy' | 'short-ready'>(() => {
    const cur = props.jump();
    if (cur.kind === 'video') return 'video';
    if (cur.kind === 'pgc') return 'pgc';
    if (cur.kind === 'live') return 'live';
    return cur.busy ? 'short-busy' : 'short-ready';
  });

  const errorText = computed<string | null>(() => {
    const raw = props.jump().error;
    if (raw === null || raw.trim().length === 0) return null;
    return raw.trim();
  });

  const barNode = LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        flexShrink: 0,
        gap: { width: t.LengthPercentage.length(10) },
        size: { width: t.Dimension.percent(1) },
        minSize: { height: t.Dimension.length(HIT_TARGET_MIN) },
        padding: {
          left: t.LengthPercentage.length(15),
          right: t.LengthPercentage.length(15),
          top: t.LengthPercentage.length(6),
          bottom: t.LengthPercentage.length(6),
        },
      }),
      visual: (): VisualSpec => {
        const p = props.palette();
        const busy = props.jump().busy;
        const hovered = !busy && !props.reduced() && barInteractive.hovered();
        const pressed = !busy && barInteractive.pressed();
        return buildPanelVisual({
          radius: 12,
          fillHex: hovered ? p.hover : p.surface,
          borderHex: hovered ? p.strong : p.line,
          hit: HitMode.Auto,
          pressed,
        });
      },
      attach: barInteractive.attach,
    },
    Show({
      when: leadingKind,
      keyed: true,
      children: (glyphScope, kind) => {
        const current = untrack(kind);
        if (current === 'short-busy') {
          return Spinner(glyphScope, {
            size: fixed(14),
            strokeWidth: fixed(2),
            color: () => color4f(props.palette().muted),
            palette: props.palette,
            reduced: props.reduced,
          });
        }
        if (current === 'video') {
          return Icon(glyphScope, {
            name: fixed('arrow-up-right'),
            size: fixed(15.2),
            color: () => color4f(props.palette().accent),
          });
        }
        if (current === 'pgc') {
          return Icon(glyphScope, {
            name: fixed('film'),
            size: fixed(15.2),
            color: () => color4f(props.palette().accent),
          });
        }
        if (current === 'live') {
          return Icon(glyphScope, {
            name: fixed('live'),
            size: fixed(15.2),
            color: () => color4f(props.palette().secondary),
          });
        }
        return Icon(glyphScope, {
          name: fixed('link'),
          size: fixed(15.2),
          color: () => color4f(props.palette().secondary),
        });
      },
    }),
    Text(scope, {
      text: () => props.jump().title,
      fontSize: fixed(13.5),
      fontWeight: fixed(550),
      color: () => color4f(props.palette().ink),
      maxLines: fixed(1),
      ellipsis: fixed(true),
      style: fixed({
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
      }),
    }),
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
          flexShrink: 0,
          minSize: { height: t.Dimension.length(22) },
          padding: {
            left: t.LengthPercentage.length(9),
            right: t.LengthPercentage.length(9),
            top: t.LengthPercentage.length(2),
            bottom: t.LengthPercentage.length(2),
          },
        }),
        visual: (): VisualSpec =>
          buildPanelVisual({
            radius: 9999,
            fillHex: props.palette().soft,
            hit: HitMode.IgnoreSubtree,
          }),
      },
      Text(scope, {
        text: () => props.jump().badge,
        fontSize: fixed(11.5),
        fontWeight: fixed(500),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
      }),
    ),
  );

  const errorBanner = Show({
    when: errorText,
    children: (errScope, message) =>
      LimNode(
        {
          style: fixed<TaffyStyle>({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Row,
            alignItems: t.AlignItems.Center,
            flexShrink: 0,
            gap: { width: t.LengthPercentage.length(10) },
            size: { width: t.Dimension.percent(1) },
            padding: {
              left: t.LengthPercentage.length(14),
              right: t.LengthPercentage.length(14),
              top: t.LengthPercentage.length(10),
              bottom: t.LengthPercentage.length(10),
            },
          }),
          visual: (): VisualSpec => {
            const p = props.palette();
            return buildPanelVisual({
              radius: 10,
              fillHex: p.danger,
              fillAlpha: p.dark ? 33 / 255 : 23 / 255,
              borderHex: p.danger,
              borderAlpha: 61 / 255,
              hit: HitMode.PassThroughSelf,
            });
          },
        },
        Text(errScope, {
          text: message,
          fontSize: fixed(13),
          color: () => color4f(props.palette().danger),
          maxLines: fixed(4),
          style: fixed({
            flexGrow: 1,
            flexShrink: 1,
            minSize: { width: t.Dimension.length(0) },
          }),
        }),
        PillButton(errScope, {
          label: fixed('重试'),
          variant: fixed('danger'),
          height: fixed(32),
          paddingX: fixed(12),
          fontSize: fixed(12),
          palette: props.palette,
          reduced: props.reduced,
          interactions: props.interactions,
          pressInScroll: false,
          onClick: () => {
            if (props.onRetry !== undefined) {
              props.onRetry();
            } else {
              props.onOpen();
            }
          },
        }),
      ),
  });

  return Column(
    scope,
    {
      width: '100%',
      gap: 7.2,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    barNode,
    errorBanner,
  );
}

export function SuggestionsCard(scope: Scope, props: SuggestionsCardProps): LimChild {
  const t = taffy();

  const cardDismissInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.store.dismissSuggestions(),
    trackPress: false,
    trackHover: false,
    a11y: { role: A11yRole.Button, label: '收起搜索建议' },
  });

  const panelHeight = computed<number>(() => {
    const count = props.store.suggestions().length;
    const contentH = 14 + count * 42.5;
    return Math.min(contentH, Math.max(SEARCH_SUGGESTIONS_MIN_HEIGHT, props.maxHeight()));
  });

  const indexedSuggestions = computed(() =>
    props.store.suggestions().map((term, idx) => ({ idx, term })),
  );

  return Card(
    scope,
    {
      palette: props.palette,
      radius: fixed(20),
      outlined: fixed(true),
      padding: fixed(7),
      style: fixed({
        size: { width: t.Dimension.percent(1) },
        flexShrink: 0,
      }),
    },
    LimNode(
      {
        style: fixed<TaffyStyle>({
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
          size: { width: t.Dimension.percent(1) },
        }),
        visual: fixed({ hit: HitMode.Auto }),
        attach: cardDismissInteractive.attach,
      },
      ScrollView(
        scope,
        {
          axes: 'vertical',
          width: fixed('100%'),
          height: () => Math.max(40, panelHeight() - 14),
        },
        Column(
          scope,
          {
            width: '100%',
            gap: 2.5,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          For({
            each: indexedSuggestions,
            key: (entry) => `sug:${entry.idx}:${entry.term}`,
            children: (rowScope, entry) => {
              const term = computed(() => entry().term);
              const isActive = computed(() => props.store.activeSuggestion() === entry().idx);
              const rowInteractive = useInteractive(rowScope, props.interactions, {
                onClick: () => props.store.selectKeyword(term()),
                trackPress: true,
                trackHover: true,
                pressInScroll: true,
                a11y: () => ({
                  role: A11yRole.Button,
                  label: term(),
                  selected: isActive(),
                }),
              });

              return LimNode(
                {
                  style: fixed<TaffyStyle>({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Row,
                    alignItems: t.AlignItems.Center,
                    flexShrink: 0,
                    gap: { width: t.LengthPercentage.length(10.4) },
                    size: {
                      width: t.Dimension.percent(1),
                      height: t.Dimension.length(40),
                    },
                    padding: {
                      left: t.LengthPercentage.length(12),
                      right: t.LengthPercentage.length(12),
                    },
                  }),
                  visual: (): VisualSpec => {
                    const p = props.palette();
                    const highlighted =
                      isActive() || (!props.reduced() && rowInteractive.hovered());
                    return {
                      shape: { kind: 'SelfRRect', radius: 10 },
                      hit: HitMode.Auto,
                      ...(highlighted
                        ? {
                            underlay: [
                              {
                                op: 'shape',
                                paint: { color: color4f(p.hover), antiAlias: true },
                              },
                            ],
                          }
                        : {}),
                      ...(rowInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
                    };
                  },
                  attach: rowInteractive.attach,
                },
                Icon(rowScope, {
                  name: fixed('search'),
                  size: fixed(14.4),
                  color: () => color4f(props.palette().muted),
                }),
                Text(rowScope, {
                  text: term,
                  fontSize: fixed(13.76),
                  color: () => color4f(props.palette().ink),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
              );
            },
          }),
        ),
      ),
    ),
  );
}
