/**
 * Pure TS video card menu helper shared across `Home`, `Ranking`, `Search`, and
 * future M5 community feed pages (`Following`, `Space`, `Collection`).
 *
 * Reuses `tileMenuEvent({ op: 'menu', ... })` for option labels/order and hosts
 * both the action menu and block-author confirmation directly in `TsOverlayStore`,
 * refreshing membership state in-place as async host facts arrive.
 */

import type { IconName } from '../../components/icons/lucide';
import type { MenuItemSpec } from '../../components/Menu';
import type { TileMenuFactsProjection } from '../../contracts/sections';
import { emitUiIntent, type AnchorBoxTuple, type UiIntent } from '../../native/uiIntents';
import type { TsOverlayStore } from '../../stores/overlay';
import { tileMenuEvent } from './menu';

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

interface ActiveFeedMenuSession {
  readonly overlay: TsOverlayStore;
  readonly overlayId: number;
  readonly opts: OpenFeedCardMenuOptions;
  readonly hasAuthor: boolean;
  readonly authorMid: string;
}

let hostAuthenticated = false;
let latestFacts: TileMenuFactsProjection | null = null;
let activeSession: ActiveFeedMenuSession | null = null;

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
    authenticated: hostAuthenticated,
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
    const emit = opts.emitIntent ?? emitUiIntent;
    switch (chosen.action) {
      case 'next':
        opts.onQueueNext(vid);
        break;
      case 'enqueue':
        opts.onEnqueue(vid);
        break;
      case 'loginHint':
        emit({ kind: 'run', command: 'ui.loginHint' });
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

export function setFeedMenuAuthenticated(authenticated: boolean): void {
  hostAuthenticated = authenticated;
}

export function resetFeedCardMenuSession(): void {
  activeSession = null;
  latestFacts = null;
}

export function syncFeedCardMenuFacts(facts: TileMenuFactsProjection | null | undefined): void {
  const next = facts ?? null;
  latestFacts = next;
  if (activeSession === null || next === null) return;
  if (next.videoId !== activeSession.opts.target.videoId) return;
  const { items, onSelect } = buildMenuPlan(activeSession.opts, activeSession.hasAuthor, next);
  if (items.length === 0) return;
  const updated = activeSession.overlay.updateMenuItems(activeSession.overlayId, items, onSelect);
  if (!updated) {
    activeSession = null;
  }
}

export function openFeedCardMenu(opts: OpenFeedCardMenuOptions): void {
  const { overlay, target, anchor } = opts;
  const videoId = target.videoId.trim();
  if (overlay === undefined || videoId.length === 0) return;
  const authorMid = target.authorId.trim();
  const hasAuthor = authorMid.length > 0 && authorMid !== '0';
  const { items, onSelect } = buildMenuPlan(opts, hasAuthor, latestFacts);
  if (items.length === 0) return;

  const overlayId = overlay.openMenu({
    kind: 'video',
    items,
    anchor: anchor ?? [0, 0, 44, 44],
    onSelect,
    onDismiss: () => {
      if (activeSession?.overlayId === overlayId) {
        activeSession = null;
      }
    },
  });
  if (overlayId > 0) {
    activeSession = { overlay, overlayId, opts, hasAuthor, authorMid };
    opts.onQueryFacts(videoId);
  }
}
