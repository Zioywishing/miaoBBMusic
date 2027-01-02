import { formatParameter } from '../../domain/presentation';
/**
 * Audio plugins, scenes, catalog, and extension detail view (`PluginsSection`).
 * Covers `plugins` and `extension` drawer sections; mounts `ExtensionPanelSurface`
 * with strict `(mount, revision)` validation.
 */

import {
  For,
  LimNode,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type VisualSpec } from '@lim/ui-core';
import { A11yRole, useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import {
  Badge,
  Button,
  Card,
  Chip,
  Column,
  Divider,
  Icon,
  IconActionButton,
  Row,
  Slider,
  Switch,
  Text,
  TextInput,
} from '../../components';
import type {
  ActivePluginNodeItem,
  AudioSceneItem,
  PlayerDrawerProjection,
} from '../../contracts/drawer';
import type {
  PluginCatalogItemProjection,
  PluginDetailItemProjection,
} from '../../contracts/plugins';
import { UI_INTENT_LIMITS } from '../../native/uiIntents';
import { ExtensionPanelSurface } from '../plugins/ExtensionPanelSurface';
import type { DrawerStore } from '../../stores/drawer';
import type { TsOverlayStore } from '../../stores/overlay';
import {
  formatPluginFrameInfo,
  formatPluginPanelError,
  formatPluginStatusText,
  quantizeParamValue,
  resolveToggleButtonLabel,
} from '../../stores/plugins';
import { HIT_TARGET_MIN, TYPOGRAPHY, color4f, type ThemePalette } from '../../theme/tokens';

export interface PluginsSectionProps {
  readonly drawer: DrawerStore;
  readonly projection: Accessor<PlayerDrawerProjection>;
  readonly overlay: TsOverlayStore;
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
}

function CatalogTileRow(
  scope: Scope,
  item: Accessor<PluginCatalogItemProjection>,
  palette: Accessor<ThemePalette>,
  interactions: InteractionRegistry,
  onOpen: (id: string) => void,
): LimChild {
  const t = taffy();
  const interactive = useInteractive(scope, interactions, {
    onClick: () => {
      if (item().openable) onOpen(item().id);
    },
    trackPress: true,
    trackHover: true,
    pressInScroll: true,
    a11y: () => ({
      role: A11yRole.Button,
      label: `${item().name} ${item().statusLabel}`.trim(),
      disabled: !item().openable,
    }),
  });

  const visual = (): VisualSpec => {
    const p = palette();
    const canOpen = item().openable;
    return {
      shape: { kind: 'SelfRRect', radius: 10 },
      hit: canOpen ? HitMode.Auto : HitMode.IgnoreSubtree,
      underlay: [
        {
          op: 'shape',
          paint: {
            color: color4f(canOpen && interactive.hovered() ? p.hover : p.soft),
            antiAlias: true,
          },
        },
        {
          op: 'shape',
          geometry: { kind: 'SelfRRect', radius: 10, inset: 0.5 },
          paint: { style: 'Stroke', strokeWidth: 1, color: color4f(p.line), antiAlias: true },
        },
      ],
      ...(!canOpen
        ? { layer: { opacity: 0.6 } }
        : interactive.pressed()
          ? { layer: { opacity: 0.84 } }
          : {}),
    };
  };

  return LimNode(
    {
      style: fixed({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Row,
        alignItems: t.AlignItems.Center,
        gap: { width: t.LengthPercentage.length(8) },
        size: { width: t.Dimension.percent(1) },
        minSize: { height: t.Dimension.length(54) },
        padding: {
          left: t.LengthPercentage.length(12),
          right: t.LengthPercentage.length(10),
          top: t.LengthPercentage.length(8),
          bottom: t.LengthPercentage.length(8),
        },
      }),
      visual,
      attach: interactive.attach,
    },
    Column(
      scope,
      { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
      Text(scope, {
        text: () => item().name,
        fontSize: fixed(TYPOGRAPHY.caption),
        fontWeight: fixed(500),
        color: () => color4f(palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
      Text(scope, {
        text: () => `${item().kindLabel} · ${item().originLabel} · ${item().version}`,
        fontSize: fixed(TYPOGRAPHY.micro),
        color: () => color4f(palette().muted),
        maxLines: fixed(1),
        ellipsis: fixed(true),
      }),
    ),
    Show({
      when: () => item().statusLabel.length > 0,
      children: (s) => Badge(s, { text: () => item().statusLabel, tone: 'neutral', palette }),
    }),
    Show({
      when: () => item().openable,
      children: (s) =>
        Icon(s, { name: fixed('chevron'), size: fixed(15), color: () => color4f(palette().muted) }),
    }),
  );
}

function ExtensionDetailBody(
  scope: Scope,
  props: PluginsSectionProps,
  item: Accessor<PluginDetailItemProjection>,
): LimChild {
  const { drawer, contentWidth, palette, interactions, reduced } = props;
  const controlsReady = computed(() => item().connected && item().ready);
  const sliderWidth = computed(() => Math.max(80, contentWidth() - 28));

  const onToggleClick = (): void => {
    const cur = item();
    if (cur.toggleKind !== 'none') drawer.extensionToggle(cur.id, cur.toggleKind);
  };

  return Column(
    scope,
    { width: contentWidth, gap: 12, shrink: 0, visual: fixed({ hit: HitMode.PassThroughSelf }) },
    Row(
      scope,
      { width: contentWidth, minHeight: 48, align: 'center', gap: 6 },
      Column(
        scope,
        { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
        Text(scope, {
          text: () => item().name,
          fontSize: fixed(TYPOGRAPHY.body),
          fontWeight: fixed(700),
          color: () => color4f(palette().ink),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
        Text(scope, {
          text: () => `${item().author} · ${item().version}`,
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () => color4f(palette().muted),
          maxLines: fixed(1),
          ellipsis: fixed(true),
        }),
      ),
      IconActionButton(scope, {
        icon: fixed('refresh'),
        size: fixed(HIT_TARGET_MIN),
        iconSize: fixed(17),
        tone: fixed('ghost'),
        label: fixed('刷新插件状态'),
        palette,
        reduced,
        interactions,
        onClick: () => drawer.extensionRefresh(),
      }),
      Show({
        when: () => item().enabled,
        children: (s) =>
          Button(s, {
            variant: 'secondary',
            label: () => resolveToggleButtonLabel(item()),
            disabled: () => item().toggleKind === 'none',
            minHitHeight: HIT_TARGET_MIN,
            palette,
            interactions,
            reduced,
            onClick: onToggleClick,
          }),
        fallback: (s) =>
          Button(s, {
            variant: 'primary',
            label: () => resolveToggleButtonLabel(item()),
            disabled: () => item().toggleKind === 'none',
            minHitHeight: HIT_TARGET_MIN,
            palette,
            interactions,
            reduced,
            onClick: onToggleClick,
          }),
      }),
    ),
    Show({
      when: () => item().error.length > 0,
      children: (s) =>
        Text(s, {
          text: () => item().error,
          fontSize: fixed(TYPOGRAPHY.micro),
          color: () => color4f(palette().danger),
          maxLines: fixed(3),
        }),
    }),
    Show({
      when: () => item().enabled,
      fallback: (s) =>
        Text(s, {
          text: () =>
            item().description ||
            '只启用你信任的插件。启用后将加载插件自带的 LIM 界面，关闭界面后音效和任务仍可运行。',
          fontSize: fixed(TYPOGRAPHY.caption),
          color: () => color4f(palette().muted),
          maxLines: fixed(4),
        }),
      children: (enScope) =>
        Column(
          enScope,
          { width: contentWidth, gap: 10, shrink: 0 },
          Text(enScope, {
            text: () => formatPluginStatusText(item()),
            fontSize: fixed(TYPOGRAPHY.micro),
            color: () => color4f(palette().muted),
            maxLines: fixed(2),
          }),
          Show({
            when: () => formatPluginFrameInfo(item().frameStats),
            children: (s, txt) =>
              Text(s, {
                text: txt,
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(palette().muted),
                maxLines: fixed(2),
              }),
          }),
          Show({
            when: () => item().hasPanel,
            children: () =>
              Show({
                when: () => item().panel?.state === 'ready',
                children: (pScope) =>
                  ExtensionPanelSurface(pScope, {
                    pluginId: () => item().id,
                    mount: () => item().panel?.mount ?? '',
                    width: contentWidth,
                    height: () => item().panel?.height ?? 0,
                    revision: () => item().panel?.revision ?? 0,
                    hits: () => item().panel?.hits ?? [],
                    interactive: controlsReady,
                    interactions,
                    onHit: (hitIndex, mount, revision) => {
                      const cur = item();
                      if (cur.panel?.mount === mount && cur.panel?.revision === revision) {
                        drawer.extensionPanelHit(cur.id, hitIndex, mount, revision);
                      }
                    },
                    onSlider: (hitIndex, value, mount, paramIndex, revision, dragContinue) => {
                      const cur = item();
                      if (cur.panel?.mount === mount) {
                        drawer.extensionPanelSlider(
                          cur.id,
                          hitIndex,
                          value,
                          mount,
                          paramIndex,
                          revision,
                          dragContinue,
                        );
                      }
                    },
                  }),
                fallback: () =>
                  Show({
                    when: () => item().panel?.state === 'error',
                    children: (es) =>
                      Column(
                        es,
                        { width: contentWidth, gap: 8, align: 'start' },
                        Text(es, {
                          text: () => formatPluginPanelError(item().panel),
                          fontSize: fixed(TYPOGRAPHY.micro),
                          color: () => color4f(palette().danger),
                          maxLines: fixed(3),
                        }),
                        Button(es, {
                          variant: 'secondary',
                          label: fixed('重载面板'),
                          minHitHeight: HIT_TARGET_MIN,
                          palette,
                          interactions,
                          reduced,
                          onClick: () => drawer.extensionReload(item().id),
                        }),
                      ),
                    fallback: (ls) =>
                      Card(
                        ls,
                        {
                          palette,
                          width: contentWidth,
                          radius: 12,
                          background: () => palette().soft,
                          outlined: true,
                          padding: 16,
                        },
                        Text(ls, {
                          text: fixed('正在加载插件面板…'),
                          fontSize: fixed(TYPOGRAPHY.caption),
                          align: fixed('center'),
                          color: () => color4f(palette().muted),
                          maxLines: fixed(1),
                        }),
                      ),
                  }),
              }),
            fallback: (cScope) =>
              Column(
                cScope,
                { width: contentWidth, gap: 10, shrink: 0 },
                Show({
                  when: () => item().presets.length > 0,
                  children: (ps) =>
                    Row(
                      ps,
                      { width: contentWidth, gap: 6, wrap: true },
                      For({
                        each: () => item().presets,
                        key: (p) => p.index,
                        children: (cs, pr) =>
                          Chip(cs, {
                            label: () => pr().label,
                            selected: () => pr().active,
                            disabled: () => !controlsReady(),
                            palette,
                            interactions,
                            reduced,
                            onClick: () => drawer.extensionSetPreset(item().id, pr().label),
                          }),
                      }),
                    ),
                }),
                For({
                  each: () => item().parameters,
                  key: (p) => `${p.id}:${p.index}`,
                  children: (ps, param) =>
                    Show({
                      when: () => param().isBoolean,
                      children: (bs) =>
                        Row(
                          bs,
                          {
                            width: contentWidth,
                            minHeight: HIT_TARGET_MIN,
                            align: 'center',
                            justify: 'between',
                          },
                          Text(bs, {
                            text: () => param().label,
                            fontSize: fixed(TYPOGRAPHY.caption),
                            color: () => color4f(palette().ink),
                            maxLines: fixed(1),
                          }),
                          Switch(bs, {
                            checked: () => param().value >= 0.5,
                            disabled: () => !controlsReady(),
                            palette,
                            interactions,
                            reduced,
                            onChange: (next) =>
                              drawer.extensionSetParam(item().id, param().id, next ? 1 : 0),
                          }),
                        ),
                      fallback: (ss) =>
                        Column(
                          ss,
                          { width: contentWidth, gap: 2 },
                          Row(
                            ss,
                            { width: contentWidth, align: 'center', justify: 'between' },
                            Text(ss, {
                              text: () => param().label,
                              fontSize: fixed(TYPOGRAPHY.caption),
                              color: () => color4f(palette().secondary),
                              maxLines: fixed(1),
                            }),
                            Text(ss, {
                              text: () => formatParameter(param()),
                              fontSize: fixed(TYPOGRAPHY.micro),
                              color: () => color4f(palette().muted),
                              maxLines: fixed(1),
                            }),
                          ),
                          Slider(ss, {
                            value: () => param().value,
                            min: fixed(0),
                            max: fixed(1),
                            disabled: () => !controlsReady(),
                            width: sliderWidth,
                            palette,
                            interactions,
                            a11yLabel: () => param().label,
                            onChange: (val) => {
                              const p = param();
                              drawer.extensionSetParam(
                                item().id,
                                p.id,
                                quantizeParamValue(val, p.min, p.max, p.step),
                              );
                            },
                          }),
                        ),
                    }),
                }),
                For({
                  each: () => item().tasks,
                  key: (tk) => tk.id,
                  children: (ts, tk) =>
                    Button(ts, {
                      variant: 'secondary',
                      label: () => tk().label,
                      disabled: () => !controlsReady() || item().running,
                      minHitHeight: HIT_TARGET_MIN,
                      palette,
                      interactions,
                      reduced,
                      style: fixed({ size: { width: taffy().Dimension.percent(1) } }),
                      onClick: () => drawer.extensionRunTask(item().id, tk().id),
                    }),
                }),
              ),
          }),
        ),
    }),
  );
}

export function PluginsSection(scope: Scope, props: PluginsSectionProps): LimChild {
  const { drawer, projection, overlay, contentWidth, palette, interactions, reduced } = props;
  const pl = computed(() => projection().plugins);

  return Show({
    when: () => projection().section === 'extension',
    children: () =>
      Show({
        when: () => pl().extensionDetail?.item ?? null,
        children: (ds, item) => ExtensionDetailBody(ds, props, item),
        fallback: (ms) =>
          Row(
            ms,
            { width: contentWidth, minHeight: 72, align: 'center', justify: 'center' },
            Text(ms, {
              text: () =>
                pl().extensionDetail?.loading
                  ? '正在加载插件详情…'
                  : '未找到这个插件，请确认安装状态。',
              fontSize: fixed(TYPOGRAPHY.caption),
              color: () => color4f(palette().muted),
              maxLines: fixed(2),
            }),
          ),
      }),
    fallback: (mainScope) =>
      Column(
        mainScope,
        {
          width: contentWidth,
          gap: 12,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Card(
          mainScope,
          {
            palette,
            width: contentWidth,
            radius: 12,
            background: () => palette().soft,
            outlined: true,
            padding: { left: 14, right: 8, top: 6, bottom: 6 },
          },
          Row(
            mainScope,
            {
              width: '100%',
              minHeight: HIT_TARGET_MIN,
              align: 'center',
              justify: 'between',
              gap: 10,
            },
            Column(
              mainScope,
              { grow: 1, shrink: 1, minWidth: 0, gap: 2 },
              Text(mainScope, {
                text: fixed('全部直通'),
                fontSize: fixed(TYPOGRAPHY.caption),
                fontWeight: fixed(500),
                color: () => color4f(palette().ink),
                maxLines: fixed(1),
                ellipsis: fixed(true),
              }),
              Text(mainScope, {
                text: () =>
                  pl().bypassed
                    ? '已全部直通'
                    : pl().activeCount > 0
                      ? `已启用 ${pl().activeCount} 个插件节点`
                      : '当前无活跃音频插件',
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(palette().muted),
                maxLines: fixed(1),
              }),
            ),
            Switch(mainScope, {
              checked: () => pl().bypassed,
              palette,
              interactions,
              reduced,
              pressInScroll: true,
              a11yLabel: fixed('全局旁路开关'),
              onChange: (next) => drawer.setPluginBypass(next),
            }),
          ),
        ),
        Show({
          when: () => pl().activeNodes.length > 0,
          children: (cs) =>
            Card(
              cs,
              {
                palette,
                width: contentWidth,
                radius: 12,
                background: () => palette().soft,
                outlined: true,
                padding: { left: 12, right: 8, top: 8, bottom: 8 },
                style: fixed({
                  flexShrink: 0,
                  gap: { height: taffy().LengthPercentage.length(4) },
                }),
              },
              Text(cs, {
                text: fixed('调整顺序'),
                fontSize: fixed(TYPOGRAPHY.micro),
                fontWeight: fixed(600),
                color: () => color4f(palette().muted),
                maxLines: fixed(1),
              }),
              For({
                each: () => pl().activeNodes,
                key: (node) => `${node.id}:${node.index}`,
                children: (ns, node: Accessor<ActivePluginNodeItem>, idx) =>
                  Column(
                    ns,
                    { width: '100%' },
                    Show({ when: () => idx() > 0, children: (ds) => Divider(ds, { palette }) }),
                    Row(
                      ns,
                      { width: '100%', minHeight: HIT_TARGET_MIN, align: 'center', gap: 4 },
                      Button(ns, {
                        variant: 'ghost',
                        label: () => `${node().index + 1}. ${node().name}`,
                        minHitHeight: HIT_TARGET_MIN,
                        palette,
                        interactions,
                        reduced,
                        style: fixed({
                          flexGrow: 1,
                          flexShrink: 1,
                          justifyContent: taffy().JustifyContent.FlexStart,
                        }),
                        onClick: () => drawer.openExtension(node().id),
                      }),
                      IconActionButton(ns, {
                        icon: fixed('up'),
                        size: fixed(HIT_TARGET_MIN),
                        iconSize: fixed(15),
                        tone: fixed('ghost'),
                        label: fixed('上移插件'),
                        disabled: () => node().index <= 0,
                        palette,
                        reduced,
                        interactions,
                        onClick: () => drawer.movePlugin(node().id, -1),
                      }),
                      IconActionButton(ns, {
                        icon: fixed('down'),
                        size: fixed(HIT_TARGET_MIN),
                        iconSize: fixed(15),
                        tone: fixed('ghost'),
                        label: fixed('下移插件'),
                        disabled: () => node().index + 1 >= pl().activeNodes.length,
                        palette,
                        reduced,
                        interactions,
                        onClick: () => drawer.movePlugin(node().id, 1),
                      }),
                    ),
                  ),
              }),
              Text(cs, {
                text: () =>
                  `当前处理链：${pl()
                    .activeNodes.map((n) => n.name)
                    .join(' → ')}`,
                fontSize: fixed(TYPOGRAPHY.micro),
                color: () => color4f(palette().muted),
                maxLines: fixed(2),
                ellipsis: fixed(true),
                style: fixed({ padding: { top: taffy().LengthPercentage.length(4) } }),
              }),
            ),
        }),
        Card(
          mainScope,
          {
            palette,
            width: contentWidth,
            radius: 12,
            background: () => palette().soft,
            outlined: true,
            padding: 12,
            style: fixed({ flexShrink: 0, gap: { height: taffy().LengthPercentage.length(8) } }),
          },
          Row(
            mainScope,
            { width: '100%', align: 'center', justify: 'between', gap: 8 },
            Text(mainScope, {
              text: () => `声效场景 (${pl().scenes.length}/${pl().capacity})`,
              fontSize: fixed(TYPOGRAPHY.micro),
              fontWeight: fixed(600),
              color: () => color4f(palette().muted),
              maxLines: fixed(1),
            }),
            Show({
              when: () => pl().scenes.length > 0,
              children: (ms) =>
                Chip(ms, {
                  label: () => (drawer.sceneManageMode() ? '完成' : '管理'),
                  selected: drawer.sceneManageMode,
                  palette,
                  interactions,
                  reduced,
                  onClick: () => drawer.toggleSceneManageMode(),
                }),
            }),
          ),
          Row(
            mainScope,
            { width: '100%', align: 'center', gap: 8 },
            TextInput(mainScope, {
              value: drawer.sceneDraft,
              onChange: (val) => drawer.setSceneDraft(val),
              onSubmit: () => {
                drawer.saveScene();
              },
              placeholder: fixed('保存场景（同名会覆盖）'),
              maxUtf16Len: UI_INTENT_LIMITS.sceneName,
              height: HIT_TARGET_MIN,
              palette,
              interactions,
              reduced,
              a11yLabel: fixed('新建音频场景名称'),
              style: fixed({ flexGrow: 1, flexShrink: 1 }),
            }),
            Button(mainScope, {
              variant: 'primary',
              label: fixed('保存'),
              disabled: () =>
                drawer.sceneDraft().trim().length === 0 || pl().activeNodes.length === 0,
              minHitHeight: HIT_TARGET_MIN,
              palette,
              interactions,
              reduced,
              onClick: () => {
                drawer.saveScene();
              },
            }),
          ),
          For({
            each: () => pl().scenes,
            key: (sc) => sc.id,
            children: (ss, sc: Accessor<AudioSceneItem>) =>
              Column(
                ss,
                { width: '100%', gap: 4 },
                Row(
                  ss,
                  {
                    width: '100%',
                    minHeight: HIT_TARGET_MIN,
                    align: 'center',
                    justify: 'between',
                    gap: 6,
                  },
                  Show({
                    when: () => sc().active,
                    children: (as) =>
                      Button(as, {
                        variant: 'primary',
                        label: () => `${sc().name} (${sc().nodeCount} 个插件)`,
                        minHitHeight: HIT_TARGET_MIN,
                        palette,
                        interactions,
                        reduced,
                        style: fixed({ flexGrow: 1, flexShrink: 1 }),
                        onClick: () => drawer.restoreScene(sc().id),
                      }),
                    fallback: (is) =>
                      Button(is, {
                        variant: 'secondary',
                        label: () => `${sc().name} (${sc().nodeCount} 个插件)`,
                        minHitHeight: HIT_TARGET_MIN,
                        palette,
                        interactions,
                        reduced,
                        style: fixed({ flexGrow: 1, flexShrink: 1 }),
                        onClick: () => drawer.restoreScene(sc().id),
                      }),
                  }),
                  Show({
                    when: drawer.sceneManageMode,
                    children: (ds) =>
                      IconActionButton(ds, {
                        icon: fixed('trash'),
                        size: fixed(HIT_TARGET_MIN),
                        iconSize: fixed(16),
                        tone: fixed('danger'),
                        label: fixed('删除场景'),
                        palette,
                        reduced,
                        interactions,
                        onClick: () =>
                          overlay.openConfirm({
                            title: '删除场景',
                            message: `删除场景「${sc().name}」？`,
                            danger: true,
                            onConfirm: () => drawer.deleteScene(sc().id),
                          }),
                      }),
                  }),
                ),
                Show({
                  when: drawer.sceneManageMode,
                  children: (os) =>
                    Row(
                      os,
                      { width: '100%', gap: 6, wrap: true },
                      Chip(os, {
                        label: fixed('用当前设置覆盖'),
                        disabled: () => pl().activeNodes.length === 0,
                        palette,
                        interactions,
                        reduced,
                        onClick: () =>
                          overlay.openConfirm({
                            title: '覆盖场景',
                            message: `用当前音效设置覆盖场景「${sc().name}」？`,
                            onConfirm: () => drawer.overwriteScene(sc().id),
                          }),
                      }),
                      Chip(os, {
                        label: fixed('重命名'),
                        palette,
                        interactions,
                        reduced,
                        onClick: () =>
                          overlay.openInput({
                            title: '重命名场景',
                            label: '输入新的场景名称',
                            initialValue: sc().name,
                            maxLength: 32,
                            onSubmit: (val) => drawer.renameScene(sc().id, val),
                          }),
                      }),
                      Chip(os, {
                        label: fixed('另存为'),
                        palette,
                        interactions,
                        reduced,
                        onClick: () =>
                          overlay.openInput({
                            title: '另存为新场景（同名会覆盖）',
                            label: '输入副本场景名称',
                            initialValue: `${sc().name} 副本`,
                            maxLength: 32,
                            onSubmit: (val) => drawer.copyScene(sc().id, val),
                          }),
                      }),
                    ),
                }),
              ),
          }),
        ),
        Show({
          when: () => pl().catalog !== null,
          children: (cs) =>
            Column(
              cs,
              { width: contentWidth, gap: 8, shrink: 0 },
              Row(
                cs,
                { width: contentWidth, align: 'center', justify: 'between' },
                Text(cs, {
                  text: fixed('应用内插件'),
                  fontSize: fixed(TYPOGRAPHY.micro),
                  fontWeight: fixed(600),
                  color: () => color4f(palette().muted),
                  maxLines: fixed(1),
                }),
                IconActionButton(cs, {
                  icon: fixed('refresh'),
                  size: fixed(HIT_TARGET_MIN),
                  iconSize: fixed(16),
                  tone: fixed('ghost'),
                  label: fixed('刷新插件列表'),
                  palette,
                  reduced,
                  interactions,
                  onClick: () => drawer.extensionRefresh(),
                }),
              ),
              Show({
                when: () => (pl().catalog?.items.length ?? 0) > 0,
                children: () =>
                  For({
                    each: () => pl().catalog?.items ?? [],
                    key: (it) => it.id,
                    children: (ts, it) =>
                      CatalogTileRow(ts, it, palette, interactions, (id) =>
                        drawer.openExtension(id),
                      ),
                  }),
                fallback: (es) =>
                  Text(es, {
                    text: () =>
                      pl().catalog?.mbx
                        ? '请在设置的「音效与插件」里导入 .mbx 文件。'
                        : '当前设备尚未提供插件运行环境。',
                    fontSize: fixed(TYPOGRAPHY.micro),
                    color: () => color4f(palette().muted),
                    maxLines: fixed(3),
                  }),
              }),
            ),
        }),
      ),
  });
}
