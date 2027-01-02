/**
 * Pure menu primitive (`Menu`) built over `Popover` and `ScrollView`.
 *
 * Aligns row geometry, width reservations (`Kind::width`), divider spacing, icon column
 * reservation (`'space'`), self-contained 40x22 toggle switch row, danger/selected/disabled
 * states, and keyboard focus navigation with `src/menu_ui.rs`.
 *
 * Strictly zero store/feature/layout/router imports.
 */

import {
  HitMode,
  taffy,
  type Color4f,
  type DrawOp,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  useInteractive,
  type InteractionRegistry,
  type LimTextHandle,
} from '@lim/signals-widgets';
import { observeNodeLayout } from '../native/layoutMeasure';
import type { ScrollControllerHandle } from '../native/scroll';
import { color4f, type ThemePalette } from '../theme/tokens';
import { clamp } from '../utils/collections';
import { Column, Row } from './Flex';
import { Icon } from './Icon';
import type { IconName } from './icons/lucide';
import {
  Popover,
  computePopoverPlacement,
  type PopoverAlign,
  type PopoverPlacement,
  type RectBox,
} from './Popover';
import { ScrollView } from './ScrollView';
import { Text } from './Text';

export type MenuKind =
  | 'video'
  | 'select'
  | 'cloud'
  | 'later'
  | 'history'
  | 'follow'
  | 'detail'
  | 'popover';

export type MenuKey =
  | 'Up'
  | 'Down'
  | 'Tab'
  | 'ShiftTab'
  | 'Home'
  | 'End'
  | 'Enter'
  | 'Space'
  | 'Escape';

export interface MenuItemSpec {
  readonly key: string | number;
  readonly label: string;
  readonly icon?: IconName | 'space' | '' | undefined;
  readonly group?: number | undefined;
  readonly danger?: boolean | undefined;
  readonly selected?: boolean | undefined;
  readonly highlight?: boolean | undefined;
  readonly enabled?: boolean | undefined;
  readonly toggle?: boolean | undefined;
  readonly subtitle?: string | undefined;
}

export interface MenuProps {
  readonly open: Accessor<boolean>;
  readonly presentationKey: Accessor<string | number>;
  readonly title?: Accessor<string | null> | undefined;
  readonly items: Accessor<readonly MenuItemSpec[]>;
  readonly anchor: Accessor<RectBox>;
  readonly viewport: Accessor<RectBox>;
  readonly viewportWidth: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly coarse: Accessor<boolean>;
  readonly kind?: Accessor<MenuKind> | undefined;
  readonly initialFocusIndex?: Accessor<number | null> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onSelect: (index: number) => void;
  readonly onDismiss: () => void;
  readonly nowMs?: (() => number) | undefined;
}

export interface MenuHandle {
  readonly node: LimChild;
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
  readonly focusedIndex: Accessor<number | null>;
  readonly handleKey: (key: MenuKey) => boolean;
}

interface FrozenMenuSnapshot {
  readonly title: string | null;
  readonly items: readonly MenuItemSpec[];
  readonly anchor: RectBox;
  readonly viewport: RectBox;
  readonly viewportWidth: number;
  readonly viewportHeight: number;
  readonly coarse: boolean;
  readonly kind: MenuKind;
  readonly initialFocusIndex: number | null;
}

interface LayoutRow {
  readonly rowKey: string;
  readonly index: number;
  readonly item: MenuItemSpec;
  readonly hasDivider: boolean;
  readonly gapBefore: number;
  readonly top: number;
  readonly height: number;
  readonly iconSize: number;
  readonly iconGap: number;
  readonly padX: number;
  readonly fontSize: number;
  readonly fontWeight: number;
  readonly lineHeight: number;
  readonly enabled: boolean;
}

interface MenuLayoutPlan {
  readonly kind: MenuKind;
  readonly title: string | null;
  readonly inset: number;
  readonly dividerMx: number;
  readonly dividerMy: number;
  readonly panelWidth: number;
  readonly innerWidth: number;
  readonly innerHeight: number;
  readonly totalHeight: number;
  readonly placement: PopoverPlacement;
  readonly rows: readonly LayoutRow[];
  readonly initialScrollY: number;
}

function dp(px: number): number {
  return Math.trunc(px * 64) / 64;
}

const EDGE = 8;
const PAD = dp(11.2);
const OPTION = dp(37.6);
const TOGGLE_PAD_X = dp(10.4);
const TOGGLE_ROW_HEIGHT = 44 + dp(8.8) * 2;
const DEFAULT_TOGGLE_SUBTITLE = '开启后不再同步新播放';

function kindInset(kind: MenuKind): number {
  return kind === 'detail' ? 1 + dp(4.8) : 5;
}

function kindGap(kind: MenuKind): number {
  switch (kind) {
    case 'video':
    case 'detail':
    case 'follow':
      return 2;
    case 'history':
      return dp(2.4);
    default:
      return 0;
  }
}

function kindDividerInsets(kind: MenuKind): readonly [number, number] {
  switch (kind) {
    case 'video':
      return [8, 4];
    case 'detail':
      return [dp(6.4), dp(3.2)];
    case 'history':
      return [dp(5.6), dp(3.2)];
    default:
      return [dp(5.6), 4];
  }
}

function kindMinHeight(kind: MenuKind, touch: boolean): number {
  if (touch && (kind === 'video' || kind === 'detail' || kind === 'select' || kind === 'follow')) {
    return 44;
  }
  if (kind === 'video' || kind === 'detail') {
    return 38;
  }
  return OPTION;
}

function iconMetrics(kind: MenuKind, icon: MenuItemSpec['icon']): readonly [number, number] {
  if (icon === undefined || icon === '') {
    return [0, 0];
  }
  switch (kind) {
    case 'video':
      return [16, 10];
    case 'detail':
      return [dp(15.2), dp(8.8)];
    case 'cloud':
    case 'later':
      return [dp(14.72), dp(8.8)];
    default:
      return [15, 8];
  }
}

interface LabelMetrics {
  readonly width: number;
  readonly height: number;
}

function kindWidth(kind: MenuKind, vw: number, anchor: RectBox, content: number): number {
  const natural = content + 2 * kindInset(kind);
  let width: number;
  switch (kind) {
    case 'video':
      width = clamp(natural, 212, 256);
      break;
    case 'select':
      width = Math.max(anchor.width, 144);
      break;
    case 'detail':
      width = Math.max(natural, 216);
      break;
    case 'cloud':
      width = Math.max(natural, 168);
      break;
    case 'history':
      width = 10 + Math.min(248, Math.max(0, vw - 32));
      break;
    case 'follow':
      width = Math.max(natural, 154);
      break;
    default:
      width = Math.max(natural, 152);
      break;
  }
  const maxWidth = Math.max(32, vw - 2 * EDGE);
  return Math.min(width, maxWidth);
}

function rowTypography(
  kind: MenuKind,
  item: MenuItemSpec,
): { readonly fontSize: number; readonly fontWeight: number; readonly lineHeight: number } {
  const hasIcon = item.icon !== undefined && item.icon !== '';
  let fontSize: number;
  let leading: number;
  if (kind === 'popover' && !hasIcon) {
    fontSize = 14;
    leading = 1.25;
  } else if (kind === 'cloud' || kind === 'later') {
    fontSize = 13;
    leading = 1.25;
  } else if (item.toggle === true) {
    fontSize = 13;
    leading = 1.3;
  } else {
    fontSize = 13;
    leading = 1.5;
  }

  let fontWeight: number;
  if (item.toggle === true) {
    fontWeight = 500;
  } else if (item.selected === true) {
    fontWeight = 600;
  } else if (kind === 'video') {
    fontWeight = 450;
  } else if (kind === 'detail') {
    fontWeight = 400;
  } else if (kind === 'select') {
    fontWeight = 550;
  } else {
    fontWeight = 500;
  }

  return {
    fontSize,
    fontWeight,
    lineHeight: fontSize * leading,
  };
}

function computeMenuLayout(
  snap: FrozenMenuSnapshot,
  labels: ReadonlyMap<number, LabelMetrics>,
): MenuLayoutPlan {
  const { kind, items, anchor, viewport, viewportWidth, viewportHeight, coarse } = snap;
  const title = snap.title !== null && snap.title.length > 0 ? snap.title : null;
  const touch = viewportWidth <= 600 || coarse;
  const inset = kindInset(kind);
  const gap = kindGap(kind);
  const [dividerMx, dividerMy] = kindDividerInsets(kind);
  const padX = kind === 'detail' ? 12 : PAD;
  const headerH = title !== null ? OPTION + 1 : 0;

  let contentWidth = 0;
  if (kind !== 'select' && kind !== 'history') {
    for (let i = 0; i < items.length; i++) {
      const item = items[i]!;
      const [iconSize, iconGap] = iconMetrics(kind, item.icon);
      const textW = labels.get(i)?.width ?? 0;
      const rowIntrinsic =
        item.toggle === true
          ? TOGGLE_PAD_X * 2 + 52 + textW
          : padX + iconSize + iconGap + textW + padX;
      if (rowIntrinsic > contentWidth) {
        contentWidth = rowIntrinsic;
      }
    }
  }
  if (title !== null) {
    const titleW = (labels.get(-1)?.width ?? 0) + 2 * PAD;
    if (titleW > contentWidth) {
      contentWidth = titleW;
    }
  }

  const panelWidth = kindWidth(kind, viewportWidth, anchor, contentWidth);
  const innerWidth = Math.max(1, panelWidth - 2 * inset);

  const rows: LayoutRow[] = [];
  const seenKeys = new Map<string, number>();
  let y = headerH;
  let prevGroup: number | null = null;
  const minH = kindMinHeight(kind, touch);

  for (let i = 0; i < items.length; i++) {
    const item = items[i]!;
    const group = item.group ?? 0;
    let hasDivider = false;
    let gapBefore = 0;
    if (prevGroup !== null) {
      if (prevGroup !== group) {
        hasDivider = true;
        y += gap + 1 + dividerMy * 2 + gap;
      } else {
        gapBefore = gap;
        y += gap;
      }
    }
    prevGroup = group;

    const [iconSize, iconGap] = iconMetrics(kind, item.icon);
    const typo = rowTypography(kind, item);
    let height: number;
    if (item.toggle === true) {
      height = TOGGLE_ROW_HEIGHT;
    } else if (kind === 'select') {
      height = Math.max(minH, (labels.get(i)?.height ?? typo.lineHeight) + dp(7.2) * 2);
    } else {
      height = minH;
    }

    const baseKey = `${typeof item.key}:${String(item.key)}`;
    const dup = seenKeys.get(baseKey) ?? 0;
    seenKeys.set(baseKey, dup + 1);
    const rowKey = dup === 0 ? baseKey : `${baseKey}#${dup}`;

    rows.push({
      rowKey,
      index: i,
      item,
      hasDivider,
      gapBefore,
      top: y,
      height,
      iconSize,
      iconGap,
      padX,
      fontSize: typo.fontSize,
      fontWeight: typo.fontWeight,
      lineHeight: typo.lineHeight,
      enabled: item.enabled !== false,
    });
    y += height;
  }

  const totalHeight = y;
  const align: PopoverAlign = kind === 'select' ? 'start' : kind === 'popover' ? 'auto' : 'end';
  const placement = computePopoverPlacement({
    anchor,
    viewport,
    viewportHeight,
    panelWidth,
    panelHeight: totalHeight + 2 * inset,
    align,
    detailRules: kind === 'detail',
    selectRules: kind === 'select' ? { itemCount: items.length } : null,
  });
  const innerHeight = Math.max(0, placement.panel.height - 2 * inset);

  let initialScrollY = 0;
  if (
    snap.initialFocusIndex !== null &&
    snap.initialFocusIndex >= 0 &&
    snap.initialFocusIndex < rows.length
  ) {
    const focusRow = rows[snap.initialFocusIndex]!;
    initialScrollY = Math.min(
      focusRow.top,
      Math.max(0, focusRow.top + focusRow.height - innerHeight),
    );
  }

  return {
    kind,
    title,
    inset,
    dividerMx,
    dividerMy,
    panelWidth,
    innerWidth,
    innerHeight,
    totalHeight,
    placement,
    rows,
    initialScrollY,
  };
}

function resolveRowColors(
  kind: MenuKind,
  item: MenuItemSpec,
  palette: ThemePalette,
): { readonly textColor: Color4f; readonly glyphColor: Color4f } {
  const selected = item.selected === true;
  const enabled = item.enabled !== false;
  let alpha = 1;
  if (!enabled) {
    if (kind === 'select') {
      alpha = 115 / 255;
    } else if (kind === 'follow') {
      alpha = selected ? 1 : 140 / 255;
    } else {
      alpha = 107 / 255;
    }
  }

  let inkHex: string;
  if (item.danger === true) {
    inkHex = palette.danger;
  } else if (kind === 'detail' && selected) {
    inkHex = palette.dark ? palette.accent : '#bd335d';
  } else if ((kind === 'follow' || kind === 'detail') && !selected) {
    inkHex = palette.secondary;
  } else {
    inkHex = palette.ink;
  }

  let glyphHex: string;
  if (kind === 'video' && !selected && item.danger !== true) {
    glyphHex = palette.muted;
  } else if (kind === 'detail' && selected) {
    glyphHex = palette.accent;
  } else if (kind === 'detail') {
    glyphHex = palette.muted;
  } else {
    glyphHex = inkHex;
  }

  return {
    textColor: color4f(inkHex, alpha),
    glyphColor: color4f(glyphHex, alpha),
  };
}

export function Menu(scope: Scope, props: MenuProps): MenuHandle {
  const t = taffy();

  const readSnapshot = (): FrozenMenuSnapshot => ({
    title: props.title?.() ?? null,
    items: props.items(),
    anchor: props.anchor(),
    viewport: props.viewport(),
    viewportWidth: props.viewportWidth(),
    viewportHeight: props.viewportHeight(),
    coarse: props.coarse(),
    kind: props.kind?.() ?? 'popover',
    initialFocusIndex: props.initialFocusIndex?.() ?? null,
  });

  const labels = new Map<number, LabelMetrics>();
  const revision = signal(0);
  const frozenSnapshot = signal<FrozenMenuSnapshot>(untrack(readSnapshot));
  const focusedIndex = signal<number | null>(null);
  let activeScrollCtrl: ScrollControllerHandle | null = null;

  const resolveInitialFocus = (snap: FrozenMenuSnapshot): number | null => {
    const idx = snap.initialFocusIndex;
    if (idx !== null && idx >= 0 && idx < snap.items.length && snap.items[idx]!.enabled !== false) {
      return idx;
    }
    return null;
  };

  // Initialize focus if starting open.
  untrack(() => {
    if (props.open()) {
      focusedIndex(resolveInitialFocus(frozenSnapshot()));
    }
  });

  // Update frozen snapshot strictly while open; freeze during closing exit animation.
  watch(
    scope,
    () =>
      [
        props.open(),
        props.presentationKey(),
        props.title?.() ?? null,
        props.items(),
        props.anchor(),
        props.viewport(),
        props.viewportWidth(),
        props.viewportHeight(),
        props.coarse(),
        props.kind?.() ?? 'popover',
        props.initialFocusIndex?.() ?? null,
      ] as const,
    ([isOpen], prev) => {
      if (!isOpen) return;
      const snap = readSnapshot();
      frozenSnapshot(snap);
      const wasOpen = prev?.[0] === true;
      const keyChanged = prev !== undefined && !Object.is(prev[1], props.presentationKey());
      if (!wasOpen || keyChanged) {
        labels.clear();
        focusedIndex(resolveInitialFocus(snap));
      } else {
        // Keep current focus valid if items mutated asynchronously.
        const cur = untrack(focusedIndex);
        if (
          cur !== null &&
          (cur < 0 || cur >= snap.items.length || snap.items[cur]!.enabled === false)
        ) {
          focusedIndex(resolveInitialFocus(snap));
        }
      }
    },
    { equals: shallowArrayEqual },
  );

  const measureLabel = (owner: Scope, index: Accessor<number>) => (ref: LimTextHandle) => {
    const stop = observeNodeLayout(ref.node, () => {
      if (!untrack(props.open)) return;
      const metrics = ref.measureMetrics();
      if (
        !metrics ||
        !Number.isFinite(metrics.maxIntrinsicWidth) ||
        !Number.isFinite(metrics.height)
      )
        return;
      const key = untrack(index);
      const width = Math.ceil(metrics.maxIntrinsicWidth);
      const height = metrics.height;
      const old = labels.get(key);
      if (old?.width === width && old.height === height) return;
      labels.set(key, { width, height });
      revision(untrack(revision) + 1);
    });
    owner.onCleanup(stop);
  };
  const layoutPlan = computed<MenuLayoutPlan>(() => {
    revision();
    return computeMenuLayout(frozenSnapshot(), labels);
  });

  const popover = Popover(scope, {
    open: props.open,
    presentationKey: props.presentationKey,
    placement: () => layoutPlan().placement,
    palette: props.palette,
    reduced: props.reduced,
    interactions: props.interactions,
    viewportWidth: props.viewportWidth,
    viewportHeight: props.viewportHeight,
    onDismiss: props.onDismiss,
    ...(props.nowMs !== undefined ? { nowMs: props.nowMs } : {}),
    children: (popoverScope) => {
      popoverScope.onCleanup(() => {
        activeScrollCtrl = null;
      });

      const titleText = computed(() => layoutPlan().title);

      return LimNode(
        {
          style: () => {
            const plan = layoutPlan();
            return {
              display: t.Display.Flex,
              flexDirection: t.FlexDirection.Column,
              padding: {
                left: t.LengthPercentage.length(plan.inset),
                right: t.LengthPercentage.length(plan.inset),
                top: t.LengthPercentage.length(plan.inset),
                bottom: t.LengthPercentage.length(plan.inset),
              },
              size: {
                width: t.Dimension.length(plan.panelWidth),
                height: t.Dimension.length(plan.placement.panel.height),
              },
            };
          },
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        ScrollView(
          popoverScope,
          {
            axes: 'vertical',
            width: () => layoutPlan().innerWidth,
            height: () => layoutPlan().innerHeight,
            initialOffset: [0, untrack(() => layoutPlan().initialScrollY)],
            onScrollController: (ctrl) => {
              activeScrollCtrl = ctrl;
            },
          },
          Show({
            when: titleText,
            children: (titleScope, labelAcc) =>
              Column(
                titleScope,
                { width: '100%', shrink: 0 },
                Row(
                  titleScope,
                  {
                    width: '100%',
                    height: OPTION,
                    align: 'center',
                    padding: { left: PAD, right: PAD },
                    shrink: 0,
                  },
                  Text(titleScope, {
                    text: labelAcc,
                    onParagraphReady: measureLabel(titleScope, () => -1),
                    fontSize: fixed(13),
                    fontWeight: fixed(600),
                    lineHeight: fixed(13 * 1.5),
                    color: () => color4f(props.palette().ink),
                    maxLines: fixed(1),
                    style: fixed({
                      flexGrow: 1,
                      flexShrink: 1,
                      minSize: { width: t.Dimension.length(0) },
                    }),
                  }),
                ),
                LimNode({
                  style: fixed({
                    flexShrink: 0,
                    size: {
                      width: t.Dimension.percent(1),
                      height: t.Dimension.length(1),
                    },
                    padding: {
                      left: t.LengthPercentage.length(8),
                      right: t.LengthPercentage.length(8),
                    },
                  }),
                  visual: () => ({
                    hit: HitMode.IgnoreSubtree,
                    content: [
                      {
                        op: 'shape',
                        paint: { color: color4f(props.palette().line) },
                      },
                    ],
                  }),
                }),
              ),
          }),
          For({
            each: () => layoutPlan().rows,
            key: (row) => row.rowKey,
            children: (rowScope, rowAcc) => {
              const interactive = useInteractive(rowScope, props.interactions, {
                onClick: () => {
                  const row = untrack(rowAcc);
                  if (!popover.isClosing() && row.enabled) {
                    props.onSelect(row.index);
                  }
                },
                trackPress: true,
                trackHover: true,
                pressInScroll: true,
                a11y: () => {
                  const row = rowAcc();
                  return {
                    role: row.item.toggle === true ? A11yRole.Switch : A11yRole.Button,
                    label: row.item.label,
                    ...(row.item.toggle === true ? { toggled: row.item.selected === true } : {}),
                    ...(row.item.selected === true ? { selected: true } : {}),
                    disabled: !row.enabled,
                  };
                },
              });

              const rowVisual = (): VisualSpec => {
                const row = rowAcc();
                const plan = layoutPlan();
                const palette = props.palette();
                const isFocused = row.enabled && focusedIndex() === row.index;
                const isHovered = row.enabled && interactive.hovered();
                const lit = isFocused || isHovered;
                const w = plan.innerWidth;
                const h = row.height;
                const underlay: DrawOp[] = [];
                const overlay: DrawOp[] = [];

                if (row.item.toggle !== true) {
                  const showHighlight =
                    row.item.highlight === true ||
                    (row.item.highlight === undefined &&
                      row.item.selected === true &&
                      (plan.kind === 'select' || plan.kind === 'popover' || plan.kind === 'later'));
                  if (showHighlight) {
                    underlay.push({
                      op: 'shape',
                      paint: { color: color4f(palette.soft), antiAlias: true },
                    });
                  }
                  if (lit) {
                    const bg =
                      row.item.danger === true
                        ? color4f(palette.danger, palette.dark ? 33 / 255 : 23 / 255)
                        : color4f(palette.hover);
                    underlay.push({
                      op: 'shape',
                      paint: { color: bg, antiAlias: true },
                    });
                  }
                  if (isFocused && w > 1.5 && h > 1.5) {
                    overlay.push({
                      op: 'shape',
                      geometry: {
                        kind: 'RRect',
                        rect: { x: 0.75, y: 0.75, width: w - 1.5, height: h - 1.5 },
                        radius: 7.25,
                      },
                      paint: {
                        style: 'Stroke',
                        strokeWidth: 1.5,
                        color: color4f(palette.dark ? '#b8b8b8' : '#475061'),
                        antiAlias: true,
                      },
                    });
                  }
                } else if (isFocused && w > 1.5 && h > 1.5) {
                  overlay.push({
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0.75, y: 0.75, width: w - 1.5, height: h - 1.5 },
                      radius: 7.25,
                    },
                    paint: {
                      style: 'Stroke',
                      strokeWidth: 1.5,
                      color: color4f(palette.dark ? '#b8b8b8' : '#475061'),
                      antiAlias: true,
                    },
                  });
                }

                return {
                  shape:
                    w > 0 && h > 0
                      ? { kind: 'RRect', rect: { x: 0, y: 0, width: w, height: h }, radius: 8 }
                      : { kind: 'SelfBox' },
                  hit: row.enabled ? HitMode.Auto : HitMode.IgnoreSubtree,
                  ...(underlay.length > 0 ? { underlay } : {}),
                  ...(overlay.length > 0 ? { overlay } : {}),
                };
              };

              const colorsAcc = computed(() => {
                const row = rowAcc();
                return resolveRowColors(layoutPlan().kind, row.item, props.palette());
              });

              const rowStyle = (): TaffyStyle => {
                const row = rowAcc();
                const isToggle = row.item.toggle === true;
                const padH = isToggle ? TOGGLE_PAD_X : row.padX;
                return {
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Row,
                  alignItems: t.AlignItems.Center,
                  flexShrink: 0,
                  size: {
                    width: t.Dimension.percent(1),
                    height: t.Dimension.length(row.height),
                  },
                  padding: {
                    left: t.LengthPercentage.length(padH),
                    right: t.LengthPercentage.length(padH),
                  },
                  ...(row.gapBefore > 0
                    ? { margin: { top: t.LengthPercentageAuto.length(row.gapBefore) } }
                    : {}),
                };
              };

              const toggleSwitchVisual = (): VisualSpec => {
                const palette = props.palette();
                const row = rowAcc();
                const active = row.item.selected === true;
                const alpha = row.enabled ? 1 : 107 / 255;
                const underlay: DrawOp[] = [
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0, y: 0, width: 40, height: 22 },
                      radius: 11,
                    },
                    paint: {
                      color: color4f(active ? palette.cta : palette.soft, alpha),
                      antiAlias: true,
                    },
                  },
                ];
                if (!active) {
                  underlay.push({
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0.5, y: 0.5, width: 39, height: 21 },
                      radius: 10.5,
                    },
                    paint: {
                      style: 'Stroke',
                      strokeWidth: 1,
                      color: color4f(palette.strong, alpha),
                      antiAlias: true,
                    },
                  });
                }
                const knobX = active ? 21 : 3;
                const content: DrawOp[] = [
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: knobX, y: 3, width: 16, height: 16 },
                      radius: 8,
                    },
                    paint: {
                      color: color4f(active ? palette.onCta : palette.muted, alpha),
                      antiAlias: true,
                    },
                  },
                ];
                return {
                  hit: HitMode.IgnoreSubtree,
                  underlay,
                  content,
                };
              };

              return Column(
                rowScope,
                { width: '100%', shrink: 0 },
                Show({
                  when: () => rowAcc().hasDivider,
                  children: () =>
                    LimNode({
                      style: () => {
                        const plan = layoutPlan();
                        const topBottomGap = kindGap(plan.kind);
                        return {
                          flexShrink: 0,
                          size: {
                            width: t.Dimension.length(
                              Math.max(0, plan.innerWidth - plan.dividerMx * 2),
                            ),
                            height: t.Dimension.length(1),
                          },
                          margin: {
                            left: t.LengthPercentageAuto.length(plan.dividerMx),
                            right: t.LengthPercentageAuto.length(plan.dividerMx),
                            top: t.LengthPercentageAuto.length(topBottomGap + plan.dividerMy),
                            bottom: t.LengthPercentageAuto.length(topBottomGap + plan.dividerMy),
                          },
                        };
                      },
                      visual: () => ({
                        hit: HitMode.IgnoreSubtree,
                        content: [
                          {
                            op: 'shape',
                            paint: { color: color4f(props.palette().line) },
                          },
                        ],
                      }),
                    }),
                }),
                LimNode(
                  {
                    style: rowStyle,
                    visual: rowVisual,
                    attach: interactive.attach,
                  },
                  Show({
                    when: () => rowAcc().item.toggle === true,
                    children: (toggleScope) =>
                      Row(
                        toggleScope,
                        {
                          width: '100%',
                          align: 'center',
                          gap: 12,
                          visual: fixed({ hit: HitMode.IgnoreSubtree }),
                        },
                        Column(
                          toggleScope,
                          {
                            grow: 1,
                            shrink: 1,
                            minWidth: 0,
                            gap: 2,
                            visual: fixed({ hit: HitMode.IgnoreSubtree }),
                          },
                          Text(toggleScope, {
                            onParagraphReady: measureLabel(toggleScope, () => rowAcc().index),
                            text: () => rowAcc().item.label,
                            fontSize: fixed(13),
                            fontWeight: fixed(500),
                            lineHeight: fixed(13 * 1.3),
                            color: () => colorsAcc().textColor,
                            maxLines: fixed(1),
                          }),
                          Text(toggleScope, {
                            text: () => rowAcc().item.subtitle ?? DEFAULT_TOGGLE_SUBTITLE,
                            fontSize: fixed(11),
                            fontWeight: fixed(400),
                            lineHeight: fixed(11 * 1.35),
                            color: () => color4f(props.palette().tertiary),
                            maxLines: fixed(1),
                          }),
                        ),
                        LimNode({
                          style: fixed({
                            flexShrink: 0,
                            size: {
                              width: t.Dimension.length(40),
                              height: t.Dimension.length(22),
                            },
                          }),
                          visual: toggleSwitchVisual,
                        }),
                      ),
                    fallback: (normalScope) =>
                      Row(
                        normalScope,
                        {
                          width: '100%',
                          align: 'center',
                          visual: fixed({ hit: HitMode.IgnoreSubtree }),
                        },
                        Show({
                          when: () => rowAcc().iconSize > 0,
                          children: (_iconSlotScope) =>
                            LimNode(
                              {
                                style: () => {
                                  const r = rowAcc();
                                  return {
                                    flexShrink: 0,
                                    size: {
                                      width: t.Dimension.length(r.iconSize),
                                      height: t.Dimension.length(r.iconSize),
                                    },
                                    margin: {
                                      right: t.LengthPercentageAuto.length(r.iconGap),
                                    },
                                  };
                                },
                                visual: fixed({ hit: HitMode.IgnoreSubtree }),
                              },
                              Show({
                                when: () => {
                                  const ic = rowAcc().item.icon;
                                  return ic !== undefined && ic !== '' && ic !== 'space'
                                    ? ic
                                    : null;
                                },
                                children: (glyphScope, iconNameAcc) =>
                                  Icon(glyphScope, {
                                    name: iconNameAcc,
                                    size: () => rowAcc().iconSize,
                                    color: () => colorsAcc().glyphColor,
                                  }),
                              }),
                            ),
                        }),
                        Text(normalScope, {
                          onParagraphReady: measureLabel(normalScope, () => rowAcc().index),
                          text: () => rowAcc().item.label,
                          fontSize: () => rowAcc().fontSize,
                          fontWeight: () => rowAcc().fontWeight,
                          lineHeight: () => rowAcc().lineHeight,
                          color: () => colorsAcc().textColor,
                          maxLines: () => (layoutPlan().kind === 'select' ? undefined : 1),
                          style: fixed({
                            flexGrow: 1,
                            flexShrink: 1,
                            minSize: { width: t.Dimension.length(0) },
                          }),
                        }),
                      ),
                  }),
                ),
              );
            },
          }),
        ),
      );
    },
  });

  const scrollFocusedIntoView = (index: number | null): void => {
    if (index === null || activeScrollCtrl === null) return;
    const plan = untrack(layoutPlan);
    const row = plan.rows[index];
    if (!row) return;
    const [, curY] = activeScrollCtrl.offset();
    const viewH = plan.innerHeight;
    if (viewH <= 0) return;
    if (row.top < curY) {
      activeScrollCtrl.scrollTo([0, row.top]);
    } else if (row.top + row.height > curY + viewH) {
      activeScrollCtrl.scrollTo([0, Math.max(0, row.top + row.height - viewH)]);
    }
  };

  watch(scope, revision, () => {
    if (untrack(props.open)) scrollFocusedIntoView(untrack(focusedIndex));
  });

  const handleKey = (key: MenuKey): boolean => {
    if (!untrack(props.open) || popover.isClosing()) {
      return false;
    }

    if (key === 'Escape') {
      props.onDismiss();
      return true;
    }

    const plan = untrack(layoutPlan);
    const enabledIndices: number[] = [];
    for (let i = 0; i < plan.rows.length; i++) {
      if (plan.rows[i]!.enabled) {
        enabledIndices.push(i);
      }
    }

    if (key === 'Enter' || key === 'Space') {
      const cur = untrack(focusedIndex);
      if (cur !== null && cur >= 0 && cur < plan.rows.length && plan.rows[cur]!.enabled) {
        props.onSelect(cur);
        return true;
      }
      return false;
    }

    if (enabledIndices.length === 0) {
      focusedIndex(null);
      return true;
    }

    const cur = untrack(focusedIndex);
    const pos = cur !== null ? enabledIndices.indexOf(cur) : -1;
    let nextIdx: number;

    switch (key) {
      case 'Down':
      case 'Tab':
        nextIdx = pos < 0 ? enabledIndices[0]! : enabledIndices[(pos + 1) % enabledIndices.length]!;
        break;
      case 'Up':
      case 'ShiftTab':
        nextIdx =
          pos < 0
            ? enabledIndices[enabledIndices.length - 1]!
            : enabledIndices[(pos - 1 + enabledIndices.length) % enabledIndices.length]!;
        break;
      case 'Home':
        nextIdx = enabledIndices[0]!;
        break;
      case 'End':
        nextIdx = enabledIndices[enabledIndices.length - 1]!;
        break;
    }

    focusedIndex(nextIdx);
    scrollFocusedIntoView(nextIdx);
    return true;
  };

  watch(
    scope,
    () => [props.open(), popover.isClosing()] as const,
    ([isOpen, closing]) => {
      if (!isOpen && !closing) {
        focusedIndex(null);
      }
    },
    { equals: shallowArrayEqual },
  );

  return {
    node: popover.node,
    active: popover.active,
    isClosing: popover.isClosing,
    focusedIndex,
    handleKey,
  };
}
