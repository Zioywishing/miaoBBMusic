/**
 * Shared Search bar layout metrics and minimal legacy leaving discovery fallback.
 *
 * Production Search exit (`SearchTransitionOverlay`) renders the real frozen viewport frame via
 * `leavingSnapshotSlot` (`DrawOp::Image`); `LeavingDiscoverySnapshotView` is retained solely as
 * a lightweight fallback when legacy unit tests omit a frozen snapshot image.
 */

import {
  For,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy } from '@lim/ui-core';
import { Column, Text } from '../../components';
import type { ReturningSearchDiscoverySnapshot } from '../../stores/chrome';
import { color4f, type ThemePalette } from '../../theme/tokens';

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

export interface LeavingDiscoverySnapshotViewProps {
  readonly snapshot: Accessor<ReturningSearchDiscoverySnapshot>;
  readonly viewportWidth: Accessor<number>;
  readonly barWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
}

/**
 * Minimal non-interactive fallback rendered only when `leavingSnapshotSlot` is null and a
 * legacy `leavingDiscovery` payload is provided.
 */
export function LeavingDiscoverySnapshotView(
  scope: Scope,
  props: LeavingDiscoverySnapshotViewProps,
): LimChild {
  const t = taffy();
  const suggestions = computed<readonly string[]>(() =>
    (props.snapshot().suggestions ?? []).slice(0, 5),
  );
  const history = computed<readonly string[]>(() => (props.snapshot().history ?? []).slice(0, 6));
  const hot = computed(() => (props.snapshot().hot ?? []).slice(0, 10));

  const showSuggestions = computed(() => suggestions().length > 0);
  const showHistory = computed(() => !showSuggestions() && history().length > 0);
  const showHot = computed(() => !showSuggestions() && hot().length > 0);

  return Column(
    scope,
    {
      width: props.barWidth,
      gap: 8,
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Show({
      when: showSuggestions,
      children: (sugScope) =>
        Column(
          sugScope,
          { width: '100%', gap: 4, shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
          For({
            each: () => suggestions().map((term, idx) => ({ idx, term })),
            key: (entry) => `leaving-sug:${entry.idx}:${entry.term}`,
            children: (rowScope, entry) =>
              Text(rowScope, {
                text: () => entry().term,
                fontSize: fixed(13.76),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({ size: { width: t.Dimension.percent(1) } }),
              }),
          }),
        ),
    }),
    Show({
      when: showHistory,
      children: (histScope) =>
        Column(
          histScope,
          { width: '100%', gap: 4, shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
          For({
            each: () => history().map((term, idx) => ({ idx, term })),
            key: (entry) => `leaving-hist:${entry.idx}:${entry.term}`,
            children: (rowScope, entry) =>
              Text(rowScope, {
                text: () => entry().term,
                fontSize: fixed(15),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({ size: { width: t.Dimension.percent(1) } }),
              }),
          }),
        ),
    }),
    Show({
      when: showHot,
      children: (hotScope) =>
        Column(
          hotScope,
          { width: '100%', gap: 4, shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
          For({
            each: hot,
            key: (item) => `leaving-hot:${item.rank}:${item.keyword}`,
            children: (itemScope, item) =>
              Text(itemScope, {
                text: () => item().showName || item().keyword,
                fontSize: fixed(13.5),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                style: fixed({ size: { width: t.Dimension.percent(1) } }),
              }),
          }),
        ),
    }),
  );
}
