/**
 * Shell connector for the global context/select/popover menu (`GlobalMenu`).
 *
 * Projects host `SanitizedMenuItem[]` through `controlsEvent({ type: 'menu', ... })` using
 * the interned vocabulary (`controlsEvent({ type: 'vocabulary' })`), maps menu icons onto
 * `lucide.ts` (`'next' -> 'queue-next'`), freezes the last projected menu during the 160 ms
 * exit animation, and emits typed `UiIntent`s on selection and dismissal.
 */

import { computed, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import type { InteractionRegistry } from '@lim/signals-widgets';
import { ICON_NAMES, type IconName } from '../components/icons/lucide';
import { Menu, type MenuItemSpec, type MenuKey, type MenuKind } from '../components/Menu';
import type { RectBox } from '../components/Popover';
import { controlsEvent, type Option } from '../features/playback/controls';
import { emitUiIntent } from '../native/uiIntents';
import { resolvePalette } from '../theme/tokens';

export interface SanitizedMenuItem {
  readonly index: number;
  readonly label: string;
  readonly active: boolean;
  readonly action: string;
  readonly folder: boolean;
  readonly weekly: boolean;
  readonly localSort: boolean;
  readonly watchSection: boolean;
}

export interface GlobalMenuState {
  readonly id: number;
  readonly items: readonly SanitizedMenuItem[];
  readonly anchor: readonly [number, number, number, number];
  readonly nestedTitle?: string | null | undefined;
  readonly viewport: readonly [number, number, number, number];
  readonly coarse: boolean;
}

export interface GlobalMenuHandle {
  readonly node: LimChild;
  readonly sample: (nowMs: number) => boolean;
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
  readonly handleKey: (key: MenuKey) => boolean;
}

interface ProjectedMenuState {
  readonly id: number;
  readonly kind: MenuKind;
  readonly title: string | null;
  readonly items: readonly MenuItemSpec[];
  readonly rawIndices: readonly number[];
  readonly initialFocusIndex: number | null;
  readonly anchor: RectBox;
  readonly viewport: RectBox;
  readonly coarse: boolean;
}

const VALID_ICON_SET = new Set<string>(ICON_NAMES);
const VOCABULARY = controlsEvent({ type: 'vocabulary' });
const EXACT_VOCABULARY = new Set<string>(VOCABULARY.exact);
const PREFIX_VOCABULARY = VOCABULARY.prefixes;

const EMPTY_RECT: RectBox = { x: 0, y: 0, width: 0, height: 0 };
const EMPTY_PROJECTION: ProjectedMenuState = {
  id: 0,
  kind: 'popover',
  title: null,
  items: [],
  rawIndices: [],
  initialFocusIndex: null,
  anchor: EMPTY_RECT,
  viewport: EMPTY_RECT,
  coarse: false,
};

function internLabel(raw: string): string {
  if (EXACT_VOCABULARY.has(raw)) {
    return raw;
  }
  for (let i = 0; i < PREFIX_VOCABULARY.length; i++) {
    const prefix = PREFIX_VOCABULARY[i]!;
    if (raw.startsWith(prefix)) {
      return prefix;
    }
  }
  return '';
}

function mapMenuIcon(rawIcon: string): IconName | 'space' | '' {
  if (rawIcon === '' || rawIcon === 'space') {
    return rawIcon;
  }
  if (rawIcon === 'next') {
    return 'queue-next';
  }
  return VALID_ICON_SET.has(rawIcon) ? (rawIcon as IconName) : '';
}

function tupleToRect(tuple: readonly [number, number, number, number]): RectBox {
  return {
    x: tuple[0],
    y: tuple[1],
    width: Math.max(0, tuple[2]),
    height: Math.max(0, tuple[3]),
  };
}

function toMenuKind(raw: string): MenuKind {
  switch (raw) {
    case 'video':
    case 'select':
    case 'cloud':
    case 'later':
    case 'history':
    case 'follow':
    case 'detail':
    case 'popover':
      return raw;
    default:
      return 'popover';
  }
}

function projectGlobalMenu(state: GlobalMenuState): ProjectedMenuState {
  const options: Option[] = state.items.map((item) => ({
    action: item.action,
    active: item.active,
    label: internLabel(item.label),
    folder: item.folder,
    weekly: item.weekly,
    localSort: item.localSort,
    watchSection: item.watchSection,
  }));

  const plan = controlsEvent({
    type: 'menu',
    options,
    multiple: state.items.length > 1,
  });

  const rawTitle = plan.heading ? (state.items[0]?.label ?? null) : (state.nestedTitle ?? null);
  const title = rawTitle !== null && rawTitle.length > 0 ? rawTitle : null;

  const startIndex = plan.heading ? 1 : 0;
  const entries: {
    readonly rawIndex: number;
    readonly order: number;
    readonly isInitial: boolean;
    readonly spec: MenuItemSpec;
  }[] = [];

  for (let i = startIndex; i < state.items.length; i++) {
    const item = state.items[i]!;
    const style = plan.rows[i]!;
    const label = style.alias ?? item.label;
    const icon = mapMenuIcon(style.icon);
    entries.push({
      rawIndex: item.index,
      order: style.order,
      isInitial: plan.focus !== null && plan.focus === i,
      spec: {
        key: item.index,
        label,
        icon,
        group: style.group,
        danger: style.danger,
        selected: style.selected,
        highlight: style.highlight,
        enabled: style.enabled,
        toggle: style.toggle,
        ...(style.toggle ? { subtitle: '开启后不再同步新播放' } : {}),
      },
    });
  }

  entries.sort((a, b) => a.order - b.order);

  const items: MenuItemSpec[] = [];
  const rawIndices: number[] = [];
  let initialFocusIndex: number | null = null;
  for (let i = 0; i < entries.length; i++) {
    const entry = entries[i]!;
    items.push(entry.spec);
    rawIndices.push(entry.rawIndex);
    if (entry.isInitial && initialFocusIndex === null) {
      initialFocusIndex = i;
    }
  }

  return {
    id: state.id,
    kind: toMenuKind(plan.kind),
    title,
    items,
    rawIndices,
    initialFocusIndex,
    anchor: tupleToRect(state.anchor),
    viewport: tupleToRect(state.viewport),
    coarse: state.coarse,
  };
}

export function GlobalMenu(
  scope: Scope,
  props: {
    readonly state: Accessor<GlobalMenuState | null>;
    readonly width: Accessor<number>;
    readonly height: Accessor<number>;
    readonly dark: Accessor<boolean>;
    readonly reduced: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly nowMs: () => number;
  },
): GlobalMenuHandle {
  const palette = computed(() => resolvePalette(props.dark()));
  const open = computed(() => {
    const st = props.state();
    return st !== null && st.items.length > 0;
  });

  // Freeze the last valid menu projection while state is null so exit animation keeps full content.
  const projected = computed<ProjectedMenuState>((prev) => {
    const st = props.state();
    if (st === null || st.items.length === 0) {
      return prev ?? EMPTY_PROJECTION;
    }
    return projectGlobalMenu(st);
  });

  const menu = Menu(scope, {
    open,
    presentationKey: () => projected().id,
    title: () => projected().title,
    items: () => projected().items,
    anchor: () => projected().anchor,
    viewport: () => projected().viewport,
    viewportWidth: props.width,
    viewportHeight: props.height,
    coarse: () => projected().coarse,
    kind: () => projected().kind,
    initialFocusIndex: () => projected().initialFocusIndex,
    palette,
    reduced: props.reduced,
    interactions: props.interactions,
    nowMs: props.nowMs,
    onSelect: (displayIndex) => {
      const rawIndex = projected().rawIndices[displayIndex];
      if (rawIndex !== undefined) {
        emitUiIntent({ kind: 'menuSelect', index: rawIndex });
      }
    },
    onDismiss: () => {
      emitUiIntent({ kind: 'run', command: 'ui.dismiss' });
    },
  });

  return {
    node: menu.node,
    sample: menu.sample,
    active: menu.active,
    isClosing: menu.isClosing,
    handleKey: menu.handleKey,
  };
}
