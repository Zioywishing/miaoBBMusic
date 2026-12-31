import {
  For,
  Show,
  computed,
  fixed,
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
  IconActionButton,
  ProgressBar,
  Row,
  Skeleton,
  Text,
} from '../../components';
import type { PluginDetailItemProjection } from '../../contracts/plugins';
import {
  clampUnit,
  formatModelSize,
  formatSignatureText,
  type PluginDetailStore,
} from '../../stores/plugins';
import { HIT_TARGET_MIN, RADIUS, color4f, type ThemePalette } from '../../theme/tokens';

export const PLUGIN_PANEL_SKELETON_HEIGHT = 132;
const PANEL_SKELETON_ROWS = [0, 1] as const;
const PROGRESS_BAR_HEIGHT = 4;

export interface PluginSectionProps {
  readonly contentWidth: Accessor<number>;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly store: PluginDetailStore;
  readonly interactions: InteractionRegistry;
}

export interface PluginItemSectionProps extends PluginSectionProps {
  readonly item: Accessor<PluginDetailItemProjection>;
}

export function panelSkeletonCard(
  scope: Scope,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  return Card(
    scope,
    {
      palette,
      width: contentWidth,
      height: PLUGIN_PANEL_SKELETON_HEIGHT,
      radius: RADIUS.card,
      outlined: true,
      padding: { top: 18, right: 16, bottom: 18, left: 16 },
      style: fixed({ flexShrink: 0 }),
    },
    Column(
      scope,
      {
        width: '100%',
        height: '100%',
        justify: 'between',
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      ...PANEL_SKELETON_ROWS.map(() =>
        Column(
          scope,
          { width: '100%', gap: 12 },
          Skeleton(scope, {
            width: () => Math.min(Math.max(40, contentWidth() - 32) * 0.42, 140),
            height: fixed(14),
            radius: fixed(6),
            color: () => color4f(palette().soft),
          }),
          Skeleton(scope, {
            width: () => Math.max(40, contentWidth() - 32),
            height: fixed(6),
            radius: fixed(3),
            color: () => color4f(palette().soft),
          }),
        ),
      ),
    ),
  );
}

function makeRefreshButton(scope: Scope, props: PluginSectionProps): LimChild {
  return IconActionButton(scope, {
    icon: fixed('refresh'),
    size: fixed(HIT_TARGET_MIN),
    iconSize: fixed(18),
    tone: fixed('ghost'),
    label: fixed('刷新插件状态'),
    palette: props.palette,
    interactions: props.interactions,
    reduced: props.reduced,
    pressInScroll: true,
    onClick: () => props.store.refresh(),
  });
}

export function PluginLoadingView(scope: Scope, props: PluginSectionProps): LimChild {
  const t = taffy();
  return Column(
    scope,
    {
      width: props.contentWidth,
      gap: 12,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        width: props.contentWidth,
        height: 48,
        align: 'center',
        gap: 6,
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Column(
        scope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          justify: 'center',
          gap: 8,
          padding: { left: 3 },
        },
        Skeleton(scope, {
          width: () => Math.min(props.contentWidth() * 0.46, 180),
          height: fixed(18),
          radius: fixed(6),
          color: () => color4f(props.palette().soft),
        }),
        Skeleton(scope, {
          width: () => Math.min(props.contentWidth() * 0.34, 130),
          height: fixed(12),
          radius: fixed(6),
          color: () => color4f(props.palette().soft),
        }),
      ),
      makeRefreshButton(scope, props),
      Skeleton(scope, {
        width: fixed(76),
        height: fixed(40),
        radius: fixed(20),
        color: () => color4f(props.palette().soft),
      }),
    ),
    Skeleton(scope, {
      width: () => Math.min(props.contentWidth() * 0.52, 210),
      height: fixed(12),
      radius: fixed(6),
      color: () => color4f(props.palette().soft),
      style: fixed({ margin: { left: t.LengthPercentageAuto.length(3) } }),
    }),
    panelSkeletonCard(scope, props.contentWidth, props.palette),
  );
}

export function PluginMissingView(scope: Scope, props: PluginSectionProps): LimChild {
  const t = taffy();
  return Row(
    scope,
    {
      width: props.contentWidth,
      minHeight: HIT_TARGET_MIN,
      align: 'center',
      justify: 'between',
      gap: 8,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Text(scope, {
      text: fixed('未找到这个插件，请确认安装状态。'),
      fontSize: fixed(14),
      fontWeight: fixed(400),
      color: () => color4f(props.palette().muted),
      maxLines: fixed(2),
      style: fixed({
        flexGrow: 1,
        flexShrink: 1,
        minSize: { width: t.Dimension.length(0) },
        padding: { left: t.LengthPercentage.length(5) },
      }),
    }),
    makeRefreshButton(scope, props),
  );
}

export function PluginHeaderSection(scope: Scope, props: PluginItemSectionProps): LimChild {
  const t = taffy();
  const { item, contentWidth, palette } = props;
  return Column(
    scope,
    {
      width: contentWidth,
      gap: 6,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        width: contentWidth,
        minHeight: 48,
        align: 'center',
        gap: 6,
        shrink: 0,
        visual: fixed({ hit: HitMode.PassThroughSelf }),
      },
      Column(
        scope,
        {
          grow: 1,
          shrink: 1,
          minWidth: 0,
          justify: 'center',
          gap: 4,
          padding: { left: 3, right: 3 },
        },
        Text(scope, {
          text: () => item().name,
          fontSize: fixed(17),
          fontWeight: fixed(700),
          color: () => color4f(palette().ink),
          maxLines: fixed(1),
          a11yRole: fixed(A11yRole.Heading),
          a11yLevel: fixed(1),
        }),
        Text(scope, {
          text: () => {
            const cur = item();
            return `${cur.author}  ·  ${cur.version}`;
          },
          fontSize: fixed(12),
          fontWeight: fixed(400),
          color: () => color4f(palette().muted),
          maxLines: fixed(1),
        }),
      ),
      makeRefreshButton(scope, props),
      Show({
        when: () => !item().enabled,
        children: (enableBtnScope) =>
          Button(enableBtnScope, {
            variant: 'primary',
            label: props.store.toggleButtonLabel,
            disabled: () => item().toggleKind === 'none',
            minHitHeight: HIT_TARGET_MIN,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            style: fixed({ minSize: { width: t.Dimension.length(76) } }),
            onClick: () => props.store.toggleEnabled(),
          }),
        fallback: (disableBtnScope) =>
          Button(disableBtnScope, {
            variant: 'secondary',
            label: props.store.toggleButtonLabel,
            disabled: () => item().toggleKind === 'none',
            minHitHeight: HIT_TARGET_MIN,
            palette,
            interactions: props.interactions,
            reduced: props.reduced,
            pressInScroll: true,
            style: fixed({ minSize: { width: t.Dimension.length(76) } }),
            onClick: () => props.store.toggleEnabled(),
          }),
      }),
    ),
    Text(scope, {
      text: () => item().id,
      fontSize: fixed(11),
      fontWeight: fixed(400),
      color: () => color4f(palette().tertiary),
      maxLines: fixed(2),
      style: fixed({
        padding: {
          left: t.LengthPercentage.length(3),
          right: t.LengthPercentage.length(3),
        },
      }),
    }),
  );
}

export function PluginErrorSection(_scope: Scope, props: PluginItemSectionProps): LimChild {
  const t = taffy();
  return Show({
    when: () => {
      const err = props.item().error;
      return err.length > 0 ? err : null;
    },
    children: (errScope, errText) =>
      Text(errScope, {
        text: errText,
        fontSize: fixed(13),
        fontWeight: fixed(400),
        color: () => color4f(props.palette().danger),
        maxLines: fixed(3),
        style: fixed({
          padding: {
            left: t.LengthPercentage.length(3),
            right: t.LengthPercentage.length(3),
          },
        }),
      }),
  });
}

export function PluginMbxVersionSection(_scope: Scope, props: PluginItemSectionProps): LimChild {
  const t = taffy();
  const { item, contentWidth, palette } = props;
  return Show({
    when: props.store.mbx,
    children: (mbxScope) =>
      Column(
        mbxScope,
        {
          width: contentWidth,
          gap: 10,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Text(mbxScope, {
          text: () => formatSignatureText(item()),
          fontSize: fixed(12),
          fontWeight: fixed(400),
          color: () => color4f(palette().muted),
          maxLines: fixed(2),
          style: fixed({
            padding: {
              left: t.LengthPercentage.length(3),
              right: t.LengthPercentage.length(3),
            },
          }),
        }),
        Show({
          when: () => item().canRemove || item().canRollback,
          children: (verScope) =>
            Row(
              verScope,
              {
                width: contentWidth,
                gap: 8,
                align: 'center',
                wrap: true,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Show({
                when: () => item().canRemove,
                children: (rmScope) =>
                  Button(rmScope, {
                    variant: 'secondary',
                    label: props.store.removeButtonLabel,
                    minHitHeight: HIT_TARGET_MIN,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                    style: fixed({ minSize: { width: t.Dimension.length(112) } }),
                    onClick: () => props.store.removePlugin(),
                  }),
              }),
              Show({
                when: () => item().canRollback,
                children: (rbScope) =>
                  Button(rbScope, {
                    variant: 'secondary',
                    label: fixed('回退版本'),
                    minHitHeight: HIT_TARGET_MIN,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                    style: fixed({ minSize: { width: t.Dimension.length(112) } }),
                    onClick: () => props.store.rollbackPlugin(),
                  }),
              }),
            ),
        }),
      ),
  });
}

export function PluginModelsSection(_scope: Scope, props: PluginItemSectionProps): LimChild {
  const t = taffy();
  const { item, contentWidth, palette } = props;

  return Show({
    when: () => item().models,
    children: (_modelsScope, models) =>
      Show({
        when: () => models().progress !== null,
        children: (progressScope) => {
          const barTrackWidth = computed(() => Math.max(1, contentWidth() - 6));
          const progressRatio = computed(() => clampUnit((models().progress ?? 0) / 100));

          return Column(
            progressScope,
            {
              width: contentWidth,
              gap: 10,
              shrink: 0,
              padding: { left: 3, right: 3 },
              visual: fixed({ hit: HitMode.IgnoreSubtree }),
            },
            Text(progressScope, {
              text: () => {
                const m = models();
                const verb = m.importing ? '导入' : '下载';
                return `正在${verb} ${m.selectedName}  ·  ${m.progress ?? 0}%`;
              },
              fontSize: fixed(14),
              fontWeight: fixed(700),
              color: () => color4f(palette().ink),
              maxLines: fixed(1),
            }),
            ProgressBar(progressScope, {
              progress: progressRatio,
              height: fixed(PROGRESS_BAR_HEIGHT),
              width: barTrackWidth,
              trackColor: () => color4f(palette().line),
              fillColor: () => color4f(palette().cta),
              palette,
            }),
          );
        },
        fallback: () =>
          Show({
            when: () => item().enabled,
            children: (lockedScope) =>
              Text(lockedScope, {
                text: () => `${models().selectedName}  ·  停用后可切换模型`,
                fontSize: fixed(13),
                fontWeight: fixed(400),
                color: () => color4f(palette().secondary),
                maxLines: fixed(2),
                style: fixed({
                  padding: {
                    left: t.LengthPercentage.length(3),
                    right: t.LengthPercentage.length(3),
                  },
                }),
              }),
            fallback: (pickerScope) =>
              Column(
                pickerScope,
                {
                  width: contentWidth,
                  gap: 10,
                  shrink: 0,
                  visual: fixed({ hit: HitMode.PassThroughSelf }),
                },
                Text(pickerScope, {
                  text: fixed('离线模型'),
                  fontSize: fixed(15),
                  fontWeight: fixed(700),
                  color: () => color4f(palette().ink),
                  maxLines: fixed(1),
                  a11yRole: fixed(A11yRole.Heading),
                  a11yLevel: fixed(2),
                  style: fixed({ padding: { left: t.LengthPercentage.length(3) } }),
                }),
                For({
                  each: () => models().items,
                  key: (m) => m.id,
                  children: (rowScope, model) =>
                    Row(
                      rowScope,
                      {
                        width: contentWidth,
                        minHeight: 46,
                        align: 'center',
                        gap: 8,
                        shrink: 0,
                        visual: fixed({ hit: HitMode.PassThroughSelf }),
                      },
                      Column(
                        rowScope,
                        {
                          grow: 1,
                          shrink: 1,
                          minWidth: 0,
                          justify: 'center',
                          gap: 4,
                          padding: { left: 3, right: 3 },
                        },
                        Text(rowScope, {
                          text: () => model().name,
                          fontSize: fixed(14),
                          fontWeight: () => (model().selected ? 700 : 400),
                          color: () => color4f(palette().ink),
                          maxLines: fixed(1),
                        }),
                        Text(rowScope, {
                          text: () => {
                            const m = model();
                            return `${formatModelSize(m.sizeBytes)}  ·  ${m.local ? '已下载' : '启用时下载'}`;
                          },
                          fontSize: fixed(12),
                          fontWeight: fixed(400),
                          color: () => color4f(palette().muted),
                          maxLines: fixed(1),
                        }),
                      ),
                      Show({
                        when: () => model().selected,
                        children: (selScope) =>
                          Button(selScope, {
                            variant: 'primary',
                            label: fixed('已选'),
                            a11yLabel: () => `${model().name} 已选`,
                            minHitHeight: HIT_TARGET_MIN,
                            palette,
                            interactions: props.interactions,
                            reduced: props.reduced,
                            pressInScroll: true,
                            style: fixed({ minSize: { width: t.Dimension.length(76) } }),
                            onClick: () => props.store.selectModel(model().id),
                          }),
                        fallback: (unselScope) =>
                          Button(unselScope, {
                            variant: 'secondary',
                            label: fixed('选用'),
                            a11yLabel: () => `选用 ${model().name}`,
                            minHitHeight: HIT_TARGET_MIN,
                            palette,
                            interactions: props.interactions,
                            reduced: props.reduced,
                            pressInScroll: true,
                            style: fixed({ minSize: { width: t.Dimension.length(76) } }),
                            onClick: () => props.store.selectModel(model().id),
                          }),
                      }),
                    ),
                }),
                Show({
                  when: () => models().canRemoveModel,
                  children: (rmModelScope) =>
                    Row(
                      rmModelScope,
                      { width: contentWidth, align: 'start', shrink: 0 },
                      Button(rmModelScope, {
                        variant: 'secondary',
                        label: fixed('移除所选模型'),
                        minHitHeight: HIT_TARGET_MIN,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                        style: fixed({ minSize: { width: t.Dimension.length(132) } }),
                        onClick: () => props.store.removeSelectedModel(),
                      }),
                    ),
                  fallback: (importModelScope) =>
                    Column(
                      importModelScope,
                      {
                        width: contentWidth,
                        align: 'start',
                        gap: 8,
                        shrink: 0,
                        visual: fixed({ hit: HitMode.PassThroughSelf }),
                      },
                      Show({
                        when: () => {
                          const fn = models().selectedFilename;
                          return fn.length > 0 ? fn : null;
                        },
                        children: (fnScope, filename) =>
                          Text(fnScope, {
                            text: filename,
                            fontSize: fixed(12),
                            fontWeight: fixed(400),
                            color: () => color4f(palette().muted),
                            maxLines: fixed(2),
                            style: fixed({
                              padding: {
                                left: t.LengthPercentage.length(3),
                                right: t.LengthPercentage.length(3),
                              },
                            }),
                          }),
                      }),
                      Button(importModelScope, {
                        variant: 'secondary',
                        label: fixed('导入本地文件'),
                        minHitHeight: HIT_TARGET_MIN,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                        style: fixed({ minSize: { width: t.Dimension.length(132) } }),
                        onClick: () => props.store.importSelectedModel(),
                      }),
                    ),
                }),
              ),
          }),
      }),
  });
}

export function PluginDisabledSection(scope: Scope, props: PluginItemSectionProps): LimChild {
  const { item, contentWidth, palette } = props;
  return Column(
    scope,
    {
      width: contentWidth,
      gap: 16,
      shrink: 0,
      padding: { left: 3, right: 3 },
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => {
        const desc = item().description;
        return desc.length > 0 ? desc : null;
      },
      children: (descScope, descText) =>
        Text(descScope, {
          text: descText,
          fontSize: fixed(14),
          fontWeight: fixed(400),
          color: () => color4f(palette().secondary),
          maxLines: fixed(5),
        }),
    }),
    Text(scope, {
      text: fixed(
        '只启用你信任的插件。启用后将加载插件自带的 LIM 界面，关闭界面后音效和任务仍可运行。',
      ),
      fontSize: fixed(13),
      fontWeight: fixed(400),
      color: () => color4f(palette().muted),
      maxLines: fixed(4),
    }),
  );
}

export function PluginStatusAndControllerSection(
  scope: Scope,
  props: PluginItemSectionProps,
): LimChild {
  const t = taffy();
  const { item, contentWidth, palette } = props;

  return Column(
    scope,
    {
      width: contentWidth,
      gap: 12,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Show({
      when: () => {
        const st = props.store.statusText();
        return st.length > 0 ? st : null;
      },
      children: (statusScope, statusText) =>
        Text(statusScope, {
          text: statusText,
          fontSize: fixed(13),
          fontWeight: fixed(400),
          color: () => color4f(palette().muted),
          maxLines: fixed(2),
          style: fixed({
            padding: {
              left: t.LengthPercentage.length(3),
              right: t.LengthPercentage.length(3),
            },
          }),
        }),
    }),
    Show({
      when: () => {
        const info = props.store.frameInfo();
        return info !== null && info.length > 0 ? info : null;
      },
      children: (frameScope, frameInfo) =>
        Text(frameScope, {
          text: frameInfo,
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
    }),
    Show({
      when: () => item().controller,
      children: (ctrlScope, controller) =>
        Column(
          ctrlScope,
          {
            width: contentWidth,
            gap: 10,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Show({
            when: () => {
              const err = controller().error;
              return err !== null && err.length > 0 ? err : null;
            },
            children: (errScope, ctrlErr) =>
              Column(
                errScope,
                { width: contentWidth, align: 'start', gap: 8, shrink: 0 },
                Text(errScope, {
                  text: ctrlErr,
                  fontSize: fixed(13),
                  fontWeight: fixed(400),
                  color: () => color4f(palette().danger),
                  maxLines: fixed(3),
                  style: fixed({
                    padding: {
                      left: t.LengthPercentage.length(3),
                      right: t.LengthPercentage.length(3),
                    },
                  }),
                }),
                Button(errScope, {
                  variant: 'secondary',
                  label: fixed('重试控制器'),
                  minHitHeight: HIT_TARGET_MIN,
                  palette,
                  interactions: props.interactions,
                  reduced: props.reduced,
                  pressInScroll: true,
                  style: fixed({ minSize: { width: t.Dimension.length(112) } }),
                  onClick: () => props.store.reloadPlugin(),
                }),
              ),
          }),
          Show({
            when: props.store.controllerJob,
            children: (jobScope, job) =>
              Column(
                jobScope,
                { width: contentWidth, gap: 8, shrink: 0 },
                Text(jobScope, {
                  text: () => job().text,
                  fontSize: fixed(13),
                  fontWeight: fixed(400),
                  color: () => color4f(job().failed ? palette().danger : palette().muted),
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
                    const lbl = job().buttonLabel;
                    return lbl !== null && lbl.length > 0 ? lbl : null;
                  },
                  children: (jobBtnScope, btnLabel) =>
                    Button(jobBtnScope, {
                      variant: 'secondary',
                      label: btnLabel,
                      minHitHeight: HIT_TARGET_MIN,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      style: computed<TaffyStyle>(() => ({
                        size: { width: t.Dimension.length(contentWidth()) },
                      })),
                      onClick: () => props.store.triggerControllerJob(),
                    }),
                }),
              ),
          }),
          Show({
            when: () => controller().commands.length > 0,
            children: (cmdsScope) =>
              Column(
                cmdsScope,
                { width: contentWidth, gap: 10, shrink: 0 },
                For({
                  each: () => controller().commands,
                  key: (cmd) => cmd.key,
                  children: (cmdScope, cmd) =>
                    Button(cmdScope, {
                      variant: 'primary',
                      label: () => cmd().label,
                      minHitHeight: HIT_TARGET_MIN,
                      palette,
                      interactions: props.interactions,
                      reduced: props.reduced,
                      pressInScroll: true,
                      style: computed<TaffyStyle>(() => ({
                        size: { width: t.Dimension.length(contentWidth()) },
                      })),
                      onClick: () => props.store.runControllerCommand(cmd().key),
                    }),
                }),
              ),
          }),
        ),
    }),
  );
}
