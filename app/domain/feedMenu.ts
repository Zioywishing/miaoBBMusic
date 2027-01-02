/**
 * Pure TS video card menu helper shared across `Home`, `Ranking`, `Search`, and
 * future M5 community feed pages (`Following`, `Space`, `Collection`).
 *
 * Reuses `tileMenuEvent({ op: 'menu', ... })` for option labels/order and hosts
 * both the action menu and block-author confirmation directly in `TsOverlayStore`,
 * refreshing membership state in-place as async host facts arrive.
 */

import type { IconName } from '../components/icons/lucide';
import type { MenuItemSpec } from '../components/Menu';
import type { TileMenuFactsProjection } from '../contracts/sections';
import type { AnchorBoxTuple, UiIntent } from '../native/uiIntents';
import type { TsOverlayStore } from '../stores/overlay';
import { tileMenuEvent } from './tileMenu';

export interface FeedCardMenuTarget {
  readonly videoId: string;
  readonly aid?: number | null | undefined;
  readonly author: string;
  readonly authorId: string;
}

export interface OpenFeedCardMenuOptions {
  readonly overlay: TsOverlayStore | undefined;
  readonly target: FeedCardMenuTarget;
  readonly queueVisible: boolean;
  readonly anchor?: AnchorBoxTuple | undefined;
  readonly emitIntent?: ((intent: UiIntent) => void) | undefined;
  readonly onQueryFacts: (videoId: string) => void;
  readonly onQueueNext: (videoId: string) => void;
  readonly onEnqueue: (videoId: string) => void;
  readonly onAddWatchLater: (videoId: string, aid?: number | null) => void;
  readonly onRemoveWatchLater: (videoId: string, aid?: number | null) => void;
  readonly onOpenAuthor: (mid: string) => void;
  readonly onBlockAuthor: (videoId: string) => void;
  readonly onUnblockAuthor: (videoId: string) => void;
}

function menuItemStyle(action: string): {
  readonly icon: IconName;
  readonly group: number;
  readonly danger?: boolean;
} {
  switch (action) {
    case 'next':
      return { icon: 'queue-next', group: 0 };
    case 'enqueue':
      return { icon: 'list-plus', group: 0 };
    case 'add':
    case 'remove':
    case 'loginHint':
      return { icon: 'history', group: 0 };
    case 'space':
      return { icon: 'login', group: 1 };
    case 'block':
      return { icon: 'ban', group: 1, danger: true };
    case 'unblock':
      return { icon: 'ban', group: 1 };
    default:
      return { icon: 'more', group: 1 };
  }
}

function buildMenuPlan(
  opts: OpenFeedCardMenuOptions,
  hasAuthor: boolean,
  facts: TileMenuFactsProjection | null,
) {
  const matched = facts !== null && facts.videoId === opts.target.videoId ? facts : null;
  const plan = tileMenuEvent({
    op: 'menu',
    queue: opts.queueVisible,
    author: hasAuthor,
    authenticated: opts.overlay?.feedMenu.authenticated === true,
    present: matched?.inWatchLater ?? null,
    blocked: matched?.isAuthorBlocked ?? null,
    cachedPresent: matched?.cachedPresent ?? null,
    cachedBlocked: matched?.cachedBlocked ?? null,
    laterFailed: matched?.laterFailed === true,
    blockFailed: matched?.blockFailed === true,
  });
  const buttons = 'buttons' in plan ? plan.buttons : [];
  const resolvedAid = matched?.aid ?? opts.target.aid ?? null;
  const items: MenuItemSpec[] = buttons.map((choice) => {
    const style = menuItemStyle(choice.action);
    return {
      key: choice.action,
      label: choice.label,
      icon: style.icon,
      group: style.group,
      selected: choice.active,
      ...(style.danger === true ? { danger: true } : {}),
    };
  });
  const onSelect = (index: number): void => {
    const chosen = buttons[index];
    if (chosen === undefined) return;
    const vid = opts.target.videoId;
    switch (chosen.action) {
      case 'next':
        opts.onQueueNext(vid);
        break;
      case 'enqueue':
        opts.onEnqueue(vid);
        break;
      case 'loginHint':
        if (opts.emitIntent) opts.emitIntent({ kind: 'run', command: 'ui.loginHint' });
        else opts.overlay?.showLoginHint();
        break;
      case 'add':
        opts.onAddWatchLater(vid, resolvedAid);
        break;
      case 'remove':
        opts.onRemoveWatchLater(vid, resolvedAid);
        break;
      case 'space': {
        const mid = opts.target.authorId.trim();
        if (mid.length > 0 && mid !== '0') {
          opts.onOpenAuthor(mid);
        }
        break;
      }
      case 'block': {
        const prefix = chosen.confirmPrefix ?? '屏蔽「';
        const suffix = chosen.confirmSuffix ?? '」？';
        const author = opts.target.author.trim() || `UID ${opts.target.authorId.trim()}`;
        opts.overlay?.openConfirm({
          message: `${prefix}${author}${suffix}`,
          danger: true,
          onConfirm: () => {
            opts.onBlockAuthor(vid);
          },
        });
        break;
      }
      case 'unblock':
        opts.onUnblockAuthor(vid);
        break;
    }
  };
  return { items, onSelect };
}

export function setFeedMenuAuthenticated(
  overlay: TsOverlayStore | undefined,
  authenticated: boolean,
): void {
  if (overlay) overlay.feedMenu.authenticated = authenticated;
}

export function resetFeedCardMenuSession(overlay: TsOverlayStore | undefined): void {
  if (!overlay) return;
  overlay.feedMenu.refresh = null;
  overlay.feedMenu.facts = null;
}

export function syncFeedCardMenuFacts(
  overlay: TsOverlayStore,
  facts: TileMenuFactsProjection | null | undefined,
): void {
  overlay.feedMenu.facts = facts ?? null;
  if (facts) overlay.feedMenu.refresh?.(facts);
}

export function openFeedCardMenu(opts: OpenFeedCardMenuOptions): void {
  const { overlay, target, anchor } = opts;
  const videoId = target.videoId.trim();
  if (overlay === undefined || videoId.length === 0) return;
  const authorMid = target.authorId.trim();
  const hasAuthor = authorMid.length > 0 && authorMid !== '0';
  const { items, onSelect } = buildMenuPlan(opts, hasAuthor, overlay.feedMenu.facts);
  if (items.length === 0) return;

  const overlayId = overlay.openMenu({
    kind: 'video',
    items,
    anchor: anchor ?? [0, 0, 44, 44],
    onSelect,
  });
  if (overlayId > 0) {
    overlay.feedMenu.refresh = (facts) => {
      if (facts.videoId !== videoId) return;
      const plan = buildMenuPlan(opts, hasAuthor, facts);
      if (plan.items.length) overlay.updateMenuItems(overlayId, plan.items, plan.onSelect);
    };
    opts.onQueryFacts(videoId);
  }
}
