/**
 * Pure TS library video card menu builder & confirm dispatcher shared across
 * `FavoritesStore`, `HistoryStore`, and `WatchLaterStore`.
 *
 * Reuses `tileMenuEvent({ op: 'library', ... })` so option labels and ordering stay
 * 1:1 with the canonical menu policy, while hosting menu/confirm overlays strictly in
 * `TsOverlayStore` without round-tripping menu assembly through Rust.
 */

import type { IconName } from '../../components/icons/lucide';
import type { MenuItemSpec } from '../../components/Menu';
import type { LibraryVideoItemProjection } from '../../contracts/library';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import type { TsOverlayStore } from '../../stores/overlay';
import { tileMenuEvent } from './menu';

export type LibraryCardMenuSource = 'local' | 'cloud' | 'later' | 'history';
export type LibraryCardMenuRemoval = 'none' | 'folder' | 'localHistory' | 'cloudHistory' | 'later';

export function canOpenLibraryAuthor(
  item: Pick<LibraryVideoItemProjection, 'unavailable' | 'business' | 'authorId'>,
  source: LibraryCardMenuSource,
): boolean {
  const isLive = source === 'history' && item.business === 'live';
  const mid = item.authorId.trim();
  return (
    !isLive &&
    !item.unavailable &&
    mid.length > 0 &&
    mid !== '0' &&
    item.business !== 'pgc' &&
    source !== 'local'
  );
}

export function hasLibraryCardMenu(
  item: Pick<
    LibraryVideoItemProjection,
    'unavailable' | 'canRemove' | 'canPlay' | 'canOrganize' | 'authorId'
  >,
): boolean {
  if (item.unavailable) {
    return item.canRemove;
  }
  const mid = item.authorId.trim();
  return item.canPlay || item.canOrganize || item.canRemove || (mid.length > 0 && mid !== '0');
}

export function confirmLibraryVideoRemove(
  overlay: TsOverlayStore | undefined,
  source: LibraryCardMenuSource,
  remove: LibraryCardMenuRemoval,
  onConfirm: () => void,
): void {
  const confirm = deleteConfirmSpec(source, remove);
  if (overlay !== undefined && confirm !== null) {
    overlay.openConfirm({
      ...confirm,
      danger: true,
      onConfirm,
    });
  } else {
    onConfirm();
  }
}

export interface OpenLibraryCardMenuOptions {
  readonly overlay: TsOverlayStore | undefined;
  readonly item: LibraryVideoItemProjection;
  readonly source: LibraryCardMenuSource;
  readonly remove: LibraryCardMenuRemoval;
  readonly queueVisible: boolean;
  readonly anchor?: AnchorBoxTuple | undefined;
  readonly onQueueNext?: (() => void) | undefined;
  readonly onEnqueue?: (() => void) | undefined;
  readonly onAddWatchLater?: (() => void) | undefined;
  readonly onOpenAuthor?: (() => void) | undefined;
  readonly onBlockAuthor?: (() => void) | undefined;
  readonly onOrganize?: ((mode: 'move' | 'copy') => void) | undefined;
  readonly onRemove?: (() => void) | undefined;
}

interface DeleteConfirmSpec {
  readonly title: string;
  readonly message: string;
  readonly confirmLabel: string;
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
      return { icon: 'history', group: 0 };
    case 'space':
      return { icon: 'login', group: 1 };
    case 'block':
      return { icon: 'ban', group: 1, danger: true };
    case 'move':
      return { icon: 'move', group: 2 };
    case 'copy':
      return { icon: 'copy', group: 2 };
    default:
      return { icon: 'trash', group: 3, danger: true };
  }
}

function deleteConfirmSpec(
  source: LibraryCardMenuSource,
  remove: LibraryCardMenuRemoval,
): DeleteConfirmSpec | null {
  if (remove === 'folder') {
    if (source === 'local') {
      return {
        title: '从收藏夹移除',
        message: '从当前收藏夹移除这个视频？',
        confirmLabel: '移除',
      };
    }
    return {
      title: '移出此收藏夹',
      message: '将视频从这个 B 站收藏夹中移除？',
      confirmLabel: '移除',
    };
  }
  if (remove === 'cloudHistory') {
    return {
      title: '删除云端历史',
      message: '从 B 站云端历史中移除这条记录？',
      confirmLabel: '删除',
    };
  }
  return null;
}

export function openLibraryCardMenu(opts: OpenLibraryCardMenuOptions): void {
  const { overlay, item, source, remove, queueVisible, anchor } = opts;
  if (overlay === undefined) {
    return;
  }

  const playable = !item.unavailable && item.canPlay;
  const authorId = item.authorId.trim();
  const hasAuthor = !item.unavailable && authorId.length > 0 && authorId !== '0';
  const organize = !item.unavailable && item.canOrganize;
  const effectiveRemove: LibraryCardMenuRemoval = item.canRemove ? remove : 'none';

  const plan = tileMenuEvent({
    op: 'library',
    source,
    playable,
    queue: queueVisible,
    author: hasAuthor,
    organize,
    remove: effectiveRemove,
  });

  const choices = 'items' in plan ? plan.items : [];
  if (choices.length === 0) {
    return;
  }

  const items: MenuItemSpec[] = choices.map((choice) => {
    const style = menuItemStyle(choice.action);
    return {
      key: choice.action,
      label: choice.label,
      icon: style.icon,
      group: style.group,
      ...(style.danger === true ? { danger: true } : {}),
    };
  });

  overlay.openMenu({
    kind: 'video',
    items,
    anchor: anchor ?? [0, 0, 44, 44],
    onSelect: (index) => {
      const chosen = choices[index];
      if (chosen === undefined) return;
      switch (chosen.action) {
        case 'next':
          opts.onQueueNext?.();
          break;
        case 'enqueue':
          opts.onEnqueue?.();
          break;
        case 'add':
          opts.onAddWatchLater?.();
          break;
        case 'space':
          opts.onOpenAuthor?.();
          break;
        case 'block': {
          const prefix = chosen.confirmPrefix ?? '屏蔽「';
          const suffix = chosen.confirmSuffix ?? '」？';
          overlay.openConfirm({
            message: `${prefix}${item.author}${suffix}`,
            danger: true,
            onConfirm: () => {
              opts.onBlockAuthor?.();
            },
          });
          break;
        }
        case 'move':
          opts.onOrganize?.('move');
          break;
        case 'copy':
          opts.onOrganize?.('copy');
          break;
        case 'delete': {
          const confirm = deleteConfirmSpec(source, effectiveRemove);
          if (confirm !== null) {
            overlay.openConfirm({
              ...confirm,
              danger: true,
              onConfirm: () => {
                opts.onRemove?.();
              },
            });
          } else {
            opts.onRemove?.();
          }
          break;
        }
      }
    },
  });
}
