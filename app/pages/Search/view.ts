/**
 * Pure TS Signals Search page (`SearchView` + `mountSearchPage`) for MiaoBili 0.4.1 (M3).
 *
 * Key architectural invariants:
 * - Idle state keeps the root background transparent so the host `plan.backdrop` 4dp 70% blur
 *   and `search_bg_alpha` 0<->1 crossfade shine through seamlessly; results state restores the
 *   opaque theme canvas background.
 * - Page content entrance and 160ms filter disclosure (`-6 -> 0 dp` + `0 -> 1` opacity) run on
 *   native `Slot<Matrix>` + `Slot<Scalar>` with zero per-frame Taffy height reflow, honoring
 *   `reducedMotion`.
 * - Liquid glass search bar (`maxWidth = 672dp`, `52dp` idle / `48dp` results) embeds `<TextInput>`
 *   (`lim-text-input-rquickjs`) and shifts upward automatically when `imeHeight > 0`.
 * - Video results use `VirtualGrid` + `<VideoCard mediaKey>` (2/4/5 columns); `user`/`bangumi`/
 *   `ft`/`live` pack multi-column rows into `VirtualList` with inner Taffy `Display.Grid`.
 */

import {
  For,
  LimNode,
  Show,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type LimSlotRef,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  SlotKind,
  skia,
  taffy,
  type DrawOp,
  type NodeHandle,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Badge,
  Button,
  Card,
  Chip,
  Column,
  EmptyState,
  GlassSurface,
  Grid,
  Icon,
  RetryState,
  Row,
  ScrollView,
  Tabs,
  Text,
  TextInput,
  VideoCard,
  VirtualGrid,
  VirtualList,
  createTabContentFade,
  type GlassSurfaceMode,
  type TabItem,
  type TextInputInstance,
  type VirtualGridController,
  type VirtualListController,
} from '../../components';
import {
  normalizeLoadFailure,
  type LoadFailure,
  type LoadFailurePhase,
} from '../../contracts/loadFailure';
import type {
  M3LoadIssue,
  M3PageFrame,
  SearchLinkFallbackProjection,
  SearchLiveItemProjection,
  SearchPgcItemProjection,
  SearchProjection,
  SearchTabId,
  SearchUserItemProjection,
} from '../../contracts/m3';
import type { PageInput } from '../../contracts/sections';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { createElasticController, createSpringController } from '../../native/motion';
import { emitUiIntent } from '../../native/uiIntents';
import {
  DEFAULT_SEARCH_PROJECTION,
  DEFAULT_SEARCH_TABS,
  SEARCH_FILTER_DISCLOSURE_OFFSET_Y,
  computeSearchIdlePadding,
  createSearchStore,
  normalizeSearchTab,
  type SearchStore,
} from '../../stores/search';
import { SPRING_PRESETS } from '../../theme/motion';
import {
  HIT_TARGET_MIN,
  NARROW_BREAKPOINT,
  TYPOGRAPHY,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import {
  DirectJumpCard,
  SEARCH_LIVE_MOBILE_BREAKPOINT,
  SearchLiveCard,
  SearchPgcCard,
  SearchSkeletonGrid,
  SearchSpinner,
  SearchUserCard,
  computeSearchResultGridMetrics,
  computeSearchVideoGridMetrics,
  estimateSearchLiveRowHeight,
  estimateSearchPgcRowHeight,
  estimateSearchUserRowHeight,
} from './cards';

export const SEARCH_BAR_MAX_WIDTH = 672;
export const SEARCH_BAR_IDLE_HEIGHT = 52;
export const SEARCH_BAR_RESULTS_HEIGHT = 48;
export const SEARCH_BAR_IDLE_GAP = 12;
export const SEARCH_BAR_BACK_WIDTH = 44;
export const SEARCH_TABS_HEIGHT = 44;
export const SEARCH_STATUS_ROW_HEIGHT = 24;
export const SEARCH_ENTRANCE_SHIFT_DP = 8;
export const SEARCH_PLACEHOLDER = '搜索视频、UP 主或粘贴链接';
export const SEARCH_HISTORY_HEADING = '搜索历史';
export const SEARCH_HISTORY_CLEAR = '清空';
export const SEARCH_HOT_HEADING = '热门搜索';
export const SEARCH_END_TEXT = '已浏览全部内容';
export const SEARCH_SUGGESTIONS_MAX_HEIGHT = 234;
export const SEARCH_SUGGESTIONS_MIN_HEIGHT = 58;

export type SearchPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
  readonly chrome?:
    | {
        readonly glassMode?: string | null | undefined;
        readonly gpu?: boolean | undefined;
      }
    | null
    | undefined;
};

export interface SearchPageContext {
  readonly address: Accessor<SearchPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedSearchPage {
  readonly node: LimChild;
  readonly sync: (address: SearchPageAddress) => void;
}

export interface SearchViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly frame: Accessor<M3PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: SearchStore;
  readonly interactions: InteractionRegistry;
  readonly loadFailure?: Accessor<LoadFailure | null> | undefined;
  readonly onRetry?: ((phase: LoadFailurePhase) => void) | undefined;
  readonly onTextInputController?: ((handle: TextInputInstance) => void) | undefined;
  readonly onVideoGridController?: ((ctrl: VirtualGridController) => void) | undefined;
  readonly onResultsListController?: ((ctrl: VirtualListController) => void) | undefined;
}

interface RowSlice<T> {
  readonly rowIndex: number;
  readonly key: string;
  readonly items: readonly T[];
}

type ResultsViewMode =
  | 'retry'
  | 'empty'
  | 'skeleton'
  | 'video'
  | 'bangumi'
  | 'ft'
  | 'live'
  | 'user';

function chunkItemsIntoRows<T>(
  items: readonly T[],
  columns: number,
  prefix: string,
): readonly RowSlice<T>[] {
  const cols = Math.max(1, Math.floor(columns));
  if (items.length === 0) return [];
  const rows: RowSlice<T>[] = [];
  for (let start = 0, rowIndex = 0; start < items.length; start += cols, rowIndex++) {
    rows.push({
      rowIndex,
      key: `${prefix}:row:${rowIndex}`,
      items: items.slice(start, start + cols),
    });
  }
  return rows;
}

function resolveGlassModeFromAddress(address: SearchPageAddress): GlassSurfaceMode {
  const pref = address.chrome?.glassMode;
  switch (pref) {
    case 'liquid':
      return 'liquid';
    case 'liquidPerformance':
      return 'performance';
    case 'blur':
      return 'blur';
    case 'tint':
      return 'tint';
    default:
      return address.chrome?.gpu === false ? 'blur' : 'liquid';
  }
}

interface DisclosureSlots {
  readonly opacitySlot: LimSlotRef<SlotKind.Scalar>;
  readonly matrixSlot: LimSlotRef<SlotKind.Matrix>;
}

/**
 * 160ms filter disclosure motion (`-6 -> 0 dp` vertical shift + `0 -> 1` opacity) driven by
 * Scope-owned `Slot<Matrix>` + `Slot<Scalar>` without mutating Taffy layout height per frame.
 */
function createFilterDisclosureSlots(
  scope: Scope,
  open: Accessor<boolean>,
  reduced: Accessor<boolean>,
): DisclosureSlots {
  const initialOpen = untrack(open);
  const initialOpacity = initialOpen ? 1 : 0;
  const initialOffset = initialOpen ? 0 : SEARCH_FILTER_DISCLOSURE_OFFSET_Y;

  const opacitySlot = createSlot(scope, SlotKind.Scalar, initialOpacity);
  const matrixSlot = createSlot(
    scope,
    SlotKind.Matrix,
    initialOffset === 0 ? skia().Matrix.identity() : skia().Matrix.translate(0, initialOffset),
  );

  const opacityCtrl = createSpringController(scope, opacitySlot.handle, {
    stiffness: SPRING_PRESETS.standard.stiffness,
    damping: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
    initial: initialOpacity,
  });
  const shiftCtrl = createElasticController(scope, matrixSlot.handle, {
    pivotX: 0,
    pivotY: 0,
    stiffnessX: SPRING_PRESETS.standard.stiffness,
    dampingX: SPRING_PRESETS.standard.damping,
    stiffnessY: SPRING_PRESETS.standard.stiffness,
    dampingY: SPRING_PRESETS.standard.damping,
    stiffnessPos: SPRING_PRESETS.standard.stiffness,
    dampingPos: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
  });
  if (initialOffset !== 0) {
    shiftCtrl.snap(1, 1, 0, initialOffset);
  }

  watch(
    scope,
    () => [open(), reduced()] as const,
    ([isOpen, isReduced], prev) => {
      const wasOpen = prev?.[0] ?? initialOpen;
      if (isReduced) {
        opacityCtrl.snap(isOpen ? 1 : 0);
        shiftCtrl.snap(1, 1, 0, isOpen ? 0 : SEARCH_FILTER_DISCLOSURE_OFFSET_Y);
        return;
      }
      if (isOpen && !wasOpen) {
        opacityCtrl.snap(0);
        shiftCtrl.snap(1, 1, 0, SEARCH_FILTER_DISCLOSURE_OFFSET_Y);
        opacityCtrl.setTarget(1);
        shiftCtrl.setTarget(1, 1, 0, 0);
      } else if (!isOpen && wasOpen) {
        opacityCtrl.setTarget(0);
        shiftCtrl.setTarget(1, 1, 0, SEARCH_FILTER_DISCLOSURE_OFFSET_Y);
      }
    },
    { equals: shallowArrayEqual },
  );

  return { opacitySlot, matrixSlot };
}

/**
 * 160ms content entrance shift + fade-in (`Slot<Matrix>` + `Slot<Scalar>`) when mounting Search
 * or transitioning between idle and results modes, snapping immediately under `reducedMotion`.
 */
function createPageEntranceSlots(
  scope: Scope,
  idle: Accessor<boolean>,
  reduced: Accessor<boolean>,
): DisclosureSlots {
  const initialReduced = untrack(reduced);
  const startAlpha = initialReduced ? 1 : 0;
  const startShift = initialReduced ? 0 : SEARCH_ENTRANCE_SHIFT_DP;

  const opacitySlot = createSlot(scope, SlotKind.Scalar, startAlpha);
  const matrixSlot = createSlot(
    scope,
    SlotKind.Matrix,
    startShift === 0 ? skia().Matrix.identity() : skia().Matrix.translate(0, startShift),
  );

  const opacityCtrl = createSpringController(scope, opacitySlot.handle, {
    stiffness: SPRING_PRESETS.standard.stiffness,
    damping: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
    initial: startAlpha,
  });
  const shiftCtrl = createElasticController(scope, matrixSlot.handle, {
    pivotX: 0,
    pivotY: 0,
    stiffnessX: SPRING_PRESETS.standard.stiffness,
    dampingX: SPRING_PRESETS.standard.damping,
    stiffnessY: SPRING_PRESETS.standard.stiffness,
    dampingY: SPRING_PRESETS.standard.damping,
    stiffnessPos: SPRING_PRESETS.standard.stiffness,
    dampingPos: SPRING_PRESETS.standard.damping,
    mass: SPRING_PRESETS.standard.mass,
  });

  if (initialReduced) {
    opacityCtrl.snap(1);
    shiftCtrl.snap(1, 1, 0, 0);
  } else {
    opacityCtrl.snap(0);
    shiftCtrl.snap(1, 1, 0, SEARCH_ENTRANCE_SHIFT_DP);
    opacityCtrl.setTarget(1);
    shiftCtrl.setTarget(1, 1, 0, 0);
  }

  watch(
    scope,
    () => [idle(), reduced()] as const,
    ([isIdle, isReduced], prev) => {
      if (isReduced) {
        opacityCtrl.snap(1);
        shiftCtrl.snap(1, 1, 0, 0);
        return;
      }
      const wasIdle = prev?.[0];
      if (wasIdle !== undefined && wasIdle !== isIdle) {
        const directionShift = isIdle ? -SEARCH_ENTRANCE_SHIFT_DP : SEARCH_ENTRANCE_SHIFT_DP;
        opacityCtrl.snap(0);
        shiftCtrl.snap(1, 1, 0, directionShift);
        opacityCtrl.setTarget(1);
        shiftCtrl.setTarget(1, 1, 0, 0);
      }
    },
    { equals: shallowArrayEqual },
  );

  return { opacitySlot, matrixSlot };
}

function IssueCard(
  scope: Scope,
  issue: Accessor<M3LoadIssue>,
  palette: Accessor<ThemePalette>,
): LimChild {
  const t = taffy();
  const measured = signal<{ readonly width: number; readonly height: number } | null>(null);
  let unobserve: (() => void) | undefined;

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        flexShrink: 0,
        gap: { height: t.LengthPercentage.length(4) },
        size: { width: t.Dimension.percent(1) },
        padding: {
          left: t.LengthPercentage.length(14),
          right: t.LengthPercentage.length(14),
          top: t.LengthPercentage.length(10),
          bottom: t.LengthPercentage.length(10),
        },
      }),
      visual: (): VisualSpec => {
        const p = palette();
        const box = measured();
        const hasBounds = box !== null && box.width > 0 && box.height > 0;
        const shape: NodeShape = hasBounds
          ? {
              kind: 'RRect',
              rect: { x: 0, y: 0, width: box.width, height: box.height },
              radius: 10,
            }
          : { kind: 'SelfBox' };
        const underlay: DrawOp[] = [
          {
            op: 'shape',
            paint: { color: color4f(p.danger, p.dark ? 33 / 255 : 23 / 255), antiAlias: true },
          },
          {
            op: 'shape',
            ...(hasBounds && box.width > 1 && box.height > 1
              ? {
                  geometry: {
                    kind: 'RRect' as const,
                    rect: { x: 0.5, y: 0.5, width: box.width - 1, height: box.height - 1 },
                    radius: 9.5,
                  },
                }
              : {}),
            paint: {
              style: 'Stroke',
              strokeWidth: 1,
              color: color4f(p.danger, 61 / 255),
              antiAlias: true,
            },
          },
        ];
        return { shape, hit: HitMode.IgnoreSubtree, underlay };
      },
      onMountNode: (handle: NodeHandle) => {
        unobserve?.();
        unobserve = observeNodeLayout(handle, (box) => {
          const prev = measured();
          if (
            prev === null ||
            Math.abs(prev.width - box.width) > 0.25 ||
            Math.abs(prev.height - box.height) > 0.25
          ) {
            measured(box);
          }
        });
      },
      onUnmountNode: () => {
        unobserve?.();
        unobserve = undefined;
        measured(null);
      },
    },
    Show({
      when: () => {
        const label = issue().label.trim();
        return label.length > 0 ? label : null;
      },
      children: (labelScope, labelText) =>
        Text(labelScope, {
          text: labelText,
          fontSize: fixed(13),
          fontWeight: fixed(600),
          color: () => color4f(palette().danger),
          maxLines: fixed(1),
        }),
    }),
    Text(scope, {
      text: () => issue().detail,
      fontSize: fixed(12.5),
      color: () => color4f(palette().danger),
      maxLines: fixed(3),
    }),
  );
}

function SearchBarSection(
  scope: Scope,
  props: {
    readonly store: SearchStore;
    readonly barWidth: Accessor<number>;
    readonly dark: Accessor<boolean>;
    readonly dpr: Accessor<number>;
    readonly glassMode: Accessor<GlassSurfaceMode>;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
    readonly onTextInputController?: ((handle: TextInputInstance) => void) | undefined;
  },
): LimChild {
  const t = taffy();

  const barHeight = computed(() =>
    props.store.idle() ? SEARCH_BAR_IDLE_HEIGHT : SEARCH_BAR_RESULTS_HEIGHT,
  );
  const pillWidth = computed(() => {
    const bw = props.barWidth();
    if (props.store.idle()) {
      return Math.max(80, bw - SEARCH_BAR_IDLE_HEIGHT - SEARCH_BAR_IDLE_GAP);
    }
    return Math.max(80, bw - SEARCH_BAR_BACK_WIDTH);
  });
  const pillRadius = computed(() => barHeight() * 0.5);

  const backButton = Show({
    when: () => !props.store.idle(),
    children: (backScope) => {
      const interactive = useInteractive(backScope, props.interactions, {
        onClick: () => props.store.cancel(),
        trackPress: true,
        trackHover: true,
        a11y: { role: A11yRole.Button, label: '返回' },
      });
      return LimNode(
        {
          style: fixed<TaffyStyle>({
            display: t.Display.Flex,
            alignItems: t.AlignItems.Center,
            justifyContent: t.JustifyContent.Center,
            flexShrink: 0,
            size: {
              width: t.Dimension.length(SEARCH_BAR_BACK_WIDTH),
              height: t.Dimension.length(SEARCH_BAR_RESULTS_HEIGHT),
            },
          }),
          visual: (): VisualSpec => {
            const p = props.palette();
            const hovered = !props.reduced() && interactive.hovered();
            return {
              shape: {
                kind: 'RRect',
                rect: { x: 0, y: 2, width: 44, height: 44 },
                radius: 22,
              },
              hit: HitMode.Auto,
              ...(hovered
                ? {
                    underlay: [
                      {
                        op: 'shape',
                        geometry: {
                          kind: 'RRect',
                          rect: { x: 0, y: 2, width: 44, height: 44 },
                          radius: 22,
                        },
                        paint: { color: color4f(p.hover), antiAlias: true },
                      },
                    ],
                  }
                : {}),
              ...(interactive.pressed() ? { layer: { opacity: 0.68 } } : {}),
            };
          },
          attach: interactive.attach,
        },
        Icon(backScope, {
          name: fixed('back'),
          size: fixed(20),
          color: () => color4f(props.palette().ink),
        }),
      );
    },
  });

  const submitButton = Show({
    when: props.store.showSubmitButton,
    children: (submitScope) => {
      const interactive = useInteractive(submitScope, props.interactions, {
        onClick: () => props.store.submit(),
        trackPress: true,
        trackHover: true,
        a11y: { role: A11yRole.Button, label: '搜索' },
      });
      return LimNode(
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
          visual: (): VisualSpec => {
            const p = props.palette();
            const hovered = !props.reduced() && interactive.hovered();
            return {
              shape: {
                kind: 'RRect',
                rect: { x: 0, y: 0, width: HIT_TARGET_MIN, height: HIT_TARGET_MIN },
                radius: HIT_TARGET_MIN * 0.5,
              },
              hit: HitMode.Auto,
              ...(hovered
                ? {
                    underlay: [
                      {
                        op: 'shape',
                        paint: { color: color4f(p.hover), antiAlias: true },
                      },
                    ],
                  }
                : {}),
              ...(interactive.pressed() ? { layer: { opacity: 0.68 } } : {}),
            };
          },
          attach: interactive.attach,
        },
        Icon(submitScope, {
          name: fixed('arrow-right'),
          size: fixed(20),
          color: () => color4f(props.palette().ink),
        }),
      );
    },
  });

  const inputGlassPill = GlassSurface(
    scope,
    {
      mode: props.glassMode,
      width: pillWidth,
      height: barHeight,
      radius: pillRadius,
      light: () => !props.dark(),
      dpr: props.dpr,
      style: fixed({
        flexShrink: 0,
        alignItems: t.AlignItems.Center,
      }),
    },
    Row(
      scope,
      {
        width: '100%',
        height: '100%',
        align: 'center',
        padding: { left: 10, right: 4 },
        gap: 2,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      TextInput(scope, {
        value: props.store.draft,
        focused: props.store.editing,
        imeAction: 'search',
        onChange: (text) => props.store.editDraft(text),
        onSubmit: () => props.store.submit(),
        onFocus: () => props.store.focus(),
        onBlur: () => props.store.blur(),
        onClear: () => props.store.clearInput(),
        leadingIcon: fixed('search'),
        clearable: fixed(true),
        placeholder: fixed(SEARCH_PLACEHOLDER),
        variant: 'ghost',
        height: barHeight,
        fontSize: fixed(15),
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
    ),
  );

  const idleCloseButton = Show({
    when: props.store.idle,
    children: (closeScope) => {
      const interactive = useInteractive(closeScope, props.interactions, {
        onClick: () => props.store.cancel(),
        trackPress: true,
        trackHover: true,
        a11y: { role: A11yRole.Button, label: '取消搜索' },
      });
      return GlassSurface(
        closeScope,
        {
          mode: props.glassMode,
          width: fixed(SEARCH_BAR_IDLE_HEIGHT),
          height: fixed(SEARCH_BAR_IDLE_HEIGHT),
          radius: fixed(SEARCH_BAR_IDLE_HEIGHT * 0.5),
          light: () => !props.dark(),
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
              shape: {
                kind: 'RRect',
                rect: {
                  x: 0,
                  y: 0,
                  width: SEARCH_BAR_IDLE_HEIGHT,
                  height: SEARCH_BAR_IDLE_HEIGHT,
                },
                radius: SEARCH_BAR_IDLE_HEIGHT * 0.5,
              },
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
    backButton,
    inputGlassPill,
    idleCloseButton,
  );
}

function SuggestionsCard(
  scope: Scope,
  props: {
    readonly store: SearchStore;
    readonly maxHeight: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
  },
): LimChild {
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
              const rowMeasure = signal<{ readonly width: number; readonly height: number } | null>(
                null,
              );
              let unobs: (() => void) | undefined;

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
                    const box = rowMeasure();
                    const hasBounds = box !== null && box.width > 0 && box.height > 0;
                    const shape: NodeShape = hasBounds
                      ? {
                          kind: 'RRect',
                          rect: { x: 0, y: 0, width: box.width, height: box.height },
                          radius: 10,
                        }
                      : { kind: 'SelfBox' };
                    return {
                      shape,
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
                  onMountNode: (handle) => {
                    unobs?.();
                    unobs = observeNodeLayout(handle, (box) => {
                      const prev = rowMeasure();
                      if (
                        prev === null ||
                        Math.abs(prev.width - box.width) > 0.25 ||
                        Math.abs(prev.height - box.height) > 0.25
                      ) {
                        rowMeasure(box);
                      }
                    });
                  },
                  onUnmountNode: () => {
                    unobs?.();
                    unobs = undefined;
                    rowMeasure(null);
                  },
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

function LinkFallbackSection(
  scope: Scope,
  props: {
    readonly fallback: Accessor<SearchLinkFallbackProjection>;
    readonly store: SearchStore;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
  },
): LimChild {
  const t = taffy();
  return Column(
    scope,
    {
      width: '100%',
      gap: 12,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        width: '100%',
        align: 'center',
        gap: 10,
        wrap: true,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Button(scope, {
        variant: 'secondary',
        label: () => props.fallback().editLabel || '修改关键词',
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onClick: () => props.store.editLinkQuery(),
      }),
      Button(scope, {
        variant: 'primary',
        label: () => props.fallback().keywordLabel || '按关键词搜索',
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onClick: () => props.store.searchAsKeyword(),
      }),
    ),
    Show({
      when: () => {
        const title = props.fallback().resolvedTitle;
        return title !== null && title.trim().length > 0 ? title.trim() : null;
      },
      children: (resScope, titleText) =>
        Card(
          resScope,
          {
            palette: props.palette,
            radius: fixed(12),
            outlined: fixed(true),
            padding: fixed({ left: 16, right: 16, top: 12, bottom: 12 }),
            interactions: props.interactions,
            onClick: () => {
              if (props.fallback().canOpenTarget) {
                props.store.openDirectJump();
              }
            },
            a11y: () => ({
              role: A11yRole.Button,
              label: titleText(),
              description: props.fallback().query,
              disabled: !props.fallback().canOpenTarget,
            }),
            style: fixed({
              flexDirection: t.FlexDirection.Row,
              alignItems: t.AlignItems.Center,
              gap: { width: t.LengthPercentage.length(12) },
              size: { width: t.Dimension.percent(1) },
            }),
          },
          Column(
            resScope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              gap: 3,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Text(resScope, {
              text: titleText,
              fontSize: fixed(14),
              fontWeight: fixed(600),
              color: () => color4f(props.palette().ink),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
            Text(resScope, {
              text: () => props.fallback().query,
              fontSize: fixed(12),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              ellipsis: fixed(true),
            }),
          ),
          Icon(resScope, {
            name: fixed('chevron'),
            size: fixed(16),
            color: () => color4f(props.palette().muted),
          }),
        ),
    }),
  );
}

function SearchHistoryCard(
  scope: Scope,
  props: {
    readonly store: SearchStore;
    readonly viewportWidth: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
  },
): LimChild {
  const t = taffy();
  const visibleLimit = computed(() =>
    props.viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT ? 4 : 6,
  );
  const listHeight = computed(() => Math.min(props.store.history().length, visibleLimit()) * 48);

  return Card(
    scope,
    {
      palette: props.palette,
      radius: fixed(20),
      outlined: fixed(true),
      style: fixed({
        size: { width: t.Dimension.percent(1) },
        flexShrink: 0,
        padding: { bottom: t.LengthPercentage.length(6) },
      }),
    },
    Row(
      scope,
      {
        width: '100%',
        align: 'center',
        justify: 'between',
        padding: { left: 18, right: 8, top: 2, bottom: 0 },
        minHeight: HIT_TARGET_MIN,
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Text(scope, {
        text: fixed(SEARCH_HISTORY_HEADING),
        fontSize: fixed(14),
        fontWeight: fixed(600),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
      }),
      Button(scope, {
        variant: 'ghost',
        label: fixed(SEARCH_HISTORY_CLEAR),
        fontSize: fixed(13),
        color: () => props.palette().muted,
        minHitHeight: HIT_TARGET_MIN,
        disabled: props.store.pending,
        palette: props.palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onClick: () => props.store.clearHistory(),
        style: fixed({
          padding: {
            left: t.LengthPercentage.length(10),
            right: t.LengthPercentage.length(10),
          },
        }),
      }),
    ),
    ScrollView(
      scope,
      {
        axes: 'vertical',
        width: fixed('100%'),
        height: listHeight,
      },
      Column(
        scope,
        {
          width: '100%',
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        For({
          each: props.store.history,
          key: (term) => `hist:${term}`,
          children: (rowScope, term) => {
            const selectInteractive = useInteractive(rowScope, props.interactions, {
              onClick: () => props.store.selectKeyword(term()),
              trackPress: true,
              trackHover: true,
              pressInScroll: true,
              a11y: () => ({
                role: A11yRole.Button,
                label: term(),
              }),
            });
            const removeInteractive = useInteractive(rowScope, props.interactions, {
              onClick: () => props.store.removeHistory(term()),
              trackPress: true,
              trackHover: true,
              pressInScroll: true,
              a11y: () => ({
                role: A11yRole.Button,
                label: `删除搜索历史 ${term()}`,
                disabled: props.store.pending(),
              }),
            });

            return Row(
              rowScope,
              {
                width: '100%',
                height: 48,
                align: 'center',
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              LimNode(
                {
                  style: fixed<TaffyStyle>({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Row,
                    alignItems: t.AlignItems.Center,
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                    size: { height: t.Dimension.length(48) },
                    gap: { width: t.LengthPercentage.length(14) },
                    padding: {
                      left: t.LengthPercentage.length(18),
                      right: t.LengthPercentage.length(8),
                    },
                  }),
                  visual: (): VisualSpec => {
                    const p = props.palette();
                    const hovered = !props.reduced() && selectInteractive.hovered();
                    return {
                      hit: HitMode.Auto,
                      ...(hovered
                        ? {
                            underlay: [
                              {
                                op: 'shape',
                                paint: { color: color4f(p.hover), antiAlias: true },
                              },
                            ],
                          }
                        : {}),
                      ...(selectInteractive.pressed() ? { layer: { opacity: 0.78 } } : {}),
                    };
                  },
                  attach: selectInteractive.attach,
                },
                Icon(rowScope, {
                  name: fixed('history'),
                  size: fixed(16),
                  color: () => color4f(props.palette().muted),
                }),
                Text(rowScope, {
                  text: term,
                  fontSize: fixed(15),
                  color: () => color4f(props.palette().ink),
                  maxLines: fixed(1),
                  ellipsis: fixed(true),
                  style: fixed({
                    flexGrow: 1,
                    flexShrink: 1,
                    minSize: { width: t.Dimension.length(0) },
                  }),
                }),
              ),
              LimNode(
                {
                  style: fixed<TaffyStyle>({
                    display: t.Display.Flex,
                    alignItems: t.AlignItems.Center,
                    justifyContent: t.JustifyContent.Center,
                    flexShrink: 0,
                    size: {
                      width: t.Dimension.length(48),
                      height: t.Dimension.length(48),
                    },
                  }),
                  visual: (): VisualSpec => ({
                    hit: HitMode.Auto,
                    ...(props.store.pending()
                      ? { layer: { opacity: 0.4 } }
                      : removeInteractive.pressed()
                        ? { layer: { opacity: 0.68 } }
                        : {}),
                  }),
                  attach: removeInteractive.attach,
                },
                Icon(rowScope, {
                  name: fixed('close'),
                  size: fixed(14),
                  color: () => color4f(props.palette().muted),
                }),
              ),
            );
          },
        }),
      ),
    ),
  );
}

function TrendingHotCard(
  scope: Scope,
  props: {
    readonly store: SearchStore;
    readonly viewportWidth: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
  },
): LimChild {
  const t = taffy();
  const isMobile = computed(() => props.viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT);
  const columns = computed(() => (isMobile() ? 1 : 2));

  return Column(
    scope,
    {
      width: '100%',
      gap: 10,
      shrink: 0,
      padding: { top: 8 },
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        width: '100%',
        align: 'center',
        gap: 6,
        padding: { left: 2 },
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Icon(scope, {
        name: fixed('ranking'),
        size: fixed(14.4),
        color: () => color4f(props.palette().muted),
      }),
      Text(scope, {
        text: fixed(SEARCH_HOT_HEADING),
        fontSize: fixed(13.1),
        fontWeight: fixed(600),
        color: () => color4f(props.palette().muted),
        maxLines: fixed(1),
      }),
    ),
    Card(
      scope,
      {
        palette: props.palette,
        radius: fixed(16),
        outlined: fixed(true),
        padding: () => (isMobile() ? 6 : 9),
        style: fixed({
          size: { width: t.Dimension.percent(1) },
          flexShrink: 0,
        }),
      },
      Grid(
        scope,
        {
          columns,
          columnGap: 8,
          rowGap: 2.5,
          width: '100%',
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        For({
          each: props.store.hot,
          key: (item) => `hot:${item.rank}:${item.keyword}`,
          children: (itemScope, item) => {
            const topThree = computed(() => item().rank > 0 && item().rank <= 3);
            const interactive = useInteractive(itemScope, props.interactions, {
              onClick: () => props.store.selectKeyword(item().keyword),
              trackPress: true,
              trackHover: true,
              pressInScroll: true,
              a11y: () => {
                const cur = item();
                return {
                  role: A11yRole.Button,
                  label: `${cur.rank}. ${cur.showName || cur.keyword}`,
                };
              },
            });
            const rowMeasure = signal<{ readonly width: number; readonly height: number } | null>(
              null,
            );
            let unobs: (() => void) | undefined;

            return LimNode(
              {
                style: fixed<TaffyStyle>({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  gap: { width: t.LengthPercentage.length(10) },
                  size: {
                    width: t.Dimension.percent(1),
                    height: t.Dimension.length(42),
                  },
                  padding: {
                    left: t.LengthPercentage.length(10),
                    right: t.LengthPercentage.length(10),
                  },
                }),
                visual: (): VisualSpec => {
                  const p = props.palette();
                  const hovered = !props.reduced() && interactive.hovered();
                  const box = rowMeasure();
                  const hasBounds = box !== null && box.width > 0 && box.height > 0;
                  const shape: NodeShape = hasBounds
                    ? {
                        kind: 'RRect',
                        rect: { x: 0, y: 0, width: box.width, height: box.height },
                        radius: 10,
                      }
                    : { kind: 'SelfBox' };
                  return {
                    shape,
                    hit: HitMode.Auto,
                    ...(hovered
                      ? {
                          underlay: [
                            {
                              op: 'shape',
                              paint: { color: color4f(p.hover), antiAlias: true },
                            },
                          ],
                        }
                      : {}),
                    ...(interactive.pressed() ? { layer: { opacity: 0.78 } } : {}),
                  };
                },
                attach: interactive.attach,
                onMountNode: (handle) => {
                  unobs?.();
                  unobs = observeNodeLayout(handle, (box) => {
                    const prev = rowMeasure();
                    if (
                      prev === null ||
                      Math.abs(prev.width - box.width) > 0.25 ||
                      Math.abs(prev.height - box.height) > 0.25
                    ) {
                      rowMeasure(box);
                    }
                  });
                },
                onUnmountNode: () => {
                  unobs?.();
                  unobs = undefined;
                  rowMeasure(null);
                },
              },
              Text(itemScope, {
                text: () => String(item().rank),
                fontSize: fixed(12.5),
                fontWeight: () => (topThree() ? 600 : 400),
                color: () => color4f(topThree() ? props.palette().accent : props.palette().muted),
                align: fixed('center'),
                maxLines: fixed(1),
                style: fixed({
                  flexShrink: 0,
                  size: { width: t.Dimension.length(20) },
                }),
              }),
              Text(itemScope, {
                text: () => item().showName || item().keyword,
                fontSize: fixed(13.5),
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
  );
}

function FilterPanelSection(
  scope: Scope,
  props: {
    readonly store: SearchStore;
    readonly viewportWidth: Accessor<number>;
    readonly disclosure: DisclosureSlots;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
  },
): LimChild {
  const t = taffy();
  const isMobile = computed(() => props.viewportWidth() <= SEARCH_LIVE_MOBILE_BREAKPOINT);
  const isTouch = computed(() => isMobile() || props.store.coarse());
  const chipMinHitHeight = computed(() => (isTouch() ? HIT_TARGET_MIN : 32));
  const railHeight = computed(() => (isTouch() ? HIT_TARGET_MIN : 36));

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        flexShrink: 0,
        size: { width: t.Dimension.percent(1) },
        margin: { bottom: t.LengthPercentageAuto.length(12) },
      }),
      visual: fixed<VisualSpec>({
        hit: HitMode.PassThroughSelf,
        transform: props.disclosure.matrixSlot.handle,
        layer: { opacity: props.disclosure.opacitySlot.handle },
      }),
    },
    Card(
      scope,
      {
        palette: props.palette,
        radius: fixed(12),
        outlined: fixed(true),
        padding: () =>
          isMobile()
            ? { left: 11, right: 11, top: 10, bottom: 10 }
            : { left: 14, right: 14, top: 11, bottom: 11 },
        style: fixed({
          size: { width: t.Dimension.percent(1) },
          gap: { height: t.LengthPercentage.length(7) },
          flexShrink: 0,
        }),
      },
      For({
        each: props.store.filterRows,
        key: (row) => row.rail || row.key,
        children: (rowScope, row) => {
          const visibleOptions = computed(() => row().options.filter((o) => o.visible));
          return Row(
            rowScope,
            {
              width: '100%',
              align: 'center',
              gap: 10,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Text(rowScope, {
              text: () => row().label,
              fontSize: fixed(12.2),
              fontWeight: fixed(500),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
              style: fixed({
                flexShrink: 0,
                size: { width: t.Dimension.length(36) },
              }),
            }),
            ScrollView(
              rowScope,
              {
                axes: 'horizontal',
                height: railHeight,
                style: fixed({
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
                contentStyle: fixed({
                  alignItems: t.AlignItems.Center,
                }),
              },
              Row(
                rowScope,
                {
                  align: 'center',
                  gap: 6,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                For({
                  each: visibleOptions,
                  key: (opt) => `${row().key}:${String(opt.value)}`,
                  children: (optScope, opt) =>
                    Chip(optScope, {
                      label: () => opt().label,
                      selected: () => opt().active,
                      minHitHeight: untrack(chipMinHitHeight),
                      pressInScroll: true,
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => {
                        const r = row();
                        const o = opt();
                        props.store.applyFilter(r.key, o.value);
                      },
                    }),
                }),
              ),
            ),
          );
        },
      }),
      Show({
        when: props.store.hasActiveFilters,
        children: (resetScope) =>
          Row(
            resetScope,
            {
              width: '100%',
              align: 'center',
              justify: 'end',
              padding: { top: 2 },
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Button(resetScope, {
              variant: 'ghost',
              icon: fixed('retry'),
              label: props.store.resetLabel,
              fontSize: fixed(12.2),
              iconSize: fixed(13),
              color: () => props.palette().muted,
              minHitHeight: untrack(chipMinHitHeight),
              palette: props.palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: () => props.store.resetFilters(),
              style: fixed({
                padding: {
                  left: t.LengthPercentage.length(10),
                  right: t.LengthPercentage.length(10),
                },
              }),
            }),
          ),
      }),
    ),
  );
}

function ResultsFooter(
  scope: Scope,
  props: {
    readonly store: SearchStore;
    readonly appendFailure: Accessor<LoadFailure | null>;
    readonly onRetryAppend: () => void;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
  },
): LimChild {
  return Column(
    scope,
    {
      width: '100%',
      align: 'center',
      justify: 'center',
      padding: { top: 16, bottom: 16 },
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: props.appendFailure,
      children: (failScope) =>
        RetryState(failScope, {
          failure: props.appendFailure,
          onRetry: props.onRetryAppend,
          busy: props.store.loading,
          width: fixed('100%'),
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          pressInScroll: true,
        }),
    }),
    Show({
      when: () => props.appendFailure() === null && props.store.loading() && props.store.hasMore(),
      children: (loadScope) =>
        Row(
          loadScope,
          {
            align: 'center',
            justify: 'center',
            gap: 8,
            height: 32,
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          SearchSpinner(loadScope, {
            size: 14,
            color: () => color4f(props.palette().muted, 191 / 255),
            reduced: props.reduced,
          }),
          Text(loadScope, {
            text: fixed('正在加载更多…'),
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
        ),
    }),
    Show({
      when: () => props.appendFailure() === null && props.store.showEndFooter(),
      children: (endScope) =>
        Text(endScope, {
          text: fixed(SEARCH_END_TEXT),
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () => color4f(props.palette().muted),
          align: fixed('center'),
          maxLines: fixed(1),
        }),
    }),
  );
}

export function SearchView(scope: Scope, props: SearchViewProps): LimChild {
  const t = taffy();
  const palette = computed<ThemePalette>(() => resolvePalette(props.dark()));
  const dpr: Accessor<number> = props.dpr ?? (() => 1);
  const glassMode: Accessor<GlassSurfaceMode> = props.glassMode ?? (() => 'liquid');
  const indexedIssues = computed(() => props.store.issues().map((issue, idx) => ({ idx, issue })));
  const activeLoadFailure = computed<LoadFailure | null>(() =>
    props.loadFailure !== undefined ? props.loadFailure() : props.store.loadFailure(),
  );
  const initialFailure = computed<LoadFailure | null>(() => {
    const failure = activeLoadFailure();
    return failure !== null && failure.phase === 'initial' ? failure : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const failure = activeLoadFailure();
    return failure !== null && failure.phase === 'refresh' ? failure : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const failure = activeLoadFailure();
    return failure !== null && failure.phase === 'append' ? failure : null;
  });
  const triggerRetry = (phase: LoadFailurePhase): void => {
    if (props.onRetry !== undefined) {
      props.onRetry(phase);
    } else {
      props.store.retry(phase);
    }
  };

  // Avoid double subtraction when the host already trimmed `viewportHeight` for IME, while still
  // responding if a caller only updates `store.imeHeight` without shrinking `viewportHeight`.
  const effectiveViewportHeight = computed<number>(() => {
    const vpH = Math.max(1, props.viewportHeight());
    const ime = props.store.imeHeight();
    if (ime <= 0) return vpH;
    const fullH = props.height();
    if (Number.isFinite(fullH) && fullH > 0) {
      return Math.max(1, Math.min(vpH, Math.max(1, fullH - ime)));
    }
    return vpH;
  });

  const leftPad = computed<number>(() => Math.max(0, props.frame().x));
  const contentWidth = computed<number>(() => Math.max(1, props.frame().width));
  const rightPad = computed<number>(() => Math.max(0, props.width() - leftPad() - contentWidth()));
  const bottomPad = computed<number>(() => Math.max(16, props.frame().bottom));
  const barWidth = computed<number>(() => Math.min(contentWidth(), SEARCH_BAR_MAX_WIDTH));
  const idleTopPadding = computed<number>(() => {
    const frameY = Math.max(0, props.frame().y);
    return props.store.idle()
      ? frameY + computeSearchIdlePadding(effectiveViewportHeight(), frameY)
      : frameY;
  });

  const entranceSlots = createPageEntranceSlots(scope, props.store.idle, props.reduced);
  const filterDisclosure = createFilterDisclosureSlots(
    scope,
    props.store.filtersOpen,
    props.reduced,
  );
  const tabContentFadeSlot = createTabContentFade(scope, props.store.activeTab, props.reduced);

  const tabItems = computed<readonly TabItem<SearchTabId>[]>(() =>
    props.store.tabs().map((tab) => ({
      id: tab.id,
      label: tab.label,
    })),
  );

  const filterButtonWidth = computed<number>(() => {
    if (!props.store.hasFilters()) return 0;
    return contentWidth() < 320 ? 48 : 66;
  });
  const tabsWidth = computed<number>(() =>
    Math.max(0, Math.min(contentWidth() - filterButtonWidth(), 5 * 80)),
  );

  const estimatedFilterPanelHeight = computed<number>(() => {
    if (!props.store.filtersOpen()) return 0;
    const rows = props.store.filterRows().length;
    if (rows === 0) return 0;
    const touch = props.width() <= SEARCH_LIVE_MOBILE_BREAKPOINT || props.store.coarse();
    const rowH = touch ? HIT_TARGET_MIN : 36;
    const resetH = props.store.hasActiveFilters() ? rowH + 4 : 0;
    return 24 + rows * rowH + Math.max(0, rows - 1) * 7 + resetH + 12;
  });

  const resultsViewportHeight = computed<number>(() => {
    const frameY = Math.max(0, props.frame().y);
    const barH = SEARCH_BAR_RESULTS_HEIGHT;
    const directH = props.store.directJump() !== null ? 56 : 0;
    const tabsH = SEARCH_TABS_HEIGHT + 16;
    const filtersH = estimatedFilterPanelHeight();
    const refreshH = refreshFailure() !== null ? 76 : 0;
    const statusH = props.store.showStatusRow() ? SEARCH_STATUS_ROW_HEIGHT + 8 : 0;
    const used = frameY + barH + directH + tabsH + filtersH + refreshH + statusH;
    return Math.max(120, effectiveViewportHeight() - used);
  });

  const idleBodyHeight = computed<number>(() => {
    const used = idleTopPadding() + SEARCH_BAR_IDLE_HEIGHT;
    return Math.max(120, effectiveViewportHeight() - used);
  });

  const suggestionsMaxHeight = computed<number>(() => {
    const top = idleTopPadding() + SEARCH_BAR_IDLE_HEIGHT + 12;
    return Math.max(
      SEARCH_SUGGESTIONS_MIN_HEIGHT,
      Math.min(SEARCH_SUGGESTIONS_MAX_HEIGHT, effectiveViewportHeight() - top - 20),
    );
  });

  const videoMetrics = computed(() => computeSearchVideoGridMetrics(props.width(), contentWidth()));
  const userMetrics = computed(() =>
    computeSearchResultGridMetrics('user', props.width(), contentWidth()),
  );
  const pgcMetrics = computed(() =>
    computeSearchResultGridMetrics(
      props.store.activeTab() === 'ft' ? 'ft' : 'bangumi',
      props.width(),
      contentWidth(),
    ),
  );
  const liveMetrics = computed(() =>
    computeSearchResultGridMetrics('live', props.width(), contentWidth()),
  );

  const userRows = computed<readonly RowSlice<SearchUserItemProjection>[]>(() =>
    chunkItemsIntoRows(props.store.users(), userMetrics().columns, 'user'),
  );
  const pgcRows = computed<readonly RowSlice<SearchPgcItemProjection>[]>(() =>
    chunkItemsIntoRows(props.store.pgc(), pgcMetrics().columns, props.store.activeTab()),
  );
  const liveRows = computed<readonly RowSlice<SearchLiveItemProjection>[]>(() =>
    chunkItemsIntoRows(props.store.live(), liveMetrics().columns, 'live'),
  );

  const resultsMode = computed<ResultsViewMode>(() => {
    if (initialFailure() !== null) return 'retry';
    if (props.store.isEmpty()) return 'empty';
    if (!props.store.hasResults() && props.store.loading()) return 'skeleton';
    return props.store.activeTab();
  });

  const idleBody = (idleScope: Scope): LimChild => {
    const dismissBackdrop = useInteractive(idleScope, props.interactions, {
      onClick: () => {
        if (props.store.showSuggestions()) {
          props.store.dismissSuggestions();
        }
      },
      trackPress: false,
      trackHover: false,
    });

    return ScrollView(
      idleScope,
      {
        axes: 'vertical',
        primary: true,
        width: props.width,
        height: idleBodyHeight,
        contentStyle: computed(() => ({
          alignItems: t.AlignItems.Center,
          padding: {
            top: t.LengthPercentage.length(12),
            left: t.LengthPercentage.length(leftPad()),
            right: t.LengthPercentage.length(rightPad()),
            bottom: t.LengthPercentage.length(bottomPad()),
          },
        })),
      },
      LimNode(
        {
          style: () => ({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            flexShrink: 0,
            gap: { height: t.LengthPercentage.length(12) },
            size: { width: t.Dimension.length(barWidth()) },
          }),
          visual: () => ({
            hit: props.store.showSuggestions() ? HitMode.Auto : HitMode.PassThroughSelf,
          }),
          attach: dismissBackdrop.attach,
        },
        Show({
          when: props.store.directJump,
          children: (jumpScope, jump) =>
            DirectJumpCard(jumpScope, {
              jump,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onOpen: () => props.store.openDirectJump(),
              onRetry: () => props.store.openDirectJump(),
            }),
        }),
        Show({
          when: () => (props.store.fallback() ? props.store.linkFallback() : null),
          children: (fbScope, fb) =>
            LinkFallbackSection(fbScope, {
              fallback: fb,
              store: props.store,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
        }),
        Show({
          when: props.store.showSuggestions,
          children: (sugScope) =>
            SuggestionsCard(sugScope, {
              store: props.store,
              maxHeight: suggestionsMaxHeight,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
        }),
        Show({
          when: () => initialFailure() ?? refreshFailure(),
          children: (failScope, failureAcc) =>
            RetryState(failScope, {
              failure: failureAcc,
              onRetry: () => triggerRetry(untrack(failureAcc).phase),
              busy: props.store.loading,
              width: barWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        Show({
          when: () => initialFailure() === null && props.store.issues().length > 0,
          children: (issuesScope) =>
            Column(
              issuesScope,
              {
                width: '100%',
                gap: 8,
                shrink: 0,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              For({
                each: indexedIssues,
                key: (entry) => `idle-issue:${entry.idx}:${entry.issue.label}`,
                children: (itemScope, entry) => IssueCard(itemScope, () => entry().issue, palette),
              }),
            ),
        }),
        Show({
          when: props.store.showHistory,
          children: (histScope) =>
            SearchHistoryCard(histScope, {
              store: props.store,
              viewportWidth: props.width,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
        }),
        Show({
          when: props.store.showHot,
          children: (hotScope) =>
            TrendingHotCard(hotScope, {
              store: props.store,
              viewportWidth: props.width,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
        }),
      ),
    );
  };

  const resultsBody = (resScope: Scope): LimChild => {
    const filterToggleInteractive = useInteractive(resScope, props.interactions, {
      onClick: () => props.store.toggleFilters(),
      trackPress: true,
      trackHover: true,
      a11y: () => ({
        role: A11yRole.Button,
        label: props.store.filtersOpen() ? '收起筛选' : '展开筛选',
        toggled: props.store.filtersOpen(),
      }),
    });

    const handleResultsEndReached = (): void => {
      if (untrack(activeLoadFailure)?.phase === 'append') return;
      props.store.loadMore();
    };

    const renderResultsList = (modeScope: Scope, mode: ResultsViewMode): LimChild => {
      if (mode === 'retry') {
        return Column(
          modeScope,
          {
            width: props.width,
            height: resultsViewportHeight,
            align: 'center',
            justify: 'center',
            padding: computed(() => ({
              left: leftPad(),
              right: rightPad(),
              bottom: bottomPad(),
            })),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          RetryState(modeScope, {
            failure: initialFailure,
            onRetry: () => triggerRetry('initial'),
            busy: props.store.loading,
            width: contentWidth,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: false,
          }),
        );
      }

      if (mode === 'empty') {
        return Column(
          modeScope,
          {
            width: props.width,
            height: resultsViewportHeight,
            align: 'center',
            justify: 'center',
            padding: computed(() => ({
              left: leftPad(),
              right: rightPad(),
              bottom: bottomPad(),
            })),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          EmptyState(modeScope, {
            icon: fixed('search'),
            title: props.store.emptyText,
            actionLabel: () =>
              props.store.hasActiveFilters() ? props.store.resetEmptyLabel() : undefined,
            onAction: () => props.store.resetFilters(),
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
        );
      }

      if (mode === 'skeleton') {
        return ScrollView(
          modeScope,
          {
            axes: 'vertical',
            primary: true,
            width: props.width,
            height: resultsViewportHeight,
            contentStyle: computed(() => ({
              padding: {
                left: t.LengthPercentage.length(leftPad()),
                right: t.LengthPercentage.length(rightPad()),
                bottom: t.LengthPercentage.length(bottomPad()),
              },
            })),
          },
          SearchSkeletonGrid(modeScope, {
            tab: props.store.activeTab,
            viewportWidth: props.width,
            contentWidth,
            palette,
          }),
        );
      }

      if (mode === 'video') {
        return VirtualGrid(modeScope, {
          items: props.store.videos,
          keyOf: (card, idx) =>
            card.mediaKey.length > 0 ? card.mediaKey : `vid:${card.index}:${idx}`,
          columns: () => videoMetrics().columns,
          rowHeight: () => videoMetrics().rowHeight,
          columnGap: () => videoMetrics().columnGap,
          rowGap: () => videoMetrics().rowGap,
          primary: true,
          width: props.width,
          viewportHeight: resultsViewportHeight,
          padding: computed(() => ({
            left: leftPad(),
            right: rightPad(),
            bottom: bottomPad(),
          })),
          initialOffset: untrack(props.store.initialScrollY),
          onEndReached: handleResultsEndReached,
          onController: props.onVideoGridController,
          footer: (footerScope) =>
            ResultsFooter(footerScope, {
              store: props.store,
              appendFailure,
              onRetryAppend: () => triggerRetry('append'),
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          renderItem: (itemScope, card) => {
            const cardData = untrack(card);
            return VideoCard(itemScope, {
              width: () => videoMetrics().cardWidth,
              coverAsset: () => card().coverAsset,
              title: () => card().title,
              author: () => card().author,
              mediaKey: () => card().mediaKey,
              playCount: () => card().playCount,
              duration: () => {
                const c = card();
                if (c.durationText.trim().length > 0) return c.durationText;
                return c.durationMs > 0 ? Math.floor(c.durationMs / 1000) : null;
              },
              publishDate: () => card().publishTs,
              progress: () => card().progress,
              coarse: props.store.coarse,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              onClick: () => props.store.openResult(card().index),
              onAuthorClick: () => {
                const mid = card().authorId.trim();
                if (mid.length > 0 && mid !== '0') {
                  props.store.openResultAuthor(mid);
                }
              },
              ...(cardData.canOpenMenu
                ? {
                    onContextMenu: (anchor) => {
                      const c = untrack(card);
                      if (c.canOpenMenu) {
                        props.store.openResultMenu(c.index, [
                          anchor.x,
                          anchor.y,
                          anchor.width,
                          anchor.height,
                        ]);
                      }
                    },
                  }
                : {}),
            });
          },
        });
      }

      if (mode === 'user') {
        return VirtualList(modeScope, {
          items: userRows,
          keyOf: (row) => row.key,
          itemHeight: () => estimateSearchUserRowHeight(props.width()),
          gap: () => userMetrics().rowGap,
          primary: true,
          width: props.width,
          viewportHeight: resultsViewportHeight,
          padding: computed(() => ({
            left: leftPad(),
            right: rightPad(),
            bottom: bottomPad(),
          })),
          initialOffset: untrack(props.store.initialScrollY),
          onEndReached: handleResultsEndReached,
          onController: props.onResultsListController,
          footer: (footerScope) =>
            ResultsFooter(footerScope, {
              store: props.store,
              appendFailure,
              onRetryAppend: () => triggerRetry('append'),
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          renderItem: (rowScope, row) =>
            Grid(
              rowScope,
              {
                columns: () => userMetrics().columns,
                columnGap: () => userMetrics().columnGap,
                width: '100%',
                style: fixed({ flexShrink: 0 }),
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              For({
                each: () => row().items,
                key: (user) => user.mid || `u:${user.index}`,
                children: (itemScope, user) =>
                  SearchUserCard(itemScope, {
                    user,
                    viewportWidth: props.width,
                    coarse: props.store.coarse,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    onOpen: () => props.store.openResult(user().index),
                    onToggleFollow: () => {
                      const u = user();
                      props.store.toggleFollowUser(u.index, u.mid);
                    },
                  }),
              }),
            ),
        });
      }

      if (mode === 'live') {
        return VirtualList(modeScope, {
          items: liveRows,
          keyOf: (row) => row.key,
          itemHeight: () => estimateSearchLiveRowHeight(liveMetrics().cardWidth, props.width()),
          gap: () => liveMetrics().rowGap,
          primary: true,
          width: props.width,
          viewportHeight: resultsViewportHeight,
          padding: computed(() => ({
            left: leftPad(),
            right: rightPad(),
            bottom: bottomPad(),
          })),
          initialOffset: untrack(props.store.initialScrollY),
          onEndReached: handleResultsEndReached,
          onController: props.onResultsListController,
          footer: (footerScope) =>
            ResultsFooter(footerScope, {
              store: props.store,
              appendFailure,
              onRetryAppend: () => triggerRetry('append'),
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
          renderItem: (rowScope, row) =>
            Grid(
              rowScope,
              {
                columns: () => liveMetrics().columns,
                columnGap: () => liveMetrics().columnGap,
                width: '100%',
                style: fixed({ flexShrink: 0 }),
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              For({
                each: () => row().items,
                key: (liveItem) => liveItem.roomId || `l:${liveItem.index}`,
                children: (itemScope, liveItem) =>
                  SearchLiveCard(itemScope, {
                    item: liveItem,
                    cardWidth: () => liveMetrics().cardWidth,
                    viewportWidth: props.width,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    onOpen: () => props.store.openResult(liveItem().index),
                    onOpenAuthor: (mid) => props.store.openResultAuthor(mid),
                  }),
              }),
            ),
        });
      }

      // 'bangumi' | 'ft'
      return VirtualList(modeScope, {
        items: pgcRows,
        keyOf: (row) => row.key,
        itemHeight: (row) =>
          estimateSearchPgcRowHeight(row.items, pgcMetrics().cardWidth, props.width()),
        gap: () => pgcMetrics().rowGap,
        primary: true,
        width: props.width,
        viewportHeight: resultsViewportHeight,
        padding: computed(() => ({
          left: leftPad(),
          right: rightPad(),
          bottom: bottomPad(),
        })),
        initialOffset: untrack(props.store.initialScrollY),
        onEndReached: handleResultsEndReached,
        onController: props.onResultsListController,
        footer: (footerScope) =>
          ResultsFooter(footerScope, {
            store: props.store,
            appendFailure,
            onRetryAppend: () => triggerRetry('append'),
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
        renderItem: (rowScope, row) =>
          Grid(
            rowScope,
            {
              columns: () => pgcMetrics().columns,
              columnGap: () => pgcMetrics().columnGap,
              width: '100%',
              style: fixed({ flexShrink: 0 }),
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            For({
              each: () => row().items,
              key: (pgcItem) => pgcItem.seasonId || pgcItem.mediaKey || `p:${pgcItem.index}`,
              children: (itemScope, pgcItem) =>
                SearchPgcCard(itemScope, {
                  item: pgcItem,
                  viewportWidth: props.width,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onOpen: () => props.store.openResult(pgcItem().index),
                }),
            }),
          ),
      });
    };

    return Column(
      resScope,
      {
        width: props.width,
        grow: 1,
        shrink: 1,
        minHeight: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      // Fixed header block above the virtualized results viewport
      Column(
        resScope,
        {
          width: props.width,
          shrink: 0,
          padding: computed(() => ({
            left: leftPad(),
            right: rightPad(),
          })),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: props.store.directJump,
          children: (jumpScope, jump) =>
            Column(
              jumpScope,
              {
                width: '100%',
                align: 'center',
                padding: { top: 10 },
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Column(
                jumpScope,
                {
                  width: barWidth,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                DirectJumpCard(jumpScope, {
                  jump,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  onOpen: () => props.store.openDirectJump(),
                  onRetry: () => props.store.openDirectJump(),
                }),
              ),
            ),
        }),
        Row(
          resScope,
          {
            width: contentWidth,
            height: SEARCH_TABS_HEIGHT,
            align: 'center',
            justify: 'between',
            shrink: 0,
            style: fixed({
              margin: {
                top: t.LengthPercentageAuto.length(8),
                bottom: t.LengthPercentageAuto.length(8),
              },
            }),
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Tabs(resScope, {
            items: tabItems,
            activeId: props.store.activeTab,
            onSelect: (id) => props.store.selectTab(id),
            variant: 'underline',
            height: SEARCH_TABS_HEIGHT,
            width: tabsWidth,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
          }),
          Show({
            when: props.store.hasFilters,
            children: (btnScope) =>
              LimNode(
                {
                  style: () => ({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Row,
                    alignItems: t.AlignItems.Center,
                    justifyContent: t.JustifyContent.Center,
                    flexShrink: 0,
                    gap: { width: t.LengthPercentage.length(5) },
                    size: { height: t.Dimension.length(HIT_TARGET_MIN) },
                    minSize: { width: t.Dimension.length(filterButtonWidth()) },
                    padding: {
                      left: t.LengthPercentage.length(6),
                      right: t.LengthPercentage.length(6),
                    },
                  }),
                  visual: (): VisualSpec => {
                    const p = palette();
                    const hovered = !props.reduced() && filterToggleInteractive.hovered();
                    return {
                      hit: HitMode.Auto,
                      ...(hovered
                        ? {
                            underlay: [
                              {
                                op: 'shape',
                                paint: { color: color4f(p.hover), antiAlias: true },
                              },
                            ],
                          }
                        : {}),
                      ...(filterToggleInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
                    };
                  },
                  attach: filterToggleInteractive.attach,
                },
                Show({
                  when: () => contentWidth() >= 320,
                  children: (iconScope) =>
                    Icon(iconScope, {
                      name: fixed('sliders'),
                      size: fixed(16),
                      color: () => color4f(palette().ink),
                    }),
                }),
                Text(btnScope, {
                  text: () => (props.store.filtersOpen() ? '收起' : '筛选'),
                  fontSize: fixed(14),
                  fontWeight: () => (props.store.filtersOpen() ? 600 : 400),
                  color: () => color4f(palette().ink),
                  maxLines: fixed(1),
                }),
                Show({
                  when: () => props.store.hasActiveFilters() && !props.store.filtersOpen(),
                  children: (dotScope) =>
                    Badge(dotScope, {
                      dot: true,
                      tone: 'accent',
                      palette,
                    }),
                }),
              ),
          }),
        ),
        Show({
          when: props.store.filtersOpen,
          children: (panelScope) =>
            FilterPanelSection(panelScope, {
              store: props.store,
              viewportWidth: props.width,
              disclosure: filterDisclosure,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
            }),
        }),
        Show({
          when: refreshFailure,
          children: (refreshScope) =>
            Column(
              refreshScope,
              {
                width: contentWidth,
                padding: { bottom: 8 },
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              RetryState(refreshScope, {
                failure: refreshFailure,
                onRetry: () => triggerRetry('refresh'),
                busy: props.store.loading,
                width: contentWidth,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: false,
              }),
            ),
        }),
        Show({
          when: () => initialFailure() === null && props.store.issues().length > 0,
          children: (issuesScope) =>
            Column(
              issuesScope,
              {
                width: '100%',
                gap: 8,
                padding: { bottom: 8 },
                shrink: 0,
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              For({
                each: indexedIssues,
                key: (entry) => `res-issue:${entry.idx}:${entry.issue.label}`,
                children: (itemScope, entry) => IssueCard(itemScope, () => entry().issue, palette),
              }),
            ),
        }),
        // Constant-height status row across loading and loaded states to eliminate vertical jump.
        Show({
          when: props.store.showStatusRow,
          children: (statusScope) =>
            Row(
              statusScope,
              {
                width: contentWidth,
                height: SEARCH_STATUS_ROW_HEIGHT,
                align: 'center',
                padding: { left: 3, right: 3 },
                shrink: 0,
                style: fixed({
                  margin: { bottom: t.LengthPercentageAuto.length(8) },
                }),
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              Show({
                when: () => {
                  const s = props.store.statusText().trim();
                  return s.length > 0 ? s : null;
                },
                children: (textScope, statusStr) =>
                  Text(textScope, {
                    text: statusStr,
                    fontSize: fixed(12.5),
                    color: () => color4f(palette().muted),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                  }),
              }),
            ),
        }),
      ),
      // Virtualized result stream with 160ms tab content fade
      Column(
        resScope,
        {
          width: props.width,
          height: resultsViewportHeight,
          shrink: 0,
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(tabContentFadeSlot.active()
              ? { layer: { opacity: tabContentFadeSlot.handle } }
              : {}),
          }),
        },
        Show({
          when: resultsMode,
          keyed: true,
          children: (modeScope, modeAccessor) =>
            renderResultsList(modeScope, untrack(modeAccessor)),
        }),
      ),
    );
  };

  return Column(
    scope,
    {
      width: props.width,
      height: effectiveViewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
      }),
      visual: (): VisualSpec => {
        // Idle mode stays transparent so the host blurred backdrop (`plan.backdrop`) shows through;
        // results mode restores the opaque theme canvas background.
        if (props.store.idle()) {
          return { hit: HitMode.PassThroughSelf };
        }
        return {
          hit: HitMode.PassThroughSelf,
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(palette().bg) },
            },
          ],
        };
      },
    },
    // Top centered liquid-glass search bar
    Column(
      scope,
      {
        width: props.width,
        align: 'center',
        shrink: 0,
        padding: computed(() => ({
          top: idleTopPadding(),
          left: leftPad(),
          right: rightPad(),
        })),
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      SearchBarSection(scope, {
        store: props.store,
        barWidth,
        dark: props.dark,
        dpr,
        glassMode,
        palette,
        interactions: props.interactions,
        reduced: props.reduced,
        onTextInputController: props.onTextInputController,
      }),
    ),
    // Page content body with 160ms Slot<Matrix> + Slot<Scalar> entrance motion
    Column(
      scope,
      {
        width: props.width,
        grow: 1,
        shrink: 1,
        minHeight: 0,
        visual: fixed({
          hit: HitMode.PassThroughSelf,
          transform: entranceSlots.matrixSlot.handle,
          layer: { opacity: entranceSlots.opacitySlot.handle },
        }),
      },
      Show({
        when: props.store.idle,
        fallback: resultsBody,
        children: idleBody,
      }),
    ),
  );
}

function toSearchStoreInput(address: SearchPageAddress): SearchProjection {
  const projected = address.snapshot?.searchData;
  if (projected !== null && projected !== undefined) {
    return projected;
  }
  const params = address.params ?? {};
  const query = typeof params.query === 'string' ? params.query : '';
  const activeTab = normalizeSearchTab(params.tab);
  const idle = query.trim().length === 0;
  return {
    ...DEFAULT_SEARCH_PROJECTION,
    idle,
    discovery: idle,
    query,
    draft: query,
    activeTab,
    tabs: DEFAULT_SEARCH_TABS.map((tab) => ({ ...tab, active: tab.id === activeTab })),
    loading: address.snapshot?.pending ?? address.loading,
    hasMore: address.snapshot?.next === true,
    coarse: address.coarse === true,
  };
}

function readSearchFrame(address: SearchPageAddress): M3PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const margin = edgeMargin(address.w);
  const rail = address.w > NARROW_BREAKPOINT ? 60 + margin : 0;
  const left = margin + rail + (address.safeLeft ?? 0);
  const right = margin + (address.safeRight ?? 0);
  const width = Math.max(1, address.w - left - right);
  const y = address.top + margin;
  return {
    x: left,
    y,
    width,
    height: Math.max(1, address.h - y),
    top: address.top,
    bottom: address.bottom + address.mini,
  };
}

export function mountSearchPage(scope: Scope, ctx: SearchPageContext): MountedSearchPage {
  const initial = untrack(ctx.address);
  const store = createSearchStore(
    toSearchStoreInput(initial),
    emitUiIntent,
    normalizeLoadFailure(initial.loadFailure),
  );
  const node = SearchView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    dpr: () => ctx.address().dpr,
    glassMode: () => resolveGlassModeFromAddress(ctx.address()),
    frame: () => readSearchFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    loadFailure: store.loadFailure,
    onRetry: (phase) => store.retry(phase),
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: SearchPageAddress) {
      store.sync(toSearchStoreInput(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
