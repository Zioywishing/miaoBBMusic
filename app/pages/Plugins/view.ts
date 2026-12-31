import {
  For,
  Show,
  computed,
  fixed,
  untrack,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type TaffyStyle } from '@lim/ui-core';
import { A11yRole, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Button,
  Card,
  Column,
  Icon,
  RetryState,
  Row,
  ScrollView,
  Skeleton,
  Text,
} from '../../components';
import { normalizeLoadFailure, type LoadFailure } from '../../contracts/loadFailure';
import type { M2PageFrame, PluginsCatalogProjection } from '../../contracts/m2';
import type { PageInput } from '../../contracts/sections';
import { emitUiIntent } from '../../native/uiIntents';
import {
  EMPTY_PLUGINS_CATALOG,
  createPluginsCatalogStore,
  type PluginsCatalogStore,
} from '../../stores/plugins';
import { HIT_TARGET_MIN, RADIUS, color4f, edgeMargin, resolvePalette } from '../../theme/tokens';

export const PLUGINS_MAX_CONTENT_WIDTH = 640;
export const PLUGINS_ITEM_CARD_HEIGHT = 68;
const SKELETON_CARD_KEYS = [0, 1] as const;

export type PluginsPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface PluginsPageContext {
  readonly address: Accessor<PluginsPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedPluginsPage {
  readonly node: LimChild;
  readonly sync: (address: PluginsPageAddress) => void;
}

export interface PluginsViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M2PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: PluginsCatalogStore;
  readonly interactions: InteractionRegistry;
}

function readFrame(address: PluginsPageAddress): M2PageFrame {
  const f = address.snapshot?.frame;
  if (f !== undefined) {
    return {
      x: f.x,
      y: f.y,
      width: f.width,
      height: f.height,
      top: f.top,
      bottom: f.bottom,
    };
  }
  const edge = edgeMargin(address.w);
  return {
    x: edge,
    y: address.top,
    width: Math.max(1, address.w - edge * 2),
    height: Math.max(1, address.h - address.top),
    top: address.top,
    bottom: address.bottom + address.mini,
  };
}

function toCatalogProjection(address: PluginsPageAddress): PluginsCatalogProjection {
  const data = address.snapshot?.pluginsData;
  if (data !== undefined && data !== null) {
    return data;
  }
  return {
    ...EMPTY_PLUGINS_CATALOG,
    scanning: address.snapshot?.pending ?? address.loading,
  };
}

export function PluginsView(scope: Scope, props: PluginsViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const contentWidth = computed(() =>
    Math.min(Math.max(1, props.frame().width), PLUGINS_MAX_CONTENT_WIDTH),
  );
  const initialFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'initial' ? f : null;
  });
  const refreshFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'refresh' ? f : null;
  });
  const appendFailure = computed<LoadFailure | null>(() => {
    const f = props.store.loadFailure();
    return f !== null && f.phase === 'append' ? f : null;
  });

  const pageContentStyle = computed<TaffyStyle>(() => {
    const f = props.frame();
    const w = props.width();
    const available = Math.max(1, f.width);
    const colW = Math.min(available, PLUGINS_MAX_CONTENT_WIDTH);
    const leftPad = f.x + Math.max(0, (available - colW) * 0.5);
    const rightPad = Math.max(0, w - leftPad - colW);
    const topPad = f.y + 8;
    const bottomPad = f.bottom + edgeMargin(w);
    return {
      padding: {
        left: t.LengthPercentage.length(leftPad),
        right: t.LengthPercentage.length(rightPad),
        top: t.LengthPercentage.length(topPad),
        bottom: t.LengthPercentage.length(bottomPad),
      },
      gap: {
        height: t.LengthPercentage.length(12),
      },
    };
  });

  const mbxSection = Show({
    when: props.store.mbx,
    children: () =>
      Show({
        when: props.store.preview,
        children: (previewScope, preview) =>
          Column(
            previewScope,
            {
              width: contentWidth,
              gap: 10,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Text(previewScope, {
              text: () => {
                const p = preview();
                return `${p.name}  ·  ${p.version}  ·  ${p.sizeLabel}`;
              },
              fontSize: fixed(16),
              fontWeight: fixed(700),
              color: () => color4f(palette().ink),
              maxLines: fixed(2),
              style: fixed({
                padding: {
                  left: t.LengthPercentage.length(3),
                  right: t.LengthPercentage.length(3),
                },
              }),
            }),
            Text(previewScope, {
              text: () => {
                const p = preview();
                const badge = p.signed ? `签名 ${p.signerShort}…` : '未签名';
                return `${p.author}  ·  ${badge}  ·  ${p.id}`;
              },
              fontSize: fixed(12),
              fontWeight: fixed(400),
              color: () => color4f(palette().secondary),
              maxLines: fixed(3),
              style: fixed({
                padding: {
                  left: t.LengthPercentage.length(3),
                  right: t.LengthPercentage.length(3),
                },
              }),
            }),
            Show({
              when: () => {
                const w = preview().warning;
                return w.length > 0 ? w : null;
              },
              children: (warnScope, warningText) =>
                Text(warnScope, {
                  text: warningText,
                  fontSize: fixed(13),
                  fontWeight: fixed(400),
                  color: () => color4f(palette().muted),
                  maxLines: fixed(4),
                  style: fixed({
                    padding: {
                      left: t.LengthPercentage.length(3),
                      right: t.LengthPercentage.length(3),
                    },
                  }),
                }),
            }),
            Row(
              previewScope,
              {
                width: contentWidth,
                gap: 10,
                align: 'center',
                wrap: true,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Button(previewScope, {
                variant: 'primary',
                label: () => (preview().replacing ? '确认更新' : '确认安装'),
                minHitHeight: HIT_TARGET_MIN,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                style: fixed({ minSize: { width: t.Dimension.length(110) } }),
                onClick: () => props.store.installPreview(),
              }),
              Button(previewScope, {
                variant: 'secondary',
                label: fixed('取消'),
                minHitHeight: HIT_TARGET_MIN,
                palette,
                interactions: props.interactions,
                reduced: props.reduced,
                pressInScroll: true,
                style: fixed({ minSize: { width: t.Dimension.length(88) } }),
                onClick: () => props.store.discardPreview(),
              }),
            ),
            Show({
              when: () => preview().deferred,
              children: (deferredScope) =>
                Text(deferredScope, {
                  text: fixed('本次播放结束或切换曲目时更新。退出应用将取消预约。'),
                  fontSize: fixed(13),
                  fontWeight: fixed(400),
                  color: () => color4f(palette().muted),
                  maxLines: fixed(3),
                  style: fixed({
                    padding: {
                      left: t.LengthPercentage.length(3),
                      right: t.LengthPercentage.length(3),
                    },
                  }),
                }),
              fallback: () =>
                Show({
                  when: () => preview().canDefer,
                  children: (deferBtnScope) =>
                    Button(deferBtnScope, {
                      variant: 'secondary',
                      label: fixed('本次播放结束后更新'),
                      minHitHeight: HIT_TARGET_MIN,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      style: computed<TaffyStyle>(() => ({
                        size: { width: t.Dimension.length(contentWidth()) },
                      })),
                      onClick: () => props.store.deferPreview(),
                    }),
                }),
            }),
          ),
        fallback: (importScope) =>
          Column(
            importScope,
            {
              width: contentWidth,
              align: 'start',
              gap: 8,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Button(importScope, {
              variant: 'primary',
              label: () => (props.store.busy() ? '正在读取…' : '导入 .mbx'),
              disabled: props.store.busy,
              minHitHeight: HIT_TARGET_MIN,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
              style: fixed({ minSize: { width: t.Dimension.length(112) } }),
              onClick: () => props.store.importPackage(),
            }),
            Text(importScope, {
              text: fixed('点开插件可启用功能、调整选项或管理版本。'),
              fontSize: fixed(12),
              fontWeight: fixed(400),
              color: () => color4f(palette().muted),
              maxLines: fixed(3),
              style: fixed({
                padding: {
                  left: t.LengthPercentage.length(3),
                  right: t.LengthPercentage.length(3),
                },
              }),
            }),
          ),
      }),
  });

  const catalogSection = Show({
    when: props.store.showCatalogSection,
    children: (listScope) =>
      Column(
        listScope,
        {
          width: contentWidth,
          gap: 8,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Row(
          listScope,
          {
            width: contentWidth,
            height: HIT_TARGET_MIN,
            align: 'center',
            justify: 'between',
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Text(listScope, {
            text: fixed('应用内插件'),
            fontSize: fixed(13),
            fontWeight: fixed(700),
            color: () => color4f(palette().muted),
            maxLines: fixed(1),
            a11yRole: fixed(A11yRole.Heading),
            a11yLevel: fixed(2),
            style: fixed({
              padding: { left: t.LengthPercentage.length(3) },
            }),
          }),
          Button(listScope, {
            variant: 'ghost',
            icon: fixed('refresh'),
            iconSize: fixed(18),
            minHitHeight: HIT_TARGET_MIN,
            color: () => palette().muted,
            a11yLabel: fixed('刷新插件列表'),
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            style: fixed({
              size: {
                width: t.Dimension.length(HIT_TARGET_MIN),
                height: t.Dimension.length(HIT_TARGET_MIN),
              },
            }),
            onClick: () => props.store.refresh(),
          }),
        ),
        Show({
          when: refreshFailure,
          children: (bannerScope) =>
            RetryState(bannerScope, {
              failure: refreshFailure,
              onRetry: () => props.store.retry('refresh'),
              busy: props.store.scanning,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
        Show({
          when: () => props.store.items().length > 0,
          children: (itemsScope) =>
            Column(
              itemsScope,
              {
                width: contentWidth,
                gap: 8,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              For({
                each: props.store.items,
                key: (item) => item.id,
                children: (itemScope, item) =>
                  Card(
                    itemScope,
                    {
                      palette,
                      width: contentWidth,
                      height: PLUGINS_ITEM_CARD_HEIGHT,
                      radius: RADIUS.card,
                      outlined: true,
                      padding: { left: 16, right: 16 },
                      style: fixed({ flexShrink: 0 }),
                      interactions: props.interactions,
                      pressInScroll: true,
                      onClick: () => {
                        const cur = item();
                        if (cur.openable) {
                          props.store.openPlugin(cur);
                        }
                      },
                      a11y: () => {
                        const cur = item();
                        return {
                          role: A11yRole.Button,
                          label: cur.name,
                          description: `${cur.kindLabel} · ${cur.originLabel} · ${cur.version}`,
                          ...(cur.statusLabel.length > 0 ? { value: cur.statusLabel } : {}),
                          disabled: !cur.openable,
                        };
                      },
                    },
                    Row(
                      itemScope,
                      {
                        width: '100%',
                        height: '100%',
                        align: 'center',
                        gap: 8,
                        visual: fixed({ hit: HitMode.IgnoreSubtree }),
                      },
                      Column(
                        itemScope,
                        {
                          grow: 1,
                          shrink: 1,
                          minWidth: 0,
                          justify: 'center',
                          gap: 4,
                        },
                        Text(itemScope, {
                          text: () => item().name,
                          fontSize: fixed(15),
                          fontWeight: fixed(700),
                          color: () => color4f(palette().ink),
                          maxLines: fixed(1),
                        }),
                        Text(itemScope, {
                          text: () => {
                            const cur = item();
                            return `${cur.kindLabel}  ·  ${cur.originLabel}  ·  ${cur.version}`;
                          },
                          fontSize: fixed(12),
                          fontWeight: fixed(400),
                          color: () => color4f(palette().muted),
                          maxLines: fixed(1),
                        }),
                      ),
                      Show({
                        when: () => {
                          const s = item().statusLabel;
                          return s.length > 0 ? s : null;
                        },
                        children: (statusScope, statusText) =>
                          Text(statusScope, {
                            text: statusText,
                            fontSize: fixed(12),
                            fontWeight: fixed(400),
                            color: () => color4f(palette().secondary),
                            maxLines: fixed(1),
                            style: fixed({ flexShrink: 0 }),
                          }),
                      }),
                      Icon(itemScope, {
                        name: fixed('chevron'),
                        size: fixed(18),
                        color: () => color4f(palette().muted),
                      }),
                    ),
                  ),
              }),
            ),
          fallback: () =>
            Show({
              when: initialFailure,
              children: (retryScope) =>
                RetryState(retryScope, {
                  failure: initialFailure,
                  onRetry: () => props.store.retry('initial'),
                  busy: props.store.scanning,
                  width: contentWidth,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                }),
              fallback: () =>
                Show({
                  when: () => props.store.loadFailure() === null,
                  children: () =>
                    Show({
                      when: props.store.scanning,
                      children: (skelScope) =>
                        Column(
                          skelScope,
                          {
                            width: contentWidth,
                            gap: 8,
                            shrink: 0,
                            visual: fixed({ hit: HitMode.IgnoreSubtree }),
                          },
                          ...SKELETON_CARD_KEYS.map(() =>
                            Card(
                              skelScope,
                              {
                                palette,
                                width: contentWidth,
                                height: PLUGINS_ITEM_CARD_HEIGHT,
                                radius: RADIUS.card,
                                outlined: true,
                                padding: { left: 16, right: 16 },
                                style: fixed({ flexShrink: 0 }),
                              },
                              Row(
                                skelScope,
                                {
                                  width: '100%',
                                  height: '100%',
                                  align: 'center',
                                  justify: 'between',
                                  gap: 12,
                                },
                                Column(
                                  skelScope,
                                  {
                                    grow: 1,
                                    shrink: 1,
                                    minWidth: 0,
                                    justify: 'center',
                                    gap: 10,
                                  },
                                  Skeleton(skelScope, {
                                    width: () =>
                                      Math.min(Math.max(40, contentWidth() - 130) * 0.56, 180),
                                    height: fixed(15),
                                    radius: fixed(6),
                                    color: () => color4f(palette().soft),
                                  }),
                                  Skeleton(skelScope, {
                                    width: () =>
                                      Math.min(Math.max(40, contentWidth() - 130) * 0.82, 240),
                                    height: fixed(12),
                                    radius: fixed(6),
                                    color: () => color4f(palette().soft),
                                  }),
                                ),
                                Skeleton(skelScope, {
                                  width: fixed(52),
                                  height: fixed(16),
                                  radius: fixed(8),
                                  color: () => color4f(palette().soft),
                                }),
                              ),
                            ),
                          ),
                        ),
                      fallback: (emptyScope) =>
                        Card(
                          emptyScope,
                          {
                            palette,
                            width: contentWidth,
                            radius: RADIUS.card,
                            outlined: true,
                            padding: 16,
                            style: fixed({
                              flexShrink: 0,
                              minSize: { height: t.Dimension.length(PLUGINS_ITEM_CARD_HEIGHT) },
                              justifyContent: t.JustifyContent.Center,
                            }),
                          },
                          Text(emptyScope, {
                            text: props.store.emptyMessage,
                            fontSize: fixed(13),
                            fontWeight: fixed(400),
                            color: () => color4f(palette().muted),
                            maxLines: fixed(3),
                          }),
                        ),
                    }),
                }),
            }),
        }),
        Show({
          when: appendFailure,
          children: (appendScope) =>
            RetryState(appendScope, {
              failure: appendFailure,
              onRetry: () => props.store.retry('append'),
              busy: props.store.scanning,
              width: contentWidth,
              palette,
              interactions: props.interactions,
              reduced: props.reduced,
              pressInScroll: true,
            }),
        }),
      ),
  });

  return ScrollView(
    scope,
    {
      axes: 'vertical',
      primary: true,
      width: props.width,
      height: props.viewportHeight,
      style: fixed({
        position: t.Position.Absolute,
        inset: {
          left: t.LengthPercentageAuto.length(0),
          top: t.LengthPercentageAuto.length(0),
        },
      }),
      contentStyle: pageContentStyle,
    },
    mbxSection,
    catalogSection,
  );
}

export function mountPluginsPage(scope: Scope, ctx: PluginsPageContext): MountedPluginsPage {
  const initial = untrack(ctx.address);
  const store = createPluginsCatalogStore(
    emitUiIntent,
    toCatalogProjection(initial),
    normalizeLoadFailure(initial.loadFailure),
  );
  const node = PluginsView(scope, {
    width: () => ctx.address().w,
    height: () => ctx.address().h,
    viewportHeight: () => ctx.address().viewportHeight,
    frame: () => readFrame(ctx.address()),
    dark: ctx.dark,
    reduced: ctx.reduced,
    store,
    interactions: ctx.interactions,
  });
  return {
    node,
    sync(address: PluginsPageAddress) {
      store.sync(toCatalogProjection(address), normalizeLoadFailure(address.loadFailure));
    },
  };
}
