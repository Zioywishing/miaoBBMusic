/**
 * Application-scoped domain store for the full-screen `Image` lightbox viewer.
 */

import { signal, untrack, type Accessor } from '@lim/signals-runtime';
import type { MenuItemSpec } from '../../components/Menu';
import type { ImageViewerProjection } from '../../contracts/imageViewer';
import type { AnchorBoxTuple, UiIntent } from '../../native/uiIntents';
import type { TsOverlayStore } from '../overlay';

export interface ImageViewerStoreDeps {
  readonly emitIntent: (intent: UiIntent) => void;
  readonly overlay: TsOverlayStore;
}

export interface ImageViewerStore {
  readonly data: Accessor<ImageViewerProjection | null>;
  sync(next: ImageViewerProjection | null | undefined): void;
  step(delta: -1 | 1): void;
  copyLink(): void;
  copyPostLink(): void;
  retryOriginal(): void;
  close(): void;
  openMoreMenu(anchor?: AnchorBoxTuple): void;
  reset(): void;
}

const DEFAULT_ANCHOR: AnchorBoxTuple = [0, 0, 44, 44];

export function createImageViewerStore(deps: ImageViewerStoreDeps): ImageViewerStore {
  const data = signal<ImageViewerProjection | null>(null);

  function step(delta: -1 | 1): void {
    const cur = untrack(data);
    if (cur !== null) {
      const nextIndex = cur.index + delta;
      if (nextIndex < 0 || nextIndex >= cur.count) return;
    }
    deps.emitIntent({ kind: 'imageViewerAction', op: 'step', delta });
  }

  function copyLink(): void {
    deps.emitIntent({ kind: 'imageViewerAction', op: 'copyLink' });
  }

  function copyPostLink(): void {
    deps.emitIntent({ kind: 'imageViewerAction', op: 'copyPostLink' });
  }

  function retryOriginal(): void {
    deps.emitIntent({ kind: 'imageViewerAction', op: 'retryOriginal' });
  }

  function close(): void {
    deps.emitIntent({ kind: 'imageViewerAction', op: 'close' });
  }

  function openMoreMenu(anchor?: AnchorBoxTuple): void {
    const cur = untrack(data);
    if (cur === null) return;

    const items: MenuItemSpec[] = [];
    const actions: Array<() => void> = [];
    const currentSlide = cur.slides[cur.index];

    if (currentSlide?.canCopyOriginal === true) {
      items.push({ key: 'copyLink', label: '复制原图链接', icon: 'copy' });
      actions.push(copyLink);
    }
    if (cur.canCopyPost) {
      items.push({ key: 'copyPostLink', label: '复制动态链接', icon: 'link' });
      actions.push(copyPostLink);
    }
    if (cur.count > 1) {
      const stepGroup = items.length > 0 ? 1 : 0;
      if (cur.index > 0) {
        items.push({
          key: 'prev',
          label: '上一张图片',
          icon: 'chevron-left',
          group: stepGroup,
        });
        actions.push(() => step(-1));
      }
      if (cur.index + 1 < cur.count) {
        items.push({
          key: 'next',
          label: '下一张图片',
          icon: 'chevron',
          group: stepGroup,
        });
        actions.push(() => step(1));
      }
    }

    if (items.length === 0) return;

    deps.overlay.openMenu({
      kind: 'popover',
      items,
      anchor: anchor ?? DEFAULT_ANCHOR,
      onSelect: (index) => {
        actions[index]?.();
      },
    });
  }

  return {
    data,
    sync(next) {
      data(next ?? null);
    },
    step,
    copyLink,
    copyPostLink,
    retryOriginal,
    close,
    openMoreMenu,
    reset() {
      data(null);
    },
  };
}
