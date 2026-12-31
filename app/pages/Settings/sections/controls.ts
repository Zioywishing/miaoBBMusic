import {
  Match,
  Switch as ControlSwitch,
  computed,
  fixed,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { taffy } from '@lim/ui-core';
import { A11yRole } from '@lim/signals-widgets';
import { Button, Card, Column, Divider, Flex, Row, Skeleton, Text } from '../../../components';
import type { AllowedSettingSelectKey } from '../../../native/uiIntents';
import { isKnownSelectKey } from '../../../stores/settings';
import { RADIUS, TYPOGRAPHY, color4f } from '../../../theme/tokens';
import type { Fields } from '../../../utils/scalars';
import { controlRows } from '../controls';
import { content, playback, shortcuts } from '../definitions';
import {
  SettingsSectionCard,
  SettingsSelectRow,
  SettingsToggleRow,
  isCompactWidth,
  isTouchMode,
  type SettingsSectionRenderCtx,
} from './shared';

export function SettingsControlsSection(
  scope: Scope,
  ctx: SettingsSectionRenderCtx,
  kind: 'content' | 'playback',
): LimChild {
  const keys = kind === 'content' ? Object.keys(content) : Object.keys(playback);
  const controlH = computed(() => (isTouchMode(ctx.width(), ctx.store.coarse()) ? 44 : 36));

  const resolvedRows = computed(() => {
    const rows = controlRows(keys, ctx.store.values() as Fields, null, false);
    const map = new Map<string, (typeof rows)[number]>();
    for (let i = 0; i < keys.length; i++) {
      const k = keys[i];
      const r = rows[i];
      if (k !== undefined && r !== undefined) {
        map.set(k, r);
      }
    }
    return map;
  });

  const rowNodes = keys.map((key, index) => {
    const rowAccessor = computed(() => resolvedRows().get(key));
    const title = () => rowAccessor()?.title ?? key;
    const hint = () => rowAccessor()?.hint ?? '';

    if (isKnownSelectKey(key)) {
      const selectKey: AllowedSettingSelectKey = key;
      const selectLabel = computed(() => {
        const ctrl = rowAccessor()?.control;
        return ctrl?.kind === 'select' ? ctrl.label : '请选择';
      });
      const initialTitle =
        kind === 'playback' && Object.prototype.hasOwnProperty.call(playback, key)
          ? playback[key as keyof typeof playback][0]
          : key;

      return SettingsSelectRow(scope, ctx, {
        title,
        hint,
        selectLabel,
        a11yLabel: initialTitle,
        showTopDivider: index > 0,
        controlHeight: controlH,
        onSelect: (anchor) => ctx.store.openSelectMenu(selectKey, anchor),
      });
    }

    const checked = computed<boolean>(() => {
      const ctrl = rowAccessor()?.control;
      return ctrl?.kind === 'toggle' ? ctrl.on : false;
    });
    const depDisabled = computed<boolean>(() => {
      const ctrl = rowAccessor()?.control;
      return ctrl?.kind === 'toggle' ? ctrl.patch === null : true;
    });

    return SettingsToggleRow(scope, ctx, {
      title,
      hint,
      checked,
      depDisabled,
      showTopDivider: index > 0,
      onChange: (next) => ctx.store.updateSetting(key, next),
    });
  });

  return SettingsSectionCard(scope, ctx, ...rowNodes);
}

export function SettingsStorageSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const cacheRow = computed(
    () =>
      controlRows(
        ['cache'],
        ctx.store.values() as Fields,
        ctx.store.cacheLabel(),
        ctx.store.loading(),
      )[0],
  );
  const clearLabel = computed(() => {
    const ctrl = cacheRow()?.control;
    return ctrl?.kind === 'cache' ? ctrl.label : '清理缓存';
  });
  const retryLabel = computed(() => {
    const ctrl = cacheRow()?.control;
    return ctrl?.kind === 'cache' ? ctrl.retry : null;
  });

  return SettingsSectionCard(
    scope,
    ctx,
    Row(
      scope,
      {
        width: '100%',
        minHeight: () => (isCompact() ? 60 : 56),
        align: 'center',
        justify: 'between',
        gap: 16,
        padding: () => ({
          top: 12,
          bottom: 12,
          left: isCompact() ? 14 : 16,
          right: isCompact() ? 14 : 16,
        }),
      },
      Text(scope, {
        text: () => cacheRow()?.title ?? '本地缓存',
        fontSize: fixed(TYPOGRAPHY.label),
        fontWeight: fixed(500),
        color: () => color4f(ctx.palette().ink),
        maxLines: fixed(1),
      }),
      Row(
        scope,
        {
          align: 'center',
          gap: 8,
          shrink: 0,
        },
        ControlSwitch({
          fallback: (skelScope) =>
            Skeleton(skelScope, {
              width: fixed(72),
              height: fixed(14),
              radius: fixed(6),
              color: () => color4f(ctx.palette().soft),
            }),
          children: [
            Match({
              when: () => ctx.store.cacheLabel(),
              children: (valScope, label) =>
                Text(valScope, {
                  text: label,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(400),
                  color: () => color4f(ctx.palette().muted),
                  maxLines: fixed(1),
                }),
            }),
            Match({
              when: () => retryLabel(),
              children: (retryScope, text) =>
                Button(retryScope, {
                  variant: 'secondary',
                  label: text,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  minHitHeight: 36,
                  style: () => ({
                    minSize: { height: t.Dimension.length(isCompact() ? 40 : 36) },
                  }),
                  palette: ctx.palette,
                  interactions: ctx.interactions,
                  reduced: ctx.reduced,
                  pressInScroll: true,
                  onClick: () => ctx.store.refresh(),
                }),
            }),
          ],
        }),
        Button(scope, {
          variant: 'secondary',
          label: clearLabel,
          fontSize: fixed(TYPOGRAPHY.caption),
          minHitHeight: 36,
          style: () => ({
            minSize: { height: t.Dimension.length(isCompact() ? 40 : 36) },
          }),
          disabled: () => ctx.store.cacheLabel() === null || ctx.store.pending(),
          palette: ctx.palette,
          interactions: ctx.interactions,
          reduced: ctx.reduced,
          pressInScroll: true,
          onClick: () => ctx.store.clearCache(),
        }),
      ),
    ),
  );
}

export function SettingsBackupSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();
  const isCompact = computed(() => isCompactWidth(ctx.width()));
  const backupRow = controlRows(['backup'], {}, null, false)[0];
  const title = backupRow?.title ?? '备份与迁移';
  const hint =
    backupRow?.hint ??
    '备份或合并导入本地收藏夹与片段书签 (.miaobili.json / \u200b.miaomusic.json)';
  const importLabel =
    backupRow?.control.kind === 'backup' ? backupRow.control.importLabel : '导入备份';
  const exportLabel =
    backupRow?.control.kind === 'backup' ? backupRow.control.exportLabel : '导出备份';

  return SettingsSectionCard(
    scope,
    ctx,
    Flex(
      scope,
      {
        width: '100%',
        direction: () => (isCompact() ? 'column' : 'row'),
        align: () => (isCompact() ? 'stretch' : 'center'),
        justify: 'between',
        gap: () => (isCompact() ? 10 : 16),
        padding: () => ({
          top: 12,
          bottom: 12,
          left: isCompact() ? 14 : 16,
          right: isCompact() ? 14 : 16,
        }),
      },
      Column(
        scope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          gap: 3,
        },
        Text(scope, {
          text: fixed(title),
          fontSize: fixed(TYPOGRAPHY.label),
          fontWeight: fixed(500),
          color: () => color4f(ctx.palette().ink),
        }),
        Text(scope, {
          text: fixed(hint),
          fontSize: fixed(TYPOGRAPHY.micro),
          fontWeight: fixed(400),
          color: () => color4f(ctx.palette().muted),
        }),
      ),
      Row(
        scope,
        {
          gap: 8,
          shrink: 0,
          align: 'center',
        },
        Button(scope, {
          variant: 'secondary',
          label: fixed(importLabel),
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
          onClick: () => ctx.store.importBackup(),
        }),
        Button(scope, {
          variant: 'secondary',
          label: fixed(exportLabel),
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
          onClick: () => ctx.store.exportBackup(),
        }),
      ),
    ),
  );
}

export function SettingsShortcutsSection(scope: Scope, ctx: SettingsSectionRenderCtx): LimChild {
  const t = taffy();

  return Column(
    scope,
    {
      width: ctx.contentWidth,
      gap: 16,
      shrink: 0,
    },
    ...shortcuts.map(([groupTitle, items]) =>
      Column(
        scope,
        {
          width: ctx.contentWidth,
          gap: 6,
          shrink: 0,
        },
        Text(scope, {
          text: fixed(groupTitle),
          fontSize: fixed(TYPOGRAPHY.micro),
          fontWeight: fixed(500),
          color: () => color4f(ctx.palette().muted),
          maxLines: fixed(1),
          a11yRole: fixed(A11yRole.Heading),
          a11yLevel: fixed(3),
        }),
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
            ...items.map(([keyLabel, desc], idx) =>
              Row(
                scope,
                {
                  width: '100%',
                  minHeight: 38,
                  align: 'center',
                  justify: 'between',
                  gap: 12,
                  padding: { left: 12, right: 12, top: 6, bottom: 6 },
                  shrink: 0,
                  style: fixed({ position: t.Position.Relative }),
                },
                idx > 0
                  ? Divider(scope, {
                      palette: ctx.palette,
                      position: 'absoluteTop',
                      inset: fixed(12),
                    })
                  : null,
                Card(
                  scope,
                  {
                    palette: ctx.palette,
                    background: () => ctx.palette().surface,
                    outlined: true,
                    radius: 6,
                    padding: { left: 7, right: 7, top: 3, bottom: 3 },
                    style: fixed({ flexShrink: 0 }),
                  },
                  Text(scope, {
                    text: fixed(keyLabel),
                    fontSize: fixed(11.5),
                    fontWeight: fixed(400),
                    color: () => color4f(ctx.palette().ink),
                    maxLines: fixed(1),
                  }),
                ),
                Text(scope, {
                  text: fixed(desc),
                  fontSize: fixed(TYPOGRAPHY.caption),
                  fontWeight: fixed(400),
                  color: () => color4f(ctx.palette().muted),
                  align: fixed('right'),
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
      ),
    ),
  );
}
