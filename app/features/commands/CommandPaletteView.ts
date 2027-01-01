/**
 * Pure TS Signals Command Palette (`CommandPaletteView`) replacing legacy modal command menu.
 *
 * Directly reuses `keyboardEvent({ op: 'palette', ... })` from `./keyboard`, mounts an
 * auto-focused `<TextInput>`, exposes `CommandPaletteController`, and strictly keeps
 * Left/Right/Backspace/Delete/SelectAll/Home/End & IME on `<TextInput>`.
 */

import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import {
  For,
  Show,
  batch,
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
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Divider } from '../../components/Divider';
import { Column, Row } from '../../components/Flex';
import { ModalSheet } from '../../components/ModalSheet';
import { ScrollView } from '../../components/ScrollView';
import { Text } from '../../components/Text';
import { TextInput, type TextInputInstance } from '../../components/TextInput';
import type { CommandPaletteHostFacts } from '../../contracts/player';
import type { ScrollControllerHandle } from '../../native/scroll';
import {
  emitUiIntent,
  type PaletteActionIntent,
  type UiIntentParams,
} from '../../native/uiIntents';
import type { Dest } from '../../router/routes';
import { HIT_TARGET_MIN, RADIUS, color4f, type ThemePalette } from '../../theme/tokens';
import { keyboardEvent } from './keyboard';

export type PaletteGroupLabel = '直达' | '页面与帮助' | '播放控制' | '外观设置' | '搜索';

export interface ResolvedPaletteItem {
  readonly id: string;
  readonly label: string;
  readonly group: PaletteGroupLabel;
  readonly shortcutHint: string;
  readonly showGroupHeader: boolean;
  readonly topOffset: number;
  readonly intent: PaletteActionIntent;
}

export interface CommandPaletteController {
  readonly query: Accessor<string>;
  readonly selectedIndex: Accessor<number>;
  readonly items: Accessor<readonly ResolvedPaletteItem[]>;
  readonly focused: Accessor<boolean>;
  readonly textInput: () => TextInputInstance | null;
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
  focusInput(): void;
  setQuery(next: string): void;
  moveSelection(delta: -1 | 1): boolean;
  executeSelected(): boolean;
  executeAt(index: number): boolean;
  handleKey(key: string): boolean;
  close(): void;
}

export interface CommandPaletteViewProps {
  readonly open: Accessor<boolean>;
  readonly facts: Accessor<CommandPaletteHostFacts>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly viewportWidth: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly onClose: () => void;
  readonly onAction?: ((intent: PaletteActionIntent) => void) | undefined;
  readonly onOpenHelp?: (() => void) | undefined;
  readonly onController?: ((ctrl: CommandPaletteController) => void) | undefined;
  readonly zIndex?: number | undefined;
}

interface RawPaletteCommand {
  readonly label: string;
  readonly terms?: string | undefined;
  readonly run?: string | undefined;
  readonly route?: string | undefined;
  readonly params?: unknown;
  readonly special?: 'Jump' | 'Help' | 'Literal' | undefined;
}

type AllowedPaletteCommand = Extract<
  PaletteActionIntent,
  { readonly op: 'executeCommand' }
>['command'];

const ALLOWED_COMMANDS = new Set<string>([
  'player.toggle',
  'player.next',
  'player.audioFocus',
  'player.danmaku',
  'player.subtitles',
  'player.more',
  'player.timer',
  'player.timerEnd',
  'player.pluginBypass',
  'settings.update',
]);

const ROW_HEIGHT = HIT_TARGET_MIN;
const GROUP_HEADER_HEIGHT = 26;
const PANEL_MAX_WIDTH = 560;
const DIRECT_JUMP_BARE_RE =
  /^(?:BV1[0-9A-Za-z]{9,11}|(?:av|ep|ss)[1-9][0-9]*|(?:live|room|uid)[:/\s]?[1-9][0-9]*)$/i;
const DIRECT_JUMP_URL_RE =
  /(?:^|[\s(（【「])(?:https?:\/\/)?(?:(?:www|m|live)\.)?(?:bilibili\.com|b23\.tv|bili2233\.cn)\/\S+/i;

export function matchesPaletteDirectJump(draft: string): boolean {
  const trimmed = draft.trim();
  return (
    trimmed.length > 0 && (DIRECT_JUMP_BARE_RE.test(trimmed) || DIRECT_JUMP_URL_RE.test(trimmed))
  );
}

function shortcutHintFor(cmd: RawPaletteCommand): string {
  if (cmd.special === 'Help') return '?';
  if (cmd.route === 'search') return '/';
  const hints: Record<string, string> = {
    'player.toggle': 'Space',
    'player.next': 'N',
    'player.danmaku': 'D',
    'player.subtitles': 'C',
  };
  return cmd.run ? (hints[cmd.run] ?? '') : '';
}

function groupFor(cmd: RawPaletteCommand): PaletteGroupLabel {
  if (cmd.special === 'Jump') return '直达';
  if (cmd.special === 'Literal') return '搜索';
  if (cmd.run?.startsWith('player.')) return '播放控制';
  if (cmd.run === 'settings.update') return '外观设置';
  return '页面与帮助';
}

function toUiIntentParams(raw: unknown): UiIntentParams | undefined {
  if (!raw || typeof raw !== 'object' || Array.isArray(raw)) return undefined;
  const out: Record<string, string | number | boolean> = {};
  for (const [k, v] of Object.entries(raw as Record<string, unknown>)) {
    if (typeof v === 'string' || typeof v === 'number' || typeof v === 'boolean') out[k] = v;
  }
  return Object.keys(out).length > 0 ? out : undefined;
}

function toCommandParam(
  raw: unknown,
): string | number | boolean | UiIntentParams | null | undefined {
  if (raw == null) return undefined;
  if (typeof raw === 'string' || typeof raw === 'number' || typeof raw === 'boolean') return raw;
  return toUiIntentParams(raw);
}

export function buildResolvedPaletteItems(
  facts: CommandPaletteHostFacts,
  draftRaw: string,
): readonly ResolvedPaletteItem[] {
  const trimmed = draftRaw.trim();
  const hasDraft = trimmed.length > 0;
  const tokens = hasDraft ? trimmed.toLowerCase().split(/\s+/).filter(Boolean) : [];
  const rawList = keyboardEvent({
    op: 'palette',
    draft: hasDraft,
    jump: matchesPaletteDirectJump(trimmed),
    playing: facts.playing,
    stage: facts.stage,
    live: facts.live,
    paused: facts.paused,
    canNext: facts.canNext,
    audioStream: facts.audioStream,
    audio: facts.audioFocus,
    showDanmaku: facts.showDanmaku,
    showSubtitles: facts.showSubtitles,
    chat: facts.liveChatEnabled,
    danmaku: facts.danmakuEnabled,
    subtitles: facts.subtitlesEnabled,
    timer: facts.hasTimer,
    stopAt: facts.stopAt,
    queueCount: facts.queueCount,
    plugins: facts.hasActivePlugins,
  }) as readonly RawPaletteCommand[];

  const result: ResolvedPaletteItem[] = [];
  let prevGroup: PaletteGroupLabel | null = null;
  let offsetY = 0;

  for (let i = 0; i < rawList.length; i++) {
    const cmd = rawList[i]!;
    if (cmd.terms !== undefined && tokens.length > 0) {
      const hay = `${cmd.label} ${cmd.terms}`.toLowerCase();
      if (!tokens.every((tok) => hay.includes(tok))) continue;
    }

    let label = cmd.label;
    let intent: PaletteActionIntent | null = null;
    if (cmd.special === 'Jump') {
      label = `${cmd.label}${trimmed}`;
      intent = { kind: 'paletteAction', op: 'directJump', query: trimmed };
    } else if (cmd.special === 'Help') {
      intent = { kind: 'paletteAction', op: 'openHelp' };
    } else if (cmd.special === 'Literal') {
      const rawTab = (cmd.params as { readonly tab?: unknown } | null)?.tab;
      const tab: 'video' | 'user' | 'live' =
        rawTab === 'user' || rawTab === 'live' ? rawTab : 'video';
      label = `${cmd.label}「${trimmed}」`;
      intent = { kind: 'paletteAction', op: 'literalSearch', query: trimmed, tab };
    } else if (typeof cmd.route === 'string' && cmd.route.length > 0) {
      const params = toUiIntentParams(cmd.params);
      intent = {
        kind: 'paletteAction',
        op: 'executeRoute',
        route: cmd.route as Dest,
        ...(params !== undefined ? { params } : {}),
      };
    } else if (typeof cmd.run === 'string' && ALLOWED_COMMANDS.has(cmd.run)) {
      const param = toCommandParam(cmd.params);
      intent = {
        kind: 'paletteAction',
        op: 'executeCommand',
        command: cmd.run as AllowedPaletteCommand,
        ...(param !== undefined ? { param } : {}),
      };
    }
    if (intent === null) continue;

    const group = groupFor(cmd);
    const showGroupHeader = group !== prevGroup;
    prevGroup = group;
    if (showGroupHeader) offsetY += GROUP_HEADER_HEIGHT;
    result.push({
      id: `${group}:${i}:${label}`,
      label,
      group,
      shortcutHint: shortcutHintFor(cmd),
      showGroupHeader,
      topOffset: offsetY,
      intent,
    });
    offsetY += ROW_HEIGHT;
  }
  return result;
}

export function CommandPaletteView(scope: Scope, props: CommandPaletteViewProps): LimChild {
  const t = taffy();
  const querySig = signal('');
  const selectedIndexSig = signal(0);
  const focusedSig = signal(untrack(props.open));
  let textInputInst: TextInputInstance | null = null;
  let scrollCtrl: ScrollControllerHandle | null = null;

  const items = computed<readonly ResolvedPaletteItem[]>(() =>
    buildResolvedPaletteItems(props.facts(), querySig()),
  );
  const listMaxHeight = computed<number>(() =>
    Math.max(160, Math.min(360, props.viewportHeight() - 180)),
  );
  const cardWidth = computed<number>(() =>
    Math.min(PANEL_MAX_WIDTH, Math.max(280, props.viewportWidth() - 32)),
  );

  const scrollSelectedIntoView = (idx: number): void => {
    const item = untrack(items)[idx];
    if (scrollCtrl === null || item === undefined) return;
    const curY = scrollCtrl.offset()[1];
    const vpH = untrack(listMaxHeight);
    const itemTop = item.showGroupHeader
      ? Math.max(0, item.topOffset - GROUP_HEADER_HEIGHT)
      : item.topOffset;
    const itemBottom = item.topOffset + ROW_HEIGHT;
    if (itemTop < curY) scrollCtrl.scrollTo([0, itemTop]);
    else if (itemBottom > curY + vpH) scrollCtrl.scrollTo([0, Math.max(0, itemBottom - vpH)]);
  };

  watch(
    scope,
    () => [props.open(), props.facts().openSeq] as const,
    ([isOpen]) => {
      if (isOpen) {
        batch(() => {
          querySig('');
          selectedIndexSig(0);
          focusedSig(true);
        });
        textInputInst?.focus();
        scrollCtrl?.scrollTo([0, 0]);
      } else {
        focusedSig(false);
        textInputInst?.blur();
      }
    },
    { equals: shallowArrayEqual },
  );

  watch(
    scope,
    () => items().length,
    (len) => {
      const cur = untrack(selectedIndexSig);
      if (len === 0) selectedIndexSig(0);
      else if (cur >= len) selectedIndexSig(len - 1);
    },
  );

  const closePalette = (): void => {
    focusedSig(false);
    textInputInst?.blur();
    props.onClose();
  };

  const executeAt = (index: number): boolean => {
    const entry = untrack(items)[index];
    if (entry === undefined) return false;
    closePalette();
    if (props.onAction !== undefined) props.onAction(entry.intent);
    else emitUiIntent(entry.intent);
    if (entry.intent.op === 'openHelp') props.onOpenHelp?.();
    return true;
  };

  const moveSelection = (delta: -1 | 1): boolean => {
    const len = untrack(items).length;
    if (len <= 0) return false;
    const next = (untrack(selectedIndexSig) + delta + len) % len;
    selectedIndexSig(next);
    scrollSelectedIntoView(next);
    return true;
  };

  const updateDraft = (next: string): void => {
    batch(() => {
      querySig(next);
      selectedIndexSig(0);
    });
    scrollCtrl?.scrollTo([0, 0]);
  };

  const controller: CommandPaletteController = {
    query: querySig,
    selectedIndex: selectedIndexSig,
    items,
    focused: focusedSig,
    textInput: () => textInputInst,
    focusInput() {
      focusedSig(true);
      textInputInst?.focus();
    },
    setQuery: updateDraft,
    moveSelection,
    executeSelected: () => executeAt(untrack(selectedIndexSig)),
    executeAt,
    handleKey(key) {
      if (!untrack(props.open)) return false;
      if (key === 'Up' || key === 'ShiftTab') return moveSelection(-1);
      if (key === 'Down' || key === 'Tab') return moveSelection(1);
      if (key === 'Enter') return executeAt(untrack(selectedIndexSig));
      if (key === 'Escape') {
        closePalette();
        return true;
      }
      // Strictly preserve Left/Right/Backspace/Delete/SelectAll/Home/End & IME for <TextInput>.
      return false;
    },
    close: closePalette,
    active: () => sheet.active(),
    isClosing: () => sheet.isClosing(),
  };

  const sheet = ModalSheet(scope, {
    open: props.open,
    variant: () => 'dialog',
    presentationKey: () => props.facts().openSeq,
    viewportWidth: props.viewportWidth,
    viewportHeight: props.viewportHeight,
    palette: props.palette,
    reduced: props.reduced,
    interactions: props.interactions,
    showScrim: () => true,
    zIndex: props.zIndex ?? 96,
    onDismiss: closePalette,
    children: (dialogScope) => {
      dialogScope.onCleanup(() => {
        textInputInst = null;
        scrollCtrl = null;
      });
      const dialogA11y = useInteractive(dialogScope, props.interactions, {
        a11y: { role: A11yRole.Dialog, modal: true, label: '快捷命令面板' },
      });
      return Column(
        dialogScope,
        {
          width: cardWidth,
          padding: 16,
          gap: 12,
          visual: (): VisualSpec => {
            const p = props.palette();
            return {
              hit: HitMode.SelfOnly,
              shape: { kind: 'SelfRRect', radius: RADIUS.card },
              underlay: [
                { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
                {
                  op: 'shape',
                  geometry: { kind: 'SelfRRect', radius: RADIUS.card, inset: 0.5 },
                  paint: {
                    style: 'Stroke',
                    strokeWidth: 1,
                    color: color4f(p.strong),
                    antiAlias: true,
                  },
                },
              ],
            };
          },
          attach: dialogA11y.attach,
        },
        TextInput(dialogScope, {
          value: querySig,
          focused: focusedSig,
          placeholder: fixed('输入命令、关键词、BV/av/ep/ss/live/UID 或链接…'),
          leadingIcon: fixed('search'),
          clearable: fixed(true),
          imeAction: 'done',
          variant: 'filled',
          height: 44,
          palette: props.palette,
          interactions: props.interactions,
          reduced: props.reduced,
          a11yLabel: fixed('快捷命令搜索'),
          onChange: (next) => updateDraft(next),
          onClear: () => updateDraft(''),
          onFocus: () => focusedSig(true),
          onBlur: () => focusedSig(false),
          onSubmit: () => executeAt(untrack(selectedIndexSig)),
          onController: (inst) => {
            textInputInst = inst;
            if (untrack(props.open)) inst.focus();
          },
        }),
        Divider(dialogScope, { palette: props.palette }),
        ScrollView(
          dialogScope,
          {
            axes: 'vertical',
            width: fixed('100%'),
            height: listMaxHeight,
            onScrollController: (ctrl) => {
              scrollCtrl = ctrl;
            },
          },
          Show({
            when: () => items().length > 0,
            fallback: (emptyScope) =>
              Row(
                emptyScope,
                { width: '100%', height: 80, align: 'center', justify: 'center' },
                Text(emptyScope, {
                  text: fixed('没有匹配的快捷命令'),
                  color: () => color4f(props.palette().muted),
                  fontSize: fixed(13),
                  maxLines: fixed(1),
                }),
              ),
            children: () =>
              For({
                each: items,
                key: (item) => item.id,
                children: (rowScope, item, index) => {
                  const isSelected = computed(() => selectedIndexSig() === index());
                  const rowTap = useInteractive(rowScope, props.interactions, {
                    onClick: () => executeAt(untrack(index)),
                    trackPress: true,
                    trackHover: true,
                    pressInScroll: true,
                    a11y: () => ({
                      role: A11yRole.Button,
                      label: item().label,
                      selected: isSelected(),
                    }),
                  });
                  return Column(
                    rowScope,
                    { width: '100%', visual: fixed({ hit: HitMode.PassThroughSelf }) },
                    Show({
                      when: () => item().showGroupHeader,
                      children: (grpScope) =>
                        Row(
                          grpScope,
                          {
                            width: '100%',
                            height: GROUP_HEADER_HEIGHT,
                            align: 'center',
                            padding: { left: 10, right: 10 },
                            visual: fixed({ hit: HitMode.IgnoreSubtree }),
                          },
                          Text(grpScope, {
                            text: () => item().group,
                            color: () => color4f(props.palette().tertiary),
                            fontSize: fixed(11),
                            fontWeight: fixed(600),
                            maxLines: fixed(1),
                          }),
                        ),
                    }),
                    Row(
                      rowScope,
                      {
                        width: '100%',
                        minHeight: ROW_HEIGHT,
                        align: 'center',
                        justify: 'between',
                        gap: 8,
                        padding: { left: 12, right: 12 },
                        visual: (): VisualSpec => {
                          const p = props.palette();
                          const active = isSelected();
                          const hovered = !props.reduced() && rowTap.hovered();
                          return {
                            hit: HitMode.Auto,
                            shape: { kind: 'SelfRRect', radius: 10 },
                            ...(active || hovered
                              ? {
                                  underlay: [
                                    {
                                      op: 'shape',
                                      paint: {
                                        color: color4f(active ? p.soft : p.hover),
                                        antiAlias: true,
                                      },
                                    },
                                  ],
                                }
                              : {}),
                            ...(rowTap.pressed() ? { layer: { opacity: 0.78 } } : {}),
                          };
                        },
                        attach: rowTap.attach,
                      },
                      Text(rowScope, {
                        text: () => item().label,
                        color: () => color4f(props.palette().ink),
                        fontSize: fixed(14),
                        fontWeight: () => (isSelected() ? 600 : 400),
                        maxLines: fixed(1),
                        ellipsis: fixed(true),
                        style: fixed<TaffyStyle>({
                          flexGrow: 1,
                          flexShrink: 1,
                          minSize: { width: t.Dimension.length(0) },
                        }),
                      }),
                      Show({
                        when: () => item().shortcutHint.length > 0,
                        children: (hintScope) =>
                          Row(
                            hintScope,
                            {
                              align: 'center',
                              justify: 'center',
                              height: 22,
                              padding: { left: 7, right: 7 },
                              visual: (): VisualSpec => ({
                                hit: HitMode.IgnoreSubtree,
                                shape: { kind: 'SelfRRect', radius: 6 },
                                underlay: [
                                  {
                                    op: 'shape',
                                    paint: { color: color4f(props.palette().bg), antiAlias: true },
                                  },
                                ],
                              }),
                            },
                            Text(hintScope, {
                              text: () => item().shortcutHint,
                              color: () => color4f(props.palette().secondary),
                              fontSize: fixed(11),
                              fontWeight: fixed(600),
                              maxLines: fixed(1),
                            }),
                          ),
                      }),
                    ),
                  );
                },
              }),
          }),
        ),
        Row(
          dialogScope,
          {
            width: '100%',
            align: 'center',
            justify: 'between',
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Text(dialogScope, {
            text: fixed('↑↓ 选择 · Enter 执行 · Esc 关闭'),
            color: () => color4f(props.palette().tertiary),
            fontSize: fixed(12),
            maxLines: fixed(1),
          }),
          Text(dialogScope, {
            text: () => `${items().length} 项`,
            color: () => color4f(props.palette().tertiary),
            fontSize: fixed(12),
            maxLines: fixed(1),
          }),
        ),
      );
    },
  });

  props.onController?.(controller);
  return sheet.node;
}
