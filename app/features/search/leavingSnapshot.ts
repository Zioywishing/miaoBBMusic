import { LimNode, type Accessor, type LimChild, type Scope } from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  NodeShapeKind,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';

export const SEARCH_BAR_MAX_WIDTH = 640;
export const SEARCH_BAR_IDLE_HEIGHT = 52;
export const SEARCH_BAR_RESULTS_HEIGHT = 48;
export const SEARCH_BAR_IDLE_GAP = 12;
export const SEARCH_BAR_BACK_WIDTH = 44;
export const SEARCH_BAR_BACK_OFFSET_X = -6;
export const SEARCH_BAR_FONT_SIZE = 16;
export const SEARCH_PLACEHOLDER = '搜索视频、UP 主或粘贴链接';
export const SEARCH_HISTORY_HEADING = '搜索历史';
export const SEARCH_HISTORY_CLEAR = '清空';
export const SEARCH_HOT_HEADING = '热门搜索';

export type ReturningSearchMode = 'idle' | 'results';

export interface ReturningSearchProjection {
  readonly rect: readonly [number, number, number, number];
  readonly leavingRect?: readonly [number, number, number, number] | null | undefined;
  readonly light: boolean;
  readonly query: string;
  readonly mode: ReturningSearchMode;
  readonly draft: string;
  readonly showSubmit: boolean;
  readonly placeholder?: string | undefined;
}

export interface LeavingDiscoverySnapshotViewProps {
  readonly source: SlotHandle<'image'>;
  readonly viewportWidth: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly clipTop: Accessor<number>;
  readonly style: Accessor<TaffyStyle>;
  readonly shift?: SlotHandle<'matrix'>;
  readonly opacity?: SlotHandle<'scalar'>;
}

// The capture already excludes the entire header. Keep the original viewport
// scale and crop only the body so its first row survives the return transition.
export function LeavingDiscoverySnapshotView(
  _scope: Scope,
  props: LeavingDiscoverySnapshotViewProps,
): LimChild {
  return LimNode({
    style: props.style,
    visual: (): VisualSpec => {
      const width = Math.max(1, props.viewportWidth()),
        height = Math.max(1, props.viewportHeight());
      const dst = { x: 0, y: 0, width, height };
      const y = props.clipTop();
      return {
        hit: HitMode.IgnoreSubtree,
        clip: ClipScope.Content,
        ...(props.shift ? { transform: props.shift } : {}),
        ...(props.opacity ? { layer: { opacity: props.opacity } } : {}),
        shape: {
          kind: NodeShapeKind.Rect,
          rect: { x: 0, y, width, height: Math.max(0, height - y) },
        },
        content: [
          {
            op: 'image',
            source: props.source,
            dst,
            sampling: 'linear',
            bounds: { kind: 'Envelope', rect: dst },
          },
        ],
      };
    },
  });
}
