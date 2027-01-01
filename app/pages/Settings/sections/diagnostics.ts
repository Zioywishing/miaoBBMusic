import {
  Match,
  Show,
  Switch as ControlSwitch,
  computed,
  fixed,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { taffy } from '@lim/ui-core';
import {
  Button,
  Card,
  Column,
  Divider,
  Flex,
  PillButton,
  Row,
  Skeleton,
  Text,
} from '../../../components';
import { HIT_TARGET_MIN, RADIUS, TYPOGRAPHY, color4f } from '../../../theme/tokens';
import {
  UnavailableRetryRow,
  isCompactWidth,
  isStackedWidth,
  isTouchMode,
  type SettingsSectionRenderCtx,
} from './shared';

function DiagnosticsSkeletonView(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const isStacked = computed(() => isStackedWidth(ctx.width()));
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const labelWidths = [76, 68, 92, 88] as const;
  const valueWidths = [140, 110, 160, 200] as const;

  return Column(
    scope,
    {
      width: ctx.contentWidth,
      gap: 12,
      shrink: 0,
    },
    Card(
      scope,
      {
        palette: ctx.palette,
        background: () => ctx.palette().soft,
        width: ctx.contentWidth,
        radius: RADIUS.thumb,
        padding: { top: 4, bottom: 4 },
        style: fixed({ flexShrink: 0 }),
      },
      Column(
        scope,
        { width: '100%' },
        ...labelWidths.map((lw, i) =>
          Flex(
            scope,
            {
              width: '100%',
              direction: () => (isStacked() ? 'column' : 'row'),
              align: () => (isStacked() ? 'start' : 'center'),
              justify: 'between',
              gap: 8,
              minHeight: () => (isStacked() ? 54 : 38),
              padding: { left: 14, right: 14, top: 8, bottom: 8 },
              shrink: 0,
              style: fixed({ position: t.Position.Relative }),
            },
            i > 0
              ? Divider(scope, { palette: ctx.palette, position: 'absoluteTop', inset: fixed(14) })
              : null,
            Skeleton(scope, {
              width: fixed(lw),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(ctx.palette().surface),
            }),
            Skeleton(scope, {
              width: () => Math.min(valueWidths[i]!, Math.max(60, ctx.contentWidth() - 140)),
              height: fixed(13),
              radius: fixed(6),
              color: () => color4f(ctx.palette().surface),
            }),
          ),
        ),
      ),
    ),
    Skeleton(scope, {
      width: fixed(118),
      height: () => (isCompact() ? 40 : 36),
      radius: fixed(20),
      color: () => color4f(ctx.palette().soft),
    }),
    Skeleton(scope, {
      width: () => Math.min(280, ctx.contentWidth() * 0.68),
      height: fixed(12),
      radius: fixed(6),
      color: () => color4f(ctx.palette().soft),
    }),
  );
}

export function SettingsDiagnosticsSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const isStacked = computed(() => isStackedWidth(ctx.width()));
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const isTouch = computed(() => isTouchMode(ctx.width(), ctx.store.coarse()));

  return ControlSwitch({
    fallback: (errScope) => UnavailableRetryRow(errScope, '暂时无法读取诊断信息，请重试。', ctx),
    children: [
      Match({
        when: ctx.store.diagnosticsView,
        children: (readyScope, view) => {
          const checkDisabled = computed(() => view().checking || ctx.store.pending());
          const checkLabel = computed(() => (view().checking ? '检查中…' : '检查更新'));

          return Column(
            readyScope,
            {
              width: ctx.contentWidth,
              gap: 14,
              shrink: 0,
            },
            Card(
              readyScope,
              {
                palette: ctx.palette,
                background: () => ctx.palette().soft,
                width: ctx.contentWidth,
                radius: RADIUS.thumb,
                padding: { top: 4, bottom: 4 },
                style: fixed({ flexShrink: 0 }),
              },
              Column(
                readyScope,
                { width: '100%' },
                Row(
                  readyScope,
                  {
                    width: '100%',
                    minHeight: () => (isTouch() ? 48 : 38),
                    align: 'center',
                    justify: 'between',
                    gap: 10,
                    padding: { left: 14, right: 14, top: 7, bottom: 7 },
                    shrink: 0,
                  },
                  Flex(
                    readyScope,
                    {
                      grow: 1,
                      shrink: 1,
                      minWidth: 0,
                      direction: () => (isStacked() ? 'column' : 'row'),
                      align: () => (isStacked() ? 'start' : 'center'),
                      justify: 'between',
                      gap: () => (isStacked() ? 3 : 12),
                    },
                    Text(readyScope, {
                      text: () => view().rows[0][0],
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(400),
                      color: () => color4f(ctx.palette().muted),
                      maxLines: fixed(1),
                      style: fixed({ flexShrink: 0 }),
                    }),
                    Text(readyScope, {
                      text: () => view().rows[0][1],
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(400),
                      color: () => color4f(ctx.palette().ink),
                      align: () => (isStacked() ? 'left' : 'right'),
                      style: fixed({
                        flexGrow: 1,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                    }),
                  ),
                  PillButton(readyScope, {
                    label: checkLabel,
                    variant: fixed('outlined'),
                    height: () => (isTouch() ? HIT_TARGET_MIN : 30),
                    hitHeight: () => (isTouch() ? HIT_TARGET_MIN : 30),
                    minWidth: () => (isTouch() ? HIT_TARGET_MIN : 68),
                    paddingX: fixed(12),
                    fontSize: fixed(TYPOGRAPHY.caption),
                    fontWeight: fixed(500),
                    disabled: checkDisabled,
                    palette: ctx.palette,
                    reduced: ctx.reduced,
                    interactions: ctx.interactions,
                    pressInScroll: true,
                    onClick: () => ctx.store.checkUpdate(),
                  }),
                ),
                ...([1, 2, 3] as const).map((idx) =>
                  Flex(
                    readyScope,
                    {
                      width: '100%',
                      minHeight: 38,
                      direction: () => (isStacked() ? 'column' : 'row'),
                      align: () => (isStacked() ? 'start' : 'center'),
                      justify: 'between',
                      gap: () => (isStacked() ? 3 : 16),
                      padding: { left: 14, right: 14, top: 7, bottom: 7 },
                      shrink: 0,
                      style: fixed({ position: t.Position.Relative }),
                    },
                    Divider(readyScope, {
                      palette: ctx.palette,
                      position: 'absoluteTop',
                      inset: fixed(14),
                    }),
                    Text(readyScope, {
                      text: () => view().rows[idx][0],
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(400),
                      color: () => color4f(ctx.palette().muted),
                      maxLines: fixed(1),
                      style: fixed({ flexShrink: 0 }),
                    }),
                    Text(readyScope, {
                      text: () => view().rows[idx][1],
                      fontSize: fixed(TYPOGRAPHY.caption),
                      fontWeight: fixed(400),
                      color: () => color4f(ctx.palette().ink),
                      align: () => (isStacked() ? 'left' : 'right'),
                      style: fixed({
                        flexGrow: 1,
                        flexShrink: 1,
                        minSize: { width: t.Dimension.length(0) },
                      }),
                    }),
                  ),
                ),
              ),
            ),
            Show({
              when: () => (view().hasSummary ? true : false),
              children: (copyScope) =>
                Row(
                  copyScope,
                  { justify: 'start', shrink: 0 },
                  Button(copyScope, {
                    variant: 'secondary',
                    label: fixed('复制诊断摘要'),
                    fontSize: fixed(TYPOGRAPHY.caption),
                    minHitHeight: 36,
                    style: () => ({
                      minSize: { height: t.Dimension.length(isCompact() ? 40 : 36) },
                    }),
                    disabled: ctx.store.pending,
                    palette: ctx.palette,
                    interactions: ctx.interactions,
                    reduced: ctx.reduced,
                    pressInScroll: true,
                    onClick: () => ctx.store.copyDiagnostics(),
                  }),
                ),
            }),
            Text(readyScope, {
              text: () => view().note,
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(400),
              color: () => color4f(ctx.palette().muted),
            }),
          );
        },
      }),
      Match({
        when: ctx.store.loading,
        children: (skelScope) => DiagnosticsSkeletonView(skelScope, ctx),
      }),
    ],
  });
}
