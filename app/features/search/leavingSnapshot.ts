/**
 * Shared Search bar metrics and non-interactive leaving discovery snapshot view,
 * consumed by both `pages/Search` and `layouts/SearchTransitionOverlay` without
 * violating page-ownership boundaries.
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
import { Card, Column, Divider, Grid, Icon, Row, Text } from '../../components';
import type { ReturningSearchDiscoverySnapshot } from '../../stores/chrome';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../../theme/tokens';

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

const SEARCH_MOBILE_BREAKPOINT = 600;

export interface LeavingDiscoverySnapshotViewProps {
  readonly snapshot: Accessor<ReturningSearchDiscoverySnapshot>;
  readonly viewportWidth: Accessor<number>;
  readonly barWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
}

/**
 * Lightweight non-interactive leaving discovery snapshot rendered inside
 * `SearchTransitionOverlay` during Idle search exit (`searchBodyShift (+16dp)` + `searchBodyAlpha`).
 */
export function LeavingDiscoverySnapshotView(
  scope: Scope,
  props: LeavingDiscoverySnapshotViewProps,
): LimChild {
  const t = taffy();
  const isMobile = computed(() => props.viewportWidth() <= SEARCH_MOBILE_BREAKPOINT);
  const suggestions = computed<readonly string[]>(() =>
    (props.snapshot().suggestions ?? []).slice(0, 5),
  );
  const history = computed<readonly string[]>(() =>
    (props.snapshot().history ?? []).slice(0, isMobile() ? 4 : 6),
  );
  const hot = computed(() => (props.snapshot().hot ?? []).slice(0, 10));

  const showSuggestions = computed(() => suggestions().length > 0);
  const showHistory = computed(() => !showSuggestions() && history().length > 0);
  const showHot = computed(() => !showSuggestions() && hot().length > 0);

  return Column(
    scope,
    {
      width: props.barWidth,
      gap: 12,
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Show({
      when: showSuggestions,
      children: (sugScope) =>
        Card(
          sugScope,
          {
            palette: props.palette,
            radius: fixed(20),
            outlined: fixed(true),
            padding: fixed(7),
            style: fixed({ size: { width: t.Dimension.percent(1) }, flexShrink: 0 }),
          },
          Column(
            sugScope,
            { width: '100%', gap: 2.5, shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
            For({
              each: () => suggestions().map((term, idx) => ({ idx, term })),
              key: (entry) => `leaving-sug:${entry.idx}:${entry.term}`,
              children: (rowScope, entry) =>
                Row(
                  rowScope,
                  {
                    width: '100%',
                    height: 40,
                    align: 'center',
                    gap: 10.4,
                    padding: { left: 12, right: 12 },
                    shrink: 0,
                    visual: fixed({ hit: HitMode.IgnoreSubtree }),
                  },
                  Icon(rowScope, {
                    name: fixed('search'),
                    size: fixed(14.4),
                    color: () => color4f(props.palette().muted),
                  }),
                  Text(rowScope, {
                    text: () => entry().term,
                    fontSize: fixed(13.76),
                    color: () => color4f(props.palette().ink),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                    style: fixed({
                      flexGrow: 1,
                      flexShrink: 1,
                      minSize: { width: t.Dimension.length(0) },
                    }),
                  }),
                ),
            }),
          ),
        ),
    }),
    Show({
      when: showHistory,
      children: (histScope) =>
        Card(
          histScope,
          {
            palette: props.palette,
            radius: fixed(20),
            outlined: fixed(true),
            style: fixed({
              size: { width: t.Dimension.percent(1) },
              flexShrink: 0,
              padding: { bottom: t.LengthPercentage.length(6) },
            }),
          },
          Row(
            histScope,
            {
              width: '100%',
              align: 'center',
              justify: 'between',
              padding: { left: 18, right: 18, top: 2, bottom: 0 },
              minHeight: HIT_TARGET_MIN,
              shrink: 0,
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Text(histScope, {
              text: fixed(SEARCH_HISTORY_HEADING),
              fontSize: fixed(14),
              fontWeight: fixed(600),
              color: () => color4f(props.palette().ink),
              maxLines: fixed(1),
            }),
            Text(histScope, {
              text: fixed(SEARCH_HISTORY_CLEAR),
              fontSize: fixed(13),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
            }),
          ),
          Divider(histScope, { palette: props.palette, inset: fixed(14) }),
          Column(
            histScope,
            { width: '100%', shrink: 0, visual: fixed({ hit: HitMode.IgnoreSubtree }) },
            For({
              each: () => history().map((term, idx) => ({ idx, term })),
              key: (entry) => `leaving-hist:${entry.idx}:${entry.term}`,
              children: (rowScope, entry) =>
                Row(
                  rowScope,
                  {
                    width: '100%',
                    height: 48,
                    align: 'center',
                    gap: 14,
                    padding: { left: 18, right: 18 },
                    shrink: 0,
                    visual: fixed({ hit: HitMode.IgnoreSubtree }),
                  },
                  Icon(rowScope, {
                    name: fixed('history'),
                    size: fixed(16),
                    color: () => color4f(props.palette().muted),
                  }),
                  Text(rowScope, {
                    text: () => entry().term,
                    fontSize: fixed(15),
                    color: () => color4f(props.palette().ink),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                    style: fixed({
                      flexGrow: 1,
                      flexShrink: 1,
                      minSize: { width: t.Dimension.length(0) },
                    }),
                  }),
                ),
            }),
          ),
        ),
    }),
    Show({
      when: showHot,
      children: (hotScope) =>
        Column(
          hotScope,
          {
            width: '100%',
            gap: 10,
            shrink: 0,
            padding: { top: 8 },
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Row(
            hotScope,
            {
              width: '100%',
              align: 'center',
              gap: 6,
              padding: { left: 2 },
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Icon(hotScope, {
              name: fixed('ranking'),
              size: fixed(14.4),
              color: () => color4f(props.palette().muted),
            }),
            Text(hotScope, {
              text: fixed(SEARCH_HOT_HEADING),
              fontSize: fixed(13.1),
              fontWeight: fixed(600),
              color: () => color4f(props.palette().muted),
              maxLines: fixed(1),
            }),
          ),
          Card(
            hotScope,
            {
              palette: props.palette,
              radius: fixed(16),
              outlined: fixed(true),
              padding: () => (isMobile() ? 6 : 9),
              style: fixed({ size: { width: t.Dimension.percent(1) }, flexShrink: 0 }),
            },
            Grid(
              hotScope,
              {
                columns: () => (isMobile() ? 1 : 2),
                columnGap: 8,
                rowGap: 2.5,
                width: '100%',
                visual: fixed({ hit: HitMode.IgnoreSubtree }),
              },
              For({
                each: hot,
                key: (item) => `leaving-hot:${item.rank}:${item.keyword}`,
                children: (itemScope, item) =>
                  Row(
                    itemScope,
                    {
                      width: '100%',
                      height: 42,
                      align: 'center',
                      gap: 10,
                      padding: { left: 10, right: 10 },
                      visual: fixed({ hit: HitMode.IgnoreSubtree }),
                    },
                    Text(itemScope, {
                      text: () => String(item().rank),
                      fontSize: fixed(12.5),
                      fontWeight: () => (item().rank > 0 && item().rank <= 3 ? 600 : 400),
                      color: () =>
                        color4f(
                          item().rank > 0 && item().rank <= 3
                            ? props.palette().accent
                            : props.palette().muted,
                        ),
                      align: fixed('center'),
                      maxLines: fixed(1),
                      style: fixed({ flexShrink: 0, size: { width: t.Dimension.length(20) } }),
                    }),
                    Text(itemScope, {
                      text: () => item().showName || item().keyword,
                      fontSize: fixed(13.5),
                      color: () => color4f(props.palette().ink),
                      maxLines: fixed(1),
                      ellipsis: fixed(true),
                      style: fixed({
                        flexGrow: 1,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                    }),
                  ),
              }),
            ),
          ),
        ),
    }),
  );
}
