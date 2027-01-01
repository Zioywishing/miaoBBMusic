/**
 * Unified pure-TS overlay host (`TsOverlayHost`) mounted at the top of `App.ts`.
 *
 * Renders pure-TS `<Menu>`, Confirm dialogs, and Input dialogs (wired to Wave 3.1-A's
 * `ActiveTextFieldBridge` via `<TextInput>`), exposes a stable modal root `NodeHandle`
 * for host `focusable_nodes()` / `A11yAction` / pointer anti-penetration isolation,
 * and drives all transitions purely via native `lim-motion` tweens + `drainSettled()`.
 */

import { HitMode, taffy, type NodeHandle, type TaffyStyle, type VisualSpec } from '@lim/ui-core';
import {
  LimNode,
  Show,
  batch,
  computed,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { Button } from '../components/Button';
import { Column, Row } from '../components/Flex';
import { Menu, type MenuItemSpec, type MenuKey, type MenuKind } from '../components/Menu';
import { ModalSheet } from '../components/ModalSheet';
import type { RectBox } from '../components/Popover';
import { Text } from '../components/Text';
import { TextInput } from '../components/TextInput';
import type { CommandPaletteHostFacts } from '../contracts/player';
import {
  CommandPaletteView,
  type CommandPaletteController,
} from '../features/commands/CommandPaletteView';
import {
  ShortcutHelpView,
  type ShortcutHelpController,
} from '../features/commands/ShortcutHelpView';
import type { ActiveTsOverlay, TsOverlayKind, TsOverlayStore } from '../stores/overlay';
import { screen } from '../theme/layout';
import { RADIUS, color4f, resolvePalette } from '../theme/tokens';

export interface TsOverlayHostProps {
  readonly store: TsOverlayStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly imeHeight?: Accessor<number> | undefined;
  readonly lastImeHeight?: Accessor<number> | undefined;
  readonly safeArea: Accessor<{
    readonly top: number;
    readonly right: number;
    readonly bottom: number;
    readonly left: number;
  }>;
  readonly coarse: Accessor<boolean>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface TsOverlayHostHandle {
  readonly node: LimChild;
  readonly isOpen: () => boolean;
  readonly activeKind: () => TsOverlayKind | null;
  readonly active: () => boolean;
  readonly isClosing: () => boolean;
  readonly modalRoot: () => NodeHandle | null;
  readonly handleKey: (key: MenuKey) => boolean;
  readonly dismiss: (immediate?: boolean) => boolean;
  readonly submit: () => boolean;
}

const DIALOG_MAX_WIDTH = 416;
const EMPTY_RECT: RectBox = { x: 0, y: 0, width: 0, height: 0 };
const EMPTY_ITEMS: readonly MenuItemSpec[] = Object.freeze([]);
const EMPTY_PALETTE_FACTS: CommandPaletteHostFacts = Object.freeze({
  openSeq: 0,
  playing: false,
  stage: false,
  live: false,
  paused: false,
  canNext: false,
  audioStream: false,
  audioFocus: false,
  showDanmaku: false,
  showSubtitles: false,
  liveChatEnabled: false,
  danmakuEnabled: false,
  subtitlesEnabled: false,
  hasTimer: false,
  stopAt: null,
  queueCount: 0,
  hasActivePlugins: false,
});

type ActiveMenuOverlay = Extract<ActiveTsOverlay, { readonly kind: 'menu' }>;
type ActiveDialogOverlay = Extract<ActiveTsOverlay, { readonly kind: 'confirm' | 'input' }>;
type ActiveComposerOverlay = Extract<ActiveTsOverlay, { readonly kind: 'composer' }>;
type ActivePaletteOverlay = Extract<ActiveTsOverlay, { readonly kind: 'palette' }>;

export function TsOverlayHost(scope: Scope, props: TsOverlayHostProps): TsOverlayHostHandle {
  const t = taffy();
  const palette = computed(() => resolvePalette(props.dark()));

  const forceImmediateReduced = computed(() => {
    // Reading immediateSnapToken forces synchronous snap when host requests immediate dismissal.
    props.store.immediateSnapToken();
    return props.reduced();
  });

  // Frozen snapshots keep content visible during the 160ms exit tween.
  const frozenMenu = computed<ActiveMenuOverlay | null>((prev) => {
    const cur = props.store.active();
    if (cur !== null && cur.kind === 'menu') return cur;
    return prev ?? null;
  });

  const frozenDialog = computed<ActiveDialogOverlay | null>((prev) => {
    const cur = props.store.active();
    if (cur !== null && (cur.kind === 'confirm' || cur.kind === 'input')) return cur;
    return prev ?? null;
  });

  const frozenComposer = computed<ActiveComposerOverlay | null>((prev) => {
    const cur = props.store.active();
    if (cur !== null && cur.kind === 'composer') return cur;
    return prev ?? null;
  });

  const frozenPalette = computed<ActivePaletteOverlay | null>((prev) => {
    const cur = props.store.active();
    if (cur !== null && cur.kind === 'palette') return cur;
    return prev ?? null;
  });

  const menuOpen = computed<boolean>(() => props.store.activeKind() === 'menu');
  const dialogOpen = computed<boolean>(() => {
    const k = props.store.activeKind();
    return k === 'confirm' || k === 'input';
  });
  const composerOpen = computed<boolean>(() => props.store.activeKind() === 'composer');
  const paletteOpen = computed<boolean>(() => props.store.activeKind() === 'palette');
  const helpOpen = computed<boolean>(() => props.store.activeKind() === 'help');

  // Local input draft & validation error for the active input modal.
  const inputDraftSig = signal('');
  const inputErrorSig = signal('');
  const inputFocusedSig = signal(false);

  watch(
    scope,
    () => props.store.active(),
    (cur) => {
      batch(() => {
        if (cur !== null && cur.kind === 'input') {
          inputDraftSig(cur.initialValue);
          inputErrorSig('');
          inputFocusedSig(true);
        } else {
          inputErrorSig('');
          inputFocusedSig(false);
        }
      });
    },
    { immediate: true },
  );

  let menuRootNode: NodeHandle | null = null;
  let dialogRootNode: NodeHandle | null = null;
  let composerRootNode: NodeHandle | null = null;
  let paletteRootNode: NodeHandle | null = null;
  let helpRootNode: NodeHandle | null = null;
  let paletteCtrl: CommandPaletteController | null = null;
  let helpCtrl: ShortcutHelpController | null = null;

  const menuViewport = computed<RectBox>(() => {
    const safe = props.safeArea();
    const edge = 8;
    const left = edge + safe.left;
    const top = edge + safe.top;
    const right = Math.max(left + 32, props.width() - edge - safe.right);
    const bottom = Math.max(top + 40, props.height() - edge - safe.bottom);
    return { x: left, y: top, width: right - left, height: bottom - top };
  });

  const menu = Menu(scope, {
    open: menuOpen,
    presentationKey: () => frozenMenu()?.id ?? 0,
    title: () => frozenMenu()?.title ?? null,
    items: () => frozenMenu()?.items ?? EMPTY_ITEMS,
    anchor: () => frozenMenu()?.anchor ?? EMPTY_RECT,
    viewport: menuViewport,
    viewportWidth: props.width,
    viewportHeight: props.height,
    coarse: props.coarse,
    kind: (): MenuKind => frozenMenu()?.menuKind ?? 'popover',
    initialFocusIndex: () => frozenMenu()?.initialFocusIndex ?? null,
    palette,
    reduced: forceImmediateReduced,
    interactions: props.interactions,
    onSelect: (index) => {
      props.store.selectMenu(index);
    },
    onDismiss: () => {
      props.store.dismiss(false);
    },
  });

  const triggerSubmit = (): boolean => {
    const cur = untrack(props.store.active);
    if (cur === null) return false;
    if (cur.kind === 'confirm') {
      return props.store.confirmActive();
    }
    if (cur.kind === 'input') {
      const err = props.store.submitInput(untrack(inputDraftSig));
      if (err !== null && err.length > 0) {
        inputErrorSig(err);
        return true;
      }
      inputErrorSig('');
      return true;
    }
    if (cur.kind === 'palette') {
      return paletteCtrl?.executeSelected() ?? false;
    }
    return menu.handleKey('Enter');
  };

  const dialogSheet = ModalSheet(scope, {
    open: dialogOpen,
    variant: () => 'dialog',
    presentationKey: () => frozenDialog()?.id ?? 0,
    viewportWidth: props.width,
    viewportHeight: props.height,
    palette,
    reduced: forceImmediateReduced,
    interactions: props.interactions,
    showScrim: () => true,
    zIndex: 90,
    onDismiss: () => {
      props.store.dismiss(false);
    },
    children: (dialogScope) => {
      const cardWidth = computed(() =>
        Math.min(DIALOG_MAX_WIDTH, Math.max(240, props.width() - 32)),
      );
      const dialogA11y = useInteractive(dialogScope, props.interactions, {
        a11y: () => {
          const d = frozenDialog();
          return {
            role: A11yRole.Dialog,
            modal: true,
            label: d === null ? '弹窗' : (d.title ?? (d.kind === 'confirm' ? d.message : d.label)),
          };
        },
      });
      return LimNode(
        {
          style: (): TaffyStyle => ({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            size: {
              width: t.Dimension.length(cardWidth()),
              height: t.Dimension.auto(),
            },
            padding: {
              left: t.LengthPercentage.length(20),
              right: t.LengthPercentage.length(20),
              top: t.LengthPercentage.length(20),
              bottom: t.LengthPercentage.length(20),
            },
            gap: {
              width: t.LengthPercentage.length(0),
              height: t.LengthPercentage.length(16),
            },
          }),
          visual: (): VisualSpec => {
            const p = palette();
            return {
              hit: HitMode.SelfOnly,
              shape: { kind: 'SelfRRect', radius: RADIUS.dialog },
              underlay: [
                {
                  op: 'shape',
                  paint: { color: color4f(p.surface), antiAlias: true },
                },
              ],
            };
          },
          attach: dialogA11y.attach,
        },
        Show({
          when: () => frozenDialog()?.title ?? null,
          children: (titleScope, titleAcc) =>
            Text(titleScope, {
              text: titleAcc,
              fontSize: fixed(17),
              fontWeight: fixed(700),
              lineHeight: fixed(24),
              maxLines: fixed(2),
              color: () => color4f(palette().ink),
            }),
        }),
        Show({
          when: () => {
            const d = frozenDialog();
            return d !== null && d.kind === 'confirm' ? d.message : null;
          },
          children: (msgScope, msgAcc) =>
            Text(msgScope, {
              text: msgAcc,
              fontSize: fixed(15),
              fontWeight: fixed(500),
              lineHeight: fixed(22),
              maxLines: fixed(4),
              color: () => color4f(palette().ink),
            }),
        }),
        Show({
          when: () => {
            const d = frozenDialog();
            return d !== null && d.kind === 'input' ? d : null;
          },
          children: (inputScope, specAcc) =>
            Column(
              inputScope,
              { gap: 10, width: '100%' },
              Text(inputScope, {
                text: () => specAcc().label,
                fontSize: fixed(15),
                fontWeight: fixed(600),
                lineHeight: fixed(22),
                maxLines: fixed(3),
                color: () => color4f(palette().ink),
              }),
              TextInput(inputScope, {
                value: inputDraftSig,
                focused: inputFocusedSig,
                placeholder: () => specAcc().placeholder,
                imeAction: 'done',
                variant: 'outlined',
                clearable: fixed(true),
                palette,
                reduced: props.reduced,
                interactions: props.interactions,
                onChange: (next) => {
                  const limit = untrack(specAcc).maxLength;
                  const bounded =
                    limit !== null && next.length > limit ? next.slice(0, limit) : next;
                  inputDraftSig(bounded);
                  if (untrack(inputErrorSig).length > 0) {
                    inputErrorSig('');
                  }
                },
                onFocus: () => {
                  inputFocusedSig(true);
                },
                onBlur: () => {
                  inputFocusedSig(false);
                },
                onClear: () => {
                  inputDraftSig('');
                  inputErrorSig('');
                },
                onSubmit: () => {
                  triggerSubmit();
                },
              }),
              Show({
                when: () => (inputErrorSig().length > 0 ? inputErrorSig() : null),
                children: (errScope, errAcc) =>
                  Text(errScope, {
                    text: errAcc,
                    fontSize: fixed(12),
                    fontWeight: fixed(500),
                    lineHeight: fixed(18),
                    maxLines: fixed(2),
                    color: () => color4f(palette().danger),
                  }),
              }),
            ),
        }),
        Row(
          dialogScope,
          {
            width: '100%',
            justify: 'end',
            align: 'center',
            gap: 8,
          },
          Button(dialogScope, {
            label: () => frozenDialog()?.cancelLabel ?? '取消',
            variant: 'secondary',
            palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onClick: () => {
              props.store.dismiss(false);
            },
          }),
          Button(dialogScope, {
            label: () => frozenDialog()?.confirmLabel ?? '确定',
            variant: 'primary',
            palette,
            reduced: props.reduced,
            interactions: props.interactions,
            onClick: () => {
              triggerSubmit();
            },
          }),
        ),
      );
    },
  });

  const imeHeight = computed(() => Math.max(0, props.imeHeight?.() ?? 0));
  const rememberedImeHeight = signal(0);
  watch(scope, imeHeight, (h) => {
    if (h > 0) rememberedImeHeight(h);
  });
  const effectiveLastImeHeight = computed(() =>
    Math.max(props.lastImeHeight?.() ?? 0, rememberedImeHeight(), imeHeight()),
  );
  const composerWide = computed(() => props.width() > 750);
  const composerDialogWidth = computed(() => (props.width() >= 1280 ? 532 : 492));
  const composerLayoutContext = {
    wide: composerWide,
    width: props.width,
    imeHeight,
    lastImeHeight: effectiveLastImeHeight,
    safeBottom: computed(() => Math.max(0, props.safeArea().bottom)),
  };

  const composerSheet = ModalSheet(scope, {
    open: composerOpen,
    variant: () => (composerWide() ? 'dialog' : 'bottom-sheet'),
    presentationKey: () => frozenComposer()?.id ?? 0,
    sheetWidth: () => (composerWide() ? composerDialogWidth() : props.width()),
    sheetHeight: () => {
      const h = props.height();
      const wide = composerWide();
      const grid = frozenComposer()?.isEmoteGridOpen?.() === true;
      const baseMax = frozenComposer()?.maxHeight ?? 540;
      if (!wide) {
        const extraGrid = grid ? Math.max(168, effectiveLastImeHeight()) : 0;
        const desired = grid ? 240 + extraGrid : 250;
        return Math.min(
          Math.max(200, h - (grid ? 0 : imeHeight())),
          Math.max(desired, baseMax * 0.5),
        );
      }
      return Math.min(h * 0.86, baseMax);
    },
    bottomInset: () => {
      if (composerWide()) return 0;
      return frozenComposer()?.isEmoteGridOpen?.() === true ? 0 : imeHeight();
    },
    viewportWidth: props.width,
    viewportHeight: props.height,
    palette,
    reduced: forceImmediateReduced,
    interactions: props.interactions,
    showScrim: () => true,
    zIndex: 92,
    onDismiss: () => {
      props.store.dismiss(false);
    },
    children: (_composerScope) =>
      Show({
        when: () => frozenComposer(),
        children: (innerScope, specAcc) =>
          untrack(() =>
            specAcc().render(
              innerScope,
              () => {
                props.store.dismiss(false);
              },
              composerLayoutContext,
            ),
          ),
      }),
  });

  const menuContainer = LimNode(
    {
      style: fixed(screen),
      visual: () => ({
        hit: menuOpen() ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree,
        zIndex: 88,
      }),
      onMountNode: (node) => {
        menuRootNode = node;
      },
      onUnmountNode: () => {
        menuRootNode = null;
      },
    },
    menu.node,
  );

  const dialogContainer = LimNode(
    {
      style: fixed(screen),
      visual: () => ({
        hit: dialogOpen() ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree,
        zIndex: 90,
      }),
      onMountNode: (node) => {
        dialogRootNode = node;
      },
      onUnmountNode: () => {
        dialogRootNode = null;
      },
    },
    dialogSheet.node,
  );

  const composerContainer = LimNode(
    {
      style: fixed(screen),
      visual: () => ({
        hit: composerOpen() ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree,
        zIndex: 92,
      }),
      onMountNode: (node) => {
        composerRootNode = node;
      },
      onUnmountNode: () => {
        composerRootNode = null;
      },
    },
    composerSheet.node,
  );

  const paletteView = CommandPaletteView(scope, {
    open: paletteOpen,
    facts: () => frozenPalette()?.facts ?? EMPTY_PALETTE_FACTS,
    palette,
    interactions: props.interactions,
    reduced: forceImmediateReduced,
    viewportWidth: props.width,
    viewportHeight: props.height,
    onClose: () => {
      props.store.dismiss(false);
    },
    onOpenHelp: () => {
      props.store.openHelp();
    },
    onController: (ctrl) => {
      paletteCtrl = ctrl;
    },
    zIndex: 94,
  });

  const helpView = ShortcutHelpView(scope, {
    open: helpOpen,
    palette,
    interactions: props.interactions,
    reduced: forceImmediateReduced,
    viewportWidth: props.width,
    viewportHeight: props.height,
    onClose: () => {
      props.store.dismiss(false);
    },
    onController: (ctrl) => {
      helpCtrl = ctrl;
    },
    zIndex: 95,
  });

  const paletteContainer = LimNode(
    {
      style: fixed(screen),
      visual: () => ({
        hit: paletteOpen() ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree,
        zIndex: 94,
      }),
      onMountNode: (node) => {
        paletteRootNode = node;
      },
      onUnmountNode: () => {
        paletteRootNode = null;
      },
    },
    paletteView,
  );

  const helpContainer = LimNode(
    {
      style: fixed(screen),
      visual: () => ({
        hit: helpOpen() ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree,
        zIndex: 95,
      }),
      onMountNode: (node) => {
        helpRootNode = node;
      },
      onUnmountNode: () => {
        helpRootNode = null;
      },
    },
    helpView,
  );

  const node: LimChild = [
    menuContainer,
    dialogContainer,
    composerContainer,
    paletteContainer,
    helpContainer,
  ];

  const handleKey = (key: MenuKey): boolean => {
    const kind = untrack(props.store.activeKind);
    if (kind === null) return false;
    if (kind === 'menu') {
      return menu.handleKey(key);
    }
    if (kind === 'palette') {
      return paletteCtrl?.handleKey(key) ?? (key === 'Escape' ? props.store.dismiss(false) : false);
    }
    if (kind === 'help') {
      return helpCtrl?.handleKey(key) ?? (key === 'Escape' ? props.store.dismiss(false) : false);
    }
    if (key === 'Escape') {
      return props.store.dismiss(false);
    }
    if (key === 'Enter' && kind === 'confirm') {
      return triggerSubmit();
    }
    return false;
  };

  return {
    node,
    isOpen: () => untrack(props.store.isOpen),
    activeKind: () => untrack(props.store.activeKind),
    active: () =>
      menu.active() ||
      dialogSheet.active() ||
      composerSheet.active() ||
      (paletteCtrl?.active() ?? false) ||
      (helpCtrl?.active() ?? false),
    isClosing: () =>
      menu.isClosing() ||
      dialogSheet.isClosing() ||
      composerSheet.isClosing() ||
      (paletteCtrl?.isClosing() ?? false) ||
      (helpCtrl?.isClosing() ?? false),
    modalRoot: () => {
      const kind = untrack(props.store.activeKind);
      if (kind === 'menu') return menuRootNode;
      if (kind === 'confirm' || kind === 'input') return dialogRootNode;
      if (kind === 'composer') return composerRootNode;
      if (kind === 'palette') return paletteRootNode;
      if (kind === 'help') return helpRootNode;
      return null;
    },
    handleKey,
    dismiss: (immediate = false) => props.store.dismiss(immediate),
    submit: triggerSubmit,
  };
}
