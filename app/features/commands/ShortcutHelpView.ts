/**
 * Pure TS Signals Keyboard Shortcut Help Modal (`ShortcutHelpView`).
 *
 * Directly reuses `keyboardEvent({ op: 'help' })` from `./keyboard` so shortcut bindings
 * stay in a single source of truth, presenting them in a grouped keycap table with an
 * accessible close button (`>= 44 dp`) and `Escape` dismissal.
 */

import { HitMode, taffy, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import {
  For,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Button } from '../../components/Button';
import { Divider } from '../../components/Divider';
import { Column, Row } from '../../components/Flex';
import { ModalSheet } from '../../components/ModalSheet';
import { ScrollView } from '../../components/ScrollView';
import { Text } from '../../components/Text';
import { HIT_TARGET_MIN, RADIUS, color4f, type ThemePalette } from '../../theme/tokens';
import { keyboardEvent } from './keyboard';

export interface ShortcutEntry {
  readonly keys: string;
  readonly description: string;
}

export interface ShortcutGroup {
  readonly title: string;
  readonly entries: readonly ShortcutEntry[];
}

export interface ShortcutHelpController {
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
  handleKey(key: string): boolean;
  close(): void;
}

export interface ShortcutHelpViewProps {
  readonly open: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly viewportWidth: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly onClose: () => void;
  readonly onController?: ((ctrl: ShortcutHelpController) => void) | undefined;
  readonly zIndex?: number | undefined;
}

const MODAL_MAX_WIDTH = 520;

function classifyGroup(keys: string): string {
  if (
    keys.startsWith('Space') ||
    keys.startsWith('←') ||
    keys.startsWith('J') ||
    keys.startsWith('0') ||
    keys.startsWith('[') ||
    keys.startsWith('长按')
  ) {
    return '播放控制';
  }
  if (
    keys.startsWith('↑') ||
    keys === 'M' ||
    keys === 'F' ||
    keys === 'D' ||
    keys === 'C' ||
    keys === 'S' ||
    keys === 'Esc'
  ) {
    return '画面与轨道';
  }
  if (
    keys === 'A' ||
    keys === 'B' ||
    keys === 'X' ||
    keys.startsWith('N') ||
    keys.startsWith('Alt')
  ) {
    return '循环与队列';
  }
  return '全局与导航';
}

export function buildShortcutHelpGroups(): readonly ShortcutGroup[] {
  const raw = keyboardEvent({ op: 'help' }) as readonly string[];
  // `keyboardEvent({ op: 'help' })` returns ['快捷键说明', ...entries, '关闭'].
  const body = raw.slice(1, raw.length > 2 ? raw.length - 1 : raw.length);
  const buckets = new Map<string, ShortcutEntry[]>();
  const order = ['播放控制', '画面与轨道', '循环与队列', '全局与导航'];
  for (const name of order) {
    buckets.set(name, []);
  }

  for (let i = 0; i < body.length; i++) {
    const line = body[i]!;
    const sep = line.indexOf('\u3000\u3000');
    const keys = (sep >= 0 ? line.slice(0, sep) : line).trim();
    const description = (sep >= 0 ? line.slice(sep + 2) : '').trim();
    if (keys.length === 0) continue;
    const groupName = classifyGroup(keys);
    const list = buckets.get(groupName);
    if (list !== undefined) {
      list.push({ keys, description });
    }
  }

  return order
    .map((title) => ({ title, entries: buckets.get(title) ?? [] }))
    .filter((g) => g.entries.length > 0);
}

const CACHED_GROUPS: readonly ShortcutGroup[] = Object.freeze(buildShortcutHelpGroups());

export function ShortcutHelpView(scope: Scope, props: ShortcutHelpViewProps): LimChild {
  const t = taffy();

  const cardWidth = computed<number>(() =>
    Math.min(MODAL_MAX_WIDTH, Math.max(280, props.viewportWidth() - 32)),
  );
  const bodyHeight = computed<number>(() =>
    Math.max(180, Math.min(420, props.viewportHeight() - 180)),
  );

  const controller: ShortcutHelpController = {
    active: () => sheet.active(),
    isClosing: () => sheet.isClosing(),
    handleKey(key) {
      if (!untrack(props.open)) return false;
      if (key === 'Escape') {
        props.onClose();
        return true;
      }
      return false;
    },
    close: () => props.onClose(),
  };

  const sheet = ModalSheet(scope, {
    open: props.open,
    variant: () => 'dialog',
    viewportWidth: props.viewportWidth,
    viewportHeight: props.viewportHeight,
    palette: props.palette,
    reduced: props.reduced,
    interactions: props.interactions,
    showScrim: () => true,
    zIndex: props.zIndex ?? 98,
    onDismiss: props.onClose,
    children: (dialogScope) => {
      const dialogA11y = useInteractive(dialogScope, props.interactions, {
        a11y: { role: A11yRole.Dialog, modal: true, label: '快捷键说明' },
      });

      return Column(
        dialogScope,
        {
          width: cardWidth,
          padding: 18,
          gap: 12,
          visual: (): VisualSpec => {
            const p = props.palette();
            return {
              hit: HitMode.SelfOnly,
              shape: { kind: 'SelfRRect', radius: RADIUS.dialog },
              underlay: [
                { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
                {
                  op: 'shape',
                  geometry: { kind: 'SelfRRect', radius: RADIUS.dialog, inset: 0.5 },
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
        Row(
          dialogScope,
          { width: '100%', align: 'center', justify: 'between' },
          Text(dialogScope, {
            text: fixed('快捷键说明'),
            color: () => color4f(props.palette().ink),
            fontSize: fixed(17),
            fontWeight: fixed(700),
            maxLines: fixed(1),
          }),
          Button(dialogScope, {
            variant: 'ghost',
            icon: fixed('close'),
            a11yLabel: fixed('关闭快捷键说明'),
            minHitHeight: HIT_TARGET_MIN,
            style: fixed({
              minSize: {
                width: t.Dimension.length(HIT_TARGET_MIN),
                height: t.Dimension.length(HIT_TARGET_MIN),
              },
            }),
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: props.onClose,
          }),
        ),
        Divider(dialogScope, { palette: props.palette }),
        ScrollView(
          dialogScope,
          {
            axes: 'vertical',
            width: fixed('100%'),
            height: bodyHeight,
          },
          Column(
            dialogScope,
            { width: '100%', gap: 14, padding: { top: 4, bottom: 8 } },
            For({
              each: () => CACHED_GROUPS,
              key: (g) => g.title,
              children: (grpScope, group) =>
                Column(
                  grpScope,
                  { width: '100%', gap: 6 },
                  Text(grpScope, {
                    text: () => group().title,
                    color: () => color4f(props.palette().tertiary),
                    fontSize: fixed(12),
                    fontWeight: fixed(600),
                    maxLines: fixed(1),
                  }),
                  For({
                    each: () => group().entries,
                    key: (entry) => entry.keys,
                    children: (rowScope, entry) =>
                      Row(
                        rowScope,
                        {
                          width: '100%',
                          minHeight: 34,
                          align: 'center',
                          justify: 'between',
                          gap: 12,
                          padding: { top: 4, right: 8, bottom: 4, left: 8 },
                          visual: (): VisualSpec => ({
                            hit: HitMode.IgnoreSubtree,
                            shape: { kind: 'SelfRRect', radius: 8 },
                            underlay: [
                              {
                                op: 'shape',
                                paint: {
                                  color: color4f(props.palette().soft, 0.55),
                                  antiAlias: true,
                                },
                              },
                            ],
                          }),
                        },
                        Row(
                          rowScope,
                          {
                            align: 'center',
                            padding: { top: 3, right: 8, bottom: 3, left: 8 },
                            visual: (): VisualSpec => ({
                              hit: HitMode.IgnoreSubtree,
                              shape: { kind: 'SelfRRect', radius: 6 },
                              underlay: [
                                {
                                  op: 'shape',
                                  paint: {
                                    color: color4f(props.palette().surface),
                                    antiAlias: true,
                                  },
                                },
                                {
                                  op: 'shape',
                                  geometry: { kind: 'SelfRRect', radius: 6, inset: 0.5 },
                                  paint: {
                                    style: 'Stroke',
                                    strokeWidth: 1,
                                    color: color4f(props.palette().line),
                                    antiAlias: true,
                                  },
                                },
                              ],
                            }),
                          },
                          Text(rowScope, {
                            text: () => entry().keys,
                            color: () => color4f(props.palette().ink),
                            fontSize: fixed(12),
                            fontWeight: fixed(600),
                            maxLines: fixed(1),
                          }),
                        ),
                        Text(rowScope, {
                          text: () => entry().description,
                          color: () => color4f(props.palette().secondary),
                          fontSize: fixed(13),
                          align: fixed('right'),
                          maxLines: fixed(1),
                          ellipsis: fixed(true),
                          style: fixed<TaffyStyle>({
                            flexGrow: 1,
                            flexShrink: 1,
                            minSize: { width: t.Dimension.length(0) },
                          }),
                        }),
                      ),
                  }),
                ),
            }),
          ),
        ),
        Row(
          dialogScope,
          { width: '100%', justify: 'end', align: 'center' },
          Button(dialogScope, {
            variant: 'primary',
            label: fixed('关闭'),
            minHitHeight: HIT_TARGET_MIN,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            onClick: props.onClose,
          }),
        ),
      );
    },
  });

  props.onController?.(controller);
  return sheet.node;
}
