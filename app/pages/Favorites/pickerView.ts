import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  taffy,
  type DrawOp,
  type NodeShape,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Divider,
  Icon,
  IconActionButton,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Spacer,
  Text,
} from '../../components';
import { measureAnchorBox } from '../../native/measureAnchor';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import type { FavoritesPickerRowView } from '../../stores/favorites';
import { HIT_TARGET_MIN, color4f, type ThemePalette } from '../../theme/tokens';
import {
  FAVORITES_FOLDER_SKELETON_INDICES,
  FAVORITES_PICKER_MAX_WIDTH,
  type FavoritesBranchSharedProps,
} from './shared';

const PICKER_SKELETON_RATIOS = [0.58, 0.72, 0.46, 0.64] as const;

interface PickerRowProps {
  readonly row: Accessor<FavoritesPickerRowView>;
  readonly organize: Accessor<boolean>;
  readonly pending: Accessor<boolean>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly onToggle: (anchor: AnchorBoxTuple) => void;
}

function PickerRowView(scope: Scope, props: PickerRowProps): LimChild {
  const t = taffy();
  const isDisabled = computed(() => props.row().disabled || props.pending());
  const isChecked = computed(() => props.row().checked);

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      if (!isDisabled()) {
        props.onToggle(
          measureAnchorBox(handle, pointer, {
            fallbackWidth: 240,
            fallbackHeight: HIT_TARGET_MIN,
          }),
        );
      }
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: props.row().title,
      selected: isChecked(),
      toggled: isChecked(),
      disabled: isDisabled(),
    }),
  });

  const rowStyle = fixed<TaffyStyle>({
    display: t.Display.Flex,
    flexDirection: t.FlexDirection.Row,
    alignItems: t.AlignItems.Center,
    flexShrink: 0,
    gap: { width: t.LengthPercentage.length(10) },
    size: { width: t.Dimension.percent(1), height: t.Dimension.length(HIT_TARGET_MIN) },
    padding: {
      left: t.LengthPercentage.length(10),
      right: t.LengthPercentage.length(12),
    },
  });

  const rowVisual = (): VisualSpec => {
    const p = props.palette();
    const disabled = isDisabled();
    const hovered = !disabled && !props.reduced() && interactive.hovered();
    const pressed = !disabled && interactive.pressed();
    const spec: VisualSpec = {
      shape: { kind: 'SelfRRect', radius: 10 },
      hit: HitMode.Auto,
      ...(hovered
        ? { underlay: [{ op: 'shape', paint: { color: color4f(p.soft), antiAlias: true } }] }
        : {}),
    };
    if (disabled) {
      spec.layer = { opacity: 0.45 };
    } else if (pressed) {
      spec.layer = { opacity: 0.78 };
    }
    return spec;
  };

  return Column(
    scope,
    { width: '100%', shrink: 0 },
    LimNode(
      {
        style: rowStyle,
        visual: rowVisual,
        attach: interactive.attach,
      },
      Show({
        when: props.organize,
        fallback: () =>
          LimNode(
            {
              style: fixed({
                display: t.Display.Flex,
                alignItems: t.AlignItems.Center,
                justifyContent: t.JustifyContent.Center,
                flexShrink: 0,
                size: { width: t.Dimension.length(18), height: t.Dimension.length(18) },
              }),
              visual: () => {
                const p = props.palette();
                const checked = isChecked();
                const shape: NodeShape = {
                  kind: 'RRect',
                  rect: { x: 0, y: 0, width: 18, height: 18 },
                  radius: 5,
                };
                const underlay: DrawOp[] = [
                  {
                    op: 'shape',
                    paint: { color: color4f(checked ? p.cta : p.soft), antiAlias: true },
                  },
                  {
                    op: 'shape',
                    geometry: {
                      kind: 'RRect',
                      rect: { x: 0.5, y: 0.5, width: 17, height: 17 },
                      radius: 4.5,
                    },
                    paint: {
                      style: 'Stroke',
                      strokeWidth: 1,
                      color: color4f(p.strong),
                      antiAlias: true,
                    },
                  },
                ];
                return { shape, hit: HitMode.IgnoreSubtree, underlay };
              },
            },
            Show({
              when: isChecked,
              children: (chkScope) =>
                Icon(chkScope, {
                  name: fixed('check'),
                  size: fixed(13),
                  color: () => color4f(props.palette().onCta),
                }),
            }),
          ),
        children: (folderIconScope) =>
          Icon(folderIconScope, {
            name: fixed('folder'),
            size: fixed(16),
            color: () => color4f(props.palette().muted),
          }),
      }),
      Text(scope, {
        text: () => props.row().title,
        fontSize: fixed(14),
        color: () => color4f(props.palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        style: fixed({
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
        }),
      }),
      Show({
        when: () => props.row().isPrivate,
        children: (lockScope) =>
          Icon(lockScope, {
            name: fixed('lock'),
            size: fixed(12),
            color: () => color4f(props.palette().muted),
          }),
      }),
      Show({
        when: () => props.row().countText.length > 0,
        children: (cntScope) =>
          Text(cntScope, {
            text: () => props.row().countText,
            fontSize: fixed(12),
            color: () => color4f(props.palette().muted),
            maxLines: fixed(1),
          }),
      }),
    ),
    Show({
      when: props.organize,
      children: (divScope) => Divider(divScope, { palette: props.palette }),
    }),
  );
}

export function PickerBranch(branchScope: Scope, props: FavoritesBranchSharedProps): LimChild {
  const t = taffy();
  const pickerData = computed(() => props.store.picker());
  const cardW = computed(() => Math.min(props.contentWidth(), FAVORITES_PICKER_MAX_WIDTH));
  const innerW = computed(() => Math.max(1, cardW() - 32));
  const isOrganize = computed(() => pickerData()?.organize === true);
  const isCloudPicker = computed(() => pickerData()?.cloud === true);
  const isPickerPending = computed(() => pickerData()?.pending === true || props.store.pending());
  const isPickerLoading = computed(() => {
    const p = pickerData();
    return p !== null && p.loading && props.store.pickerRows().length === 0;
  });

  return ScrollView(
    branchScope,
    {
      axes: 'vertical',
      primary: true,
      width: props.width,
      height: props.viewportHeight,
      contentStyle: () => {
        const g = props.geometry();
        return {
          padding: {
            top: t.LengthPercentage.length(g.paddingTop),
            right: t.LengthPercentage.length(g.paddingRight),
            bottom: t.LengthPercentage.length(g.paddingBottom),
            left: t.LengthPercentage.length(g.paddingLeft),
          },
        };
      },
    },
    props.renderTopTabs(),
    Show({
      when: props.refreshFailure,
      children: (refreshScope) =>
        Column(
          refreshScope,
          { width: props.contentWidth, align: 'center', padding: { bottom: 16 }, shrink: 0 },
          RetryState(refreshScope, {
            failure: props.refreshFailure,
            onRetry: () => props.store.retry('refresh'),
            busy: props.store.pending,
            width: cardW,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
        ),
    }),
    Show({
      when: props.initialFailure,
      fallback: (pickerCardScope) =>
        Column(
          pickerCardScope,
          { width: props.contentWidth, align: 'center', shrink: 0 },
          Card(
            pickerCardScope,
            {
              palette: props.palette,
              width: cardW,
              radius: fixed(16),
              background: () => props.palette().surface,
              padding: fixed({ top: 12, right: 16, bottom: 14, left: 16 }),
            },
            Row(
              pickerCardScope,
              {
                width: innerW,
                minHeight: HIT_TARGET_MIN,
                align: 'center',
                justify: 'between',
                gap: 8,
              },
              Text(pickerCardScope, {
                text: () => pickerData()?.title || '收藏到',
                fontSize: fixed(16),
                fontWeight: fixed(600),
                color: () => color4f(props.palette().ink),
                maxLines: fixed(1),
                ellipsis: fixed(true),
                a11yRole: fixed(A11yRole.Heading),
                a11yLevel: fixed(2),
                style: fixed({
                  flexGrow: 1,
                  flexShrink: 1,
                  minSize: { width: t.Dimension.length(0) },
                }),
              }),
              Show({
                when: () => pickerData()?.canCreate === true,
                children: (plusScope) =>
                  IconActionButton(plusScope, {
                    icon: fixed('plus'),
                    iconSize: fixed(17.6),
                    size: fixed(HIT_TARGET_MIN),
                    visualSize: fixed(36),
                    tone: fixed('ghost'),
                    label: fixed('新建收藏夹'),
                    palette: props.palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                    onTrigger: (anchor) =>
                      props.store.createFolder(
                        isCloudPicker() ? 'cloud' : 'local',
                        undefined,
                        anchor,
                      ),
                  }),
              }),
            ),
            Show({
              when: () => (pickerData()?.sourceTitle.length ?? 0) > 0,
              children: (srcScope) =>
                Column(
                  srcScope,
                  { width: innerW, padding: { top: 4, bottom: 8 } },
                  Text(srcScope, {
                    text: () => pickerData()?.sourceTitle ?? '',
                    fontSize: fixed(12.48),
                    color: () => color4f(props.palette().muted),
                    maxLines: fixed(1),
                    ellipsis: fixed(true),
                  }),
                ),
            }),
            Spacer({ height: 6 }),
            Show({
              when: isPickerLoading,
              fallback: () =>
                Show({
                  when: () => props.store.pickerRows().length > 0,
                  fallback: () =>
                    Show({
                      when: () => pickerData()?.error === true,
                      fallback: (emptyScope) =>
                        Row(
                          emptyScope,
                          {
                            width: innerW,
                            height: HIT_TARGET_MIN,
                            align: 'center',
                            justify: 'center',
                          },
                          Text(emptyScope, {
                            text: () => pickerData()?.emptyText || '暂无可用的收藏夹',
                            fontSize: fixed(13),
                            color: () => color4f(props.palette().muted),
                            align: fixed('center'),
                          }),
                        ),
                      children: (errScope) =>
                        Row(
                          errScope,
                          {
                            width: innerW,
                            minHeight: HIT_TARGET_MIN,
                            align: 'center',
                            justify: 'between',
                            gap: 12,
                          },
                          Text(errScope, {
                            text: fixed('云端收藏夹加载失败'),
                            fontSize: fixed(13),
                            color: () => color4f(props.palette().muted),
                            maxLines: fixed(1),
                          }),
                          Button(errScope, {
                            variant: 'secondary',
                            label: fixed('重试'),
                            minHitHeight: 36,
                            disabled: isPickerPending,
                            palette: props.palette,
                            interactions: props.interactions,
                            reduced: props.reduced,
                            onClick: () => props.store.pickerRetry(),
                          }),
                        ),
                    }),
                  children: (rowsScope) =>
                    Column(
                      rowsScope,
                      { width: innerW, gap: () => (isOrganize() ? 0 : 3), shrink: 0 },
                      For({
                        each: props.store.pickerRows,
                        key: (row) => row.id,
                        children: (rScope, row) =>
                          PickerRowView(rScope, {
                            row,
                            organize: isOrganize,
                            pending: isPickerPending,
                            palette: props.palette,
                            interactions: props.interactions,
                            reduced: props.reduced,
                            onToggle: (anchor) => props.store.pickerToggle(row().id, anchor),
                          }),
                      }),
                    ),
                }),
              children: (skelScope) =>
                Column(
                  skelScope,
                  { width: innerW, gap: 3, shrink: 0 },
                  For({
                    each: () => FAVORITES_FOLDER_SKELETON_INDICES,
                    key: (idx) => idx,
                    children: (rScope, idx) =>
                      Row(
                        rScope,
                        {
                          width: innerW,
                          height: HIT_TARGET_MIN,
                          align: 'center',
                          gap: 10,
                          padding: { left: 10, right: 12 },
                        },
                        Skeleton(rScope, {
                          width: fixed(18),
                          height: fixed(18),
                          radius: fixed(5),
                          color: () => color4f(props.palette().soft),
                        }),
                        Skeleton(rScope, {
                          width: () =>
                            Math.max(40, (innerW() - 84) * (PICKER_SKELETON_RATIOS[idx()] ?? 0.6)),
                          height: fixed(14),
                          radius: fixed(6),
                          color: () => color4f(props.palette().soft),
                        }),
                      ),
                  }),
                ),
            }),
            Show({
              when: () => !isOrganize(),
              children: (footerScope) =>
                Column(
                  footerScope,
                  { width: innerW, padding: { top: 10 }, gap: 13.6, shrink: 0 },
                  Divider(footerScope, { palette: props.palette }),
                  Row(
                    footerScope,
                    { width: innerW, align: 'center', justify: 'end', gap: 8 },
                    Button(footerScope, {
                      variant: 'secondary',
                      label: fixed('取消'),
                      minHitHeight: untrack(props.ctlHeight),
                      disabled: () => pickerData()?.canCancel === false,
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => props.store.pickerCancel(),
                    }),
                    Button(footerScope, {
                      variant: 'primary',
                      label: () =>
                        pickerData()?.submitLabel || (isPickerPending() ? '保存中…' : '完成'),
                      minHitHeight: untrack(props.ctlHeight),
                      disabled: () => pickerData()?.canSubmit === false || isPickerPending(),
                      palette: props.palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      onClick: () => props.store.pickerSubmit(),
                    }),
                  ),
                ),
            }),
          ),
        ),
      children: (retryScope) =>
        Column(
          retryScope,
          { width: props.contentWidth, align: 'center', shrink: 0 },
          RetryState(retryScope, {
            failure: props.initialFailure,
            onRetry: () => props.store.retry('initial'),
            busy: props.store.pending,
            width: cardW,
            palette: props.palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
          }),
        ),
    }),
  );
}
