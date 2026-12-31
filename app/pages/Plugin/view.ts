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
  type TaffyStyle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import {
  A11yRole,
  DragPhase,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import {
  Button,
  Card,
  Chip,
  Column,
  Row,
  ScrollView,
  Skeleton,
  Switch,
  Text,
} from '../../components';
import type {
  M2PageFrame,
  PluginDetailProjection,
  PluginParamProjection,
} from '../../contracts/m2';
import type { PageInput } from '../../contracts/sections';
import { emitUiIntent } from '../../native/uiIntents';
import {
  EMPTY_PLUGIN_DETAIL,
  clampUnit,
  createPluginDetailStore,
  formatSignatureText,
  type PluginDetailStore,
} from '../../stores/plugins';
import {
  HIT_TARGET_MIN,
  RADIUS,
  color4f,
  edgeMargin,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import { ExtensionPanelSurface } from './ExtensionPanelSurface';

export const PLUGIN_DETAIL_MAX_CONTENT_WIDTH = 640;
export const PLUGIN_PANEL_SKELETON_HEIGHT = 132;
const PANEL_SKELETON_ROWS = [0, 1] as const;
const ROUTING_SKELETON_CHIPS = [0, 1, 2] as const;
const SLIDER_INSET = 10;
const SLIDER_TRACK_HEIGHT = 4;
const SLIDER_THUMB_SIZE = 16;
const SLIDER_THUMB_RADIUS = SLIDER_THUMB_SIZE * 0.5;
const SLIDER_HIT_HEIGHT = HIT_TARGET_MIN;
const PROGRESS_BAR_HEIGHT = 4;

export type PluginDetailPageAddress = PageInput & {
  readonly viewportHeight: number;
  readonly failed: boolean;
  readonly generation: string;
};

export interface PluginDetailPageContext {
  readonly address: Accessor<PluginDetailPageAddress>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
}

export interface MountedPluginDetailPage {
  readonly node: LimChild;
  readonly sync: (address: PluginDetailPageAddress) => void;
}

export interface PluginDetailViewProps {
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly frame: Accessor<M2PageFrame>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly store: PluginDetailStore;
  readonly interactions: InteractionRegistry;
}

function readFrame(address: PluginDetailPageAddress): M2PageFrame {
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

function toDetailProjection(address: PluginDetailPageAddress): PluginDetailProjection {
  const data = address.snapshot?.pluginDetailData;
  if (data !== undefined && data !== null) {
    return data;
  }
  return {
    ...EMPTY_PLUGIN_DETAIL,
    pluginId: typeof address.params?.id === 'string' ? address.params.id : '',
    loading: address.snapshot?.pending ?? address.loading,
  };
}

function panelSkeletonCard(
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

function routingSkeletonBlock(
  scope: Scope,
  contentWidth: Accessor<number>,
  palette: Accessor<ThemePalette>,
): LimChild {
  return Column(
    scope,
    {
      width: contentWidth,
      gap: 12,
      padding: { top: 6 },
      shrink: 0,
      visual: fixed({ hit: HitMode.IgnoreSubtree }),
    },
    Skeleton(scope, {
      width: () => Math.min(contentWidth() * 0.42, 160),
      height: fixed(16),
      radius: fixed(6),
      color: () => color4f(palette().soft),
    }),
    Row(
      scope,
      { width: contentWidth, gap: 8, wrap: true },
      ...ROUTING_SKELETON_CHIPS.map(() =>
        Skeleton(scope, {
          width: fixed(88),
          height: fixed(40),
          radius: fixed(20),
          color: () => color4f(palette().soft),
        }),
      ),
    ),
    Skeleton(scope, {
      width: contentWidth,
      height: fixed(40),
      radius: fixed(20),
      color: () => color4f(palette().soft),
    }),
  );
}

function ParamSliderRow(
  scope: Scope,
  props: {
    readonly param: Accessor<PluginParamProjection>;
    readonly contentWidth: Accessor<number>;
    readonly ready: Accessor<boolean>;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly onChange: (normalized: number) => void;
  },
): LimChild {
  const t = taffy();
  const railWidth = computed(() => Math.max(1, props.contentWidth() - SLIDER_INSET * 2));
  const unitValue = computed(() => clampUnit(props.param().value));

  const emitFromLocalX = (localX: number | undefined): void => {
    if (!props.ready() || localX === undefined || !Number.isFinite(localX)) return;
    const w = railWidth();
    if (w <= 0) return;
    props.onChange(clampUnit(localX / w));
  };

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (_handle, pointer) => {
      emitFromLocalX(pointer?.localPos?.[0]);
    },
    onDragEvent: (ev) => {
      if (ev.phase === DragPhase.Cancel) return;
      emitFromLocalX(ev.pointer.localPos?.[0]);
    },
    dragAxis: 'horizontal',
    trackPress: true,
    trackHover: false,
    a11y: () => {
      const p = props.param();
      const hasStep = p.step > 0 && p.max > p.min;
      return {
        role: A11yRole.Slider,
        label: p.label,
        value: p.displayText,
        numericValue: clampUnit(p.value),
        minNumericValue: 0,
        maxNumericValue: 1,
        ...(hasStep ? { numericValueStep: p.step / (p.max - p.min) } : {}),
        disabled: !props.ready(),
      };
    },
  });

  const sliderOuterStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.position = t.Position.Relative;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(railWidth());
    st.size.height = t.Dimension.length(SLIDER_HIT_HEIGHT);
    st.margin.left = t.LengthPercentageAuto.length(SLIDER_INSET);
    st.margin.right = t.LengthPercentageAuto.length(SLIDER_INSET);
    return st;
  });

  const sliderOuterVisual = (): VisualSpec => {
    const disabled = !props.ready();
    return {
      hit: HitMode.Auto,
      ...(disabled ? { layer: { opacity: 0.45 } } : {}),
    };
  };

  const trackTop = (SLIDER_HIT_HEIGHT - SLIDER_TRACK_HEIGHT) * 0.5;
  const trackBgStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.position = t.Position.Absolute;
    st.inset.left = t.LengthPercentageAuto.length(0);
    st.inset.top = t.LengthPercentageAuto.length(trackTop);
    st.size.width = t.Dimension.length(railWidth());
    st.size.height = t.Dimension.length(SLIDER_TRACK_HEIGHT);
    return st;
  });

  const trackBgVisual = (): VisualSpec => {
    const w = railWidth();
    return {
      shape: {
        kind: 'RRect',
        rect: { x: 0, y: 0, width: w, height: SLIDER_TRACK_HEIGHT },
        radius: SLIDER_TRACK_HEIGHT * 0.5,
      },
      hit: HitMode.IgnoreSubtree,
      content: [
        {
          op: 'shape',
          paint: { color: color4f(props.palette().soft), antiAlias: true },
        },
      ],
    };
  };

  const fillWidth = computed(() => {
    const v = unitValue();
    if (v <= 0) return 0;
    return Math.min(railWidth(), Math.max(SLIDER_TRACK_HEIGHT, railWidth() * v));
  });

  const trackFillStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.position = t.Position.Absolute;
    st.inset.left = t.LengthPercentageAuto.length(0);
    st.inset.top = t.LengthPercentageAuto.length(trackTop);
    st.size.width = t.Dimension.length(fillWidth());
    st.size.height = t.Dimension.length(SLIDER_TRACK_HEIGHT);
    return st;
  });

  const trackFillVisual = (): VisualSpec => {
    const w = fillWidth();
    if (w <= 0) {
      return { hit: HitMode.IgnoreSubtree };
    }
    return {
      shape: {
        kind: 'RRect',
        rect: { x: 0, y: 0, width: w, height: SLIDER_TRACK_HEIGHT },
        radius: SLIDER_TRACK_HEIGHT * 0.5,
      },
      hit: HitMode.IgnoreSubtree,
      content: [
        {
          op: 'shape',
          paint: { color: color4f(props.palette().cta), antiAlias: true },
        },
      ],
    };
  };

  const thumbTop = (SLIDER_HIT_HEIGHT - SLIDER_THUMB_SIZE) * 0.5;
  const thumbLeft = computed(() => {
    const w = railWidth();
    const maxCenter = Math.max(SLIDER_THUMB_RADIUS, w - SLIDER_THUMB_RADIUS);
    const cx = Math.max(SLIDER_THUMB_RADIUS, Math.min(maxCenter, w * unitValue()));
    return cx - SLIDER_THUMB_RADIUS;
  });

  const thumbStyle = computed<TaffyStyleFull>(() => {
    const st = t.Style.default();
    st.position = t.Position.Absolute;
    st.inset.left = t.LengthPercentageAuto.length(thumbLeft());
    st.inset.top = t.LengthPercentageAuto.length(thumbTop);
    st.size.width = t.Dimension.length(SLIDER_THUMB_SIZE);
    st.size.height = t.Dimension.length(SLIDER_THUMB_SIZE);
    return st;
  });

  const thumbVisual = (): VisualSpec => {
    const p = props.palette();
    return {
      shape: {
        kind: 'RRect',
        rect: { x: 0, y: 0, width: SLIDER_THUMB_SIZE, height: SLIDER_THUMB_SIZE },
        radius: SLIDER_THUMB_RADIUS,
      },
      hit: HitMode.IgnoreSubtree,
      underlay: [
        {
          op: 'shape',
          paint: { color: color4f('#ffffff'), antiAlias: true },
        },
        {
          op: 'shape',
          geometry: {
            kind: 'RRect',
            rect: {
              x: 0.5,
              y: 0.5,
              width: SLIDER_THUMB_SIZE - 1,
              height: SLIDER_THUMB_SIZE - 1,
            },
            radius: SLIDER_THUMB_RADIUS - 0.5,
          },
          paint: {
            style: 'Stroke',
            strokeWidth: 1,
            color: color4f(p.strong),
            antiAlias: true,
          },
        },
      ],
    };
  };

  return Column(
    scope,
    {
      width: props.contentWidth,
      gap: 4,
      shrink: 0,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    Row(
      scope,
      {
        width: props.contentWidth,
        align: 'center',
        justify: 'between',
        gap: 8,
        padding: { left: 3, right: 3 },
        visual: fixed({ hit: HitMode.IgnoreSubtree }),
      },
      Text(scope, {
        text: () => props.param().label,
        fontSize: fixed(14),
        fontWeight: fixed(700),
        color: () => color4f(props.palette().ink, props.ready() ? 1 : 0.45),
        maxLines: fixed(1),
        style: fixed({ flexShrink: 1, minSize: { width: t.Dimension.length(0) } }),
      }),
      Text(scope, {
        text: () => props.param().displayText,
        fontSize: fixed(13),
        fontWeight: fixed(500),
        color: () => color4f(props.palette().secondary, props.ready() ? 1 : 0.45),
        maxLines: fixed(1),
        style: fixed({ flexShrink: 0 }),
      }),
    ),
    LimNode(
      {
        style: sliderOuterStyle,
        visual: sliderOuterVisual,
        attach: interactive.attach,
      },
      LimNode({ style: trackBgStyle, visual: trackBgVisual }),
      LimNode({ style: trackFillStyle, visual: trackFillVisual }),
      LimNode({ style: thumbStyle, visual: thumbVisual }),
    ),
  );
}

export function PluginDetailView(scope: Scope, props: PluginDetailViewProps): LimChild {
  const t = taffy();

  const palette = computed(() => resolvePalette(props.dark()));
  const contentWidth = computed(() =>
    Math.min(Math.max(1, props.frame().width), PLUGIN_DETAIL_MAX_CONTENT_WIDTH),
  );

  const pageContentStyle = computed<TaffyStyle>(() => {
    const f = props.frame();
    const w = props.width();
    const available = Math.max(1, f.width);
    const colW = Math.min(available, PLUGIN_DETAIL_MAX_CONTENT_WIDTH);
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

  const makeRefreshButton = (btnScope: Scope): LimChild =>
    Button(btnScope, {
      variant: 'ghost',
      icon: fixed('refresh'),
      iconSize: fixed(18),
      minHitHeight: HIT_TARGET_MIN,
      color: () => palette().muted,
      a11yLabel: fixed('刷新插件状态'),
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
    });

  const body = Show({
    when: props.store.activeItem,
    fallback: () =>
      Show({
        when: props.store.loading,
        children: (loadingScope) =>
          Column(
            loadingScope,
            {
              width: contentWidth,
              gap: 12,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Row(
              loadingScope,
              {
                width: contentWidth,
                height: 48,
                align: 'center',
                gap: 6,
                shrink: 0,
                visual: fixed({ hit: HitMode.PassThroughSelf }),
              },
              Column(
                loadingScope,
                {
                  grow: 1,
                  shrink: 1,
                  minWidth: 0,
                  justify: 'center',
                  gap: 8,
                  padding: { left: 3 },
                },
                Skeleton(loadingScope, {
                  width: () => Math.min(contentWidth() * 0.46, 180),
                  height: fixed(18),
                  radius: fixed(6),
                  color: () => color4f(palette().soft),
                }),
                Skeleton(loadingScope, {
                  width: () => Math.min(contentWidth() * 0.34, 130),
                  height: fixed(12),
                  radius: fixed(6),
                  color: () => color4f(palette().soft),
                }),
              ),
              makeRefreshButton(loadingScope),
              Skeleton(loadingScope, {
                width: fixed(76),
                height: fixed(40),
                radius: fixed(20),
                color: () => color4f(palette().soft),
              }),
            ),
            Skeleton(loadingScope, {
              width: () => Math.min(contentWidth() * 0.52, 210),
              height: fixed(12),
              radius: fixed(6),
              color: () => color4f(palette().soft),
              style: fixed({ margin: { left: t.LengthPercentageAuto.length(3) } }),
            }),
            panelSkeletonCard(loadingScope, contentWidth, palette),
          ),
        fallback: (missingScope) =>
          Row(
            missingScope,
            {
              width: contentWidth,
              minHeight: HIT_TARGET_MIN,
              align: 'center',
              justify: 'between',
              gap: 8,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Text(missingScope, {
              text: fixed('未找到这个插件，请确认安装状态。'),
              fontSize: fixed(14),
              fontWeight: fixed(400),
              color: () => color4f(palette().muted),
              maxLines: fixed(2),
              style: fixed({
                flexGrow: 1,
                flexShrink: 1,
                minSize: { width: t.Dimension.length(0) },
                padding: { left: t.LengthPercentage.length(5) },
              }),
            }),
            makeRefreshButton(missingScope),
          ),
      }),
    children: (detailScope, item) => {
      const controlsReady = computed<boolean>(() => {
        const cur = item();
        return cur.connected && cur.ready;
      });

      const headerSection = Column(
        detailScope,
        {
          width: contentWidth,
          gap: 6,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Row(
          detailScope,
          {
            width: contentWidth,
            minHeight: 48,
            align: 'center',
            gap: 6,
            shrink: 0,
            visual: fixed({ hit: HitMode.PassThroughSelf }),
          },
          Column(
            detailScope,
            {
              grow: 1,
              shrink: 1,
              minWidth: 0,
              justify: 'center',
              gap: 4,
              padding: { left: 3, right: 3 },
            },
            Text(detailScope, {
              text: () => item().name,
              fontSize: fixed(17),
              fontWeight: fixed(700),
              color: () => color4f(palette().ink),
              maxLines: fixed(1),
              a11yRole: fixed(A11yRole.Heading),
              a11yLevel: fixed(1),
            }),
            Text(detailScope, {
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
          makeRefreshButton(detailScope),
          Show({
            when: () => !item().enabled,
            children: (enableBtnScope) =>
              Button(enableBtnScope, {
                variant: 'primary',
                label: () => item().buttonLabel,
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
                label: () => item().buttonLabel,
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
        Text(detailScope, {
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

      const errorSection = Show({
        when: () => {
          const err = item().error;
          return err.length > 0 ? err : null;
        },
        children: (errScope, errText) =>
          Text(errScope, {
            text: errText,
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
      });

      const mbxVersionSection = Show({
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
                        label: () => item().removeLabel,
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

      const modelsSection = Show({
        when: () => item().models,
        children: (modelsScope, models) =>
          Show({
            when: () => models().progress !== null,
            children: (progressScope) => {
              const barTrackWidth = computed(() => Math.max(1, contentWidth() - 6));
              const progressRatio = computed(() => clampUnit((models().progress ?? 0) / 100));
              const fillW = computed(() => barTrackWidth() * progressRatio());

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
                LimNode(
                  {
                    style: computed<TaffyStyleFull>(() => {
                      const st = t.Style.default();
                      st.position = t.Position.Relative;
                      st.flexShrink = 0;
                      st.size.width = t.Dimension.length(barTrackWidth());
                      st.size.height = t.Dimension.length(PROGRESS_BAR_HEIGHT);
                      return st;
                    }),
                    visual: (): VisualSpec => {
                      const w = barTrackWidth();
                      return {
                        shape: {
                          kind: 'RRect',
                          rect: { x: 0, y: 0, width: w, height: PROGRESS_BAR_HEIGHT },
                          radius: PROGRESS_BAR_HEIGHT * 0.5,
                        },
                        hit: HitMode.IgnoreSubtree,
                        underlay: [
                          {
                            op: 'shape',
                            paint: { color: color4f(palette().line), antiAlias: true },
                          },
                        ],
                      };
                    },
                  },
                  LimNode({
                    style: computed<TaffyStyleFull>(() => {
                      const st = t.Style.default();
                      st.position = t.Position.Absolute;
                      st.inset.left = t.LengthPercentageAuto.length(0);
                      st.inset.top = t.LengthPercentageAuto.length(0);
                      st.size.width = t.Dimension.length(fillW());
                      st.size.height = t.Dimension.length(PROGRESS_BAR_HEIGHT);
                      return st;
                    }),
                    visual: (): VisualSpec => {
                      const w = fillW();
                      if (w <= 0) return { hit: HitMode.IgnoreSubtree };
                      return {
                        shape: {
                          kind: 'RRect',
                          rect: { x: 0, y: 0, width: w, height: PROGRESS_BAR_HEIGHT },
                          radius: PROGRESS_BAR_HEIGHT * 0.5,
                        },
                        hit: HitMode.IgnoreSubtree,
                        content: [
                          {
                            op: 'shape',
                            paint: { color: color4f(palette().cta), antiAlias: true },
                          },
                        ],
                      };
                    },
                  }),
                ),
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
                                return `${m.sizeMbText}  ·  ${m.local ? '已下载' : '启用时下载'}`;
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

      const enabledOrDisabledSection = Show({
        when: () => item().enabled,
        fallback: (disabledScope) =>
          Column(
            disabledScope,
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
            Text(disabledScope, {
              text: fixed(
                '只启用你信任的插件。启用后将加载插件自带的 LIM 界面，关闭界面后音效和任务仍可运行。',
              ),
              fontSize: fixed(13),
              fontWeight: fixed(400),
              color: () => color4f(palette().muted),
              maxLines: fixed(4),
            }),
          ),
        children: (enabledScope) =>
          Column(
            enabledScope,
            {
              width: contentWidth,
              gap: 12,
              shrink: 0,
              visual: fixed({ hit: HitMode.PassThroughSelf }),
            },
            Show({
              when: () => {
                const st = item().statusText;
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
                const info = item().frameInfo;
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
                    when: () => controller().job,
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
            Show({
              when: () => item().hasPanel,
              children: () =>
                Show({
                  when: () => item().panel?.state === 'ready',
                  children: (readyPanelScope) =>
                    ExtensionPanelSurface(readyPanelScope, {
                      pluginId: () => item().id,
                      mount: () => item().panel?.mount,
                      width: contentWidth,
                      height: () => item().panel?.height ?? 0,
                      revision: () => item().panel?.revision ?? 0,
                      hits: props.store.panelHits,
                      interactive: controlsReady,
                      interactions: props.interactions,
                      onHit: (hitIndex, mount, revision) =>
                        props.store.panelHit(hitIndex, mount, revision),
                      onSlider: (hitIndex, value, mount, paramIndex) =>
                        props.store.panelSlider(hitIndex, value, mount, paramIndex),
                    }),
                  fallback: () =>
                    Show({
                      when: () => item().panel?.state === 'error',
                      children: (panelErrScope) =>
                        Column(
                          panelErrScope,
                          { width: contentWidth, align: 'start', gap: 8, shrink: 0 },
                          Text(panelErrScope, {
                            text: () => item().panel?.error ?? '',
                            fontSize: fixed(13),
                            fontWeight: fixed(400),
                            color: () => color4f(palette().danger),
                            maxLines: fixed(4),
                            style: fixed({
                              padding: {
                                left: t.LengthPercentage.length(3),
                                right: t.LengthPercentage.length(3),
                              },
                            }),
                          }),
                          Button(panelErrScope, {
                            variant: 'secondary',
                            label: fixed('重载面板'),
                            minHitHeight: HIT_TARGET_MIN,
                            palette,
                            interactions: props.interactions,
                            reduced: props.reduced,
                            pressInScroll: true,
                            style: fixed({ minSize: { width: t.Dimension.length(96) } }),
                            onClick: () => props.store.reloadPlugin(),
                          }),
                        ),
                      fallback: (panelLoadScope) =>
                        panelSkeletonCard(panelLoadScope, contentWidth, palette),
                    }),
                }),
              fallback: (controlsScope) =>
                Column(
                  controlsScope,
                  {
                    width: contentWidth,
                    gap: 12,
                    shrink: 0,
                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                  },
                  Show({
                    when: () => item().presets.length > 0,
                    children: (presetsScope) =>
                      Row(
                        presetsScope,
                        {
                          width: contentWidth,
                          gap: 6,
                          wrap: true,
                          align: 'center',
                          shrink: 0,
                          visual: fixed({ hit: HitMode.PassThroughSelf }),
                        },
                        For({
                          each: () => item().presets,
                          key: (p) => p.index,
                          children: (chipScope, preset) =>
                            Chip(chipScope, {
                              label: () => preset().label,
                              selected: () => preset().active,
                              disabled: () => !controlsReady(),
                              palette,
                              interactions: props.interactions,
                              reduced: props.reduced,
                              pressInScroll: true,
                              onClick: () => props.store.setPreset(preset().index),
                            }),
                        }),
                      ),
                  }),
                  Show({
                    when: () => item().parameters.length > 0,
                    children: (paramsScope) =>
                      Column(
                        paramsScope,
                        {
                          width: contentWidth,
                          gap: 12,
                          shrink: 0,
                          visual: fixed({ hit: HitMode.PassThroughSelf }),
                        },
                        For({
                          each: () => item().parameters,
                          key: (p) => (p.id.length > 0 ? `${p.id}:${p.index}` : String(p.index)),
                          children: (paramScope, param) =>
                            Show({
                              when: () => param().isBoolean,
                              children: (boolScope) =>
                                Row(
                                  boolScope,
                                  {
                                    width: contentWidth,
                                    minHeight: 48,
                                    align: 'center',
                                    justify: 'between',
                                    gap: 12,
                                    padding: { left: 3, right: 3 },
                                    shrink: 0,
                                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                                  },
                                  Text(boolScope, {
                                    text: () => param().label,
                                    fontSize: fixed(14),
                                    fontWeight: fixed(700),
                                    color: () => color4f(palette().ink, controlsReady() ? 1 : 0.45),
                                    maxLines: fixed(1),
                                    style: fixed({
                                      flexGrow: 1,
                                      flexShrink: 1,
                                      minSize: { width: t.Dimension.length(0) },
                                    }),
                                  }),
                                  Switch(boolScope, {
                                    checked: () => param().value >= 0.5,
                                    disabled: () => !controlsReady(),
                                    palette,
                                    interactions: props.interactions,
                                    reduced: props.reduced,
                                    pressInScroll: true,
                                    a11yLabel: () => param().label,
                                    onChange: (next) =>
                                      props.store.setParam(param().index, next ? 1 : 0),
                                  }),
                                ),
                              fallback: (sliderScope) =>
                                ParamSliderRow(sliderScope, {
                                  param,
                                  contentWidth,
                                  ready: controlsReady,
                                  palette,
                                  interactions: props.interactions,
                                  onChange: (normalized) =>
                                    props.store.setParam(param().index, normalized),
                                }),
                            }),
                        }),
                      ),
                  }),
                  Show({
                    when: () => item().tasks.length > 0,
                    children: (tasksScope) =>
                      Column(
                        tasksScope,
                        { width: contentWidth, gap: 10, shrink: 0 },
                        For({
                          each: () => item().tasks,
                          key: (task) => task.id,
                          children: (taskScope, task) =>
                            Button(taskScope, {
                              variant: 'secondary',
                              label: () => task().label,
                              disabled: () => !controlsReady() || item().running,
                              minHitHeight: HIT_TARGET_MIN,
                              palette,
                              interactions: props.interactions,
                              reduced: props.reduced,
                              pressInScroll: true,
                              style: computed<TaffyStyle>(() => ({
                                size: { width: t.Dimension.length(contentWidth()) },
                              })),
                              onClick: () => props.store.runTask(task().id),
                            }),
                        }),
                      ),
                  }),
                  Show({
                    when: () => {
                      const res = item().taskResultText;
                      return res.length > 0 ? res : null;
                    },
                    children: (resScope, resultText) =>
                      Text(resScope, {
                        text: resultText,
                        fontSize: fixed(13),
                        fontWeight: fixed(400),
                        color: () => color4f(palette().secondary),
                        maxLines: fixed(6),
                        style: fixed({
                          padding: {
                            left: t.LengthPercentage.length(3),
                            right: t.LengthPercentage.length(3),
                          },
                        }),
                      }),
                  }),
                ),
            }),
            Show({
              when: () => item().routing,
              children: (_routingScope, routing) =>
                Show({
                  when: () => controlsReady() && routing().ready,
                  children: (readyRouteScope) =>
                    Column(
                      readyRouteScope,
                      {
                        width: contentWidth,
                        gap: 10,
                        padding: { top: 6 },
                        shrink: 0,
                        visual: fixed({ hit: HitMode.PassThroughSelf }),
                      },
                      Text(readyRouteScope, {
                        text: () => {
                          const active = routing().activeLabel;
                          return `分轨效果  ·  ${active.length > 0 ? active : '原始分轨'}`;
                        },
                        fontSize: fixed(14),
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
                      Show({
                        when: () => routing().presets.length > 0,
                        children: (rPresetsScope) =>
                          Row(
                            rPresetsScope,
                            {
                              width: contentWidth,
                              gap: 6,
                              wrap: true,
                              align: 'center',
                              shrink: 0,
                              visual: fixed({ hit: HitMode.PassThroughSelf }),
                            },
                            For({
                              each: () => routing().presets,
                              key: (p) => p.id,
                              children: (rpScope, rp) =>
                                Chip(rpScope, {
                                  label: () => rp().label,
                                  selected: () => rp().active,
                                  palette,
                                  interactions: props.interactions,
                                  reduced: props.reduced,
                                  pressInScroll: true,
                                  onClick: () => props.store.selectGraphPreset(rp().id),
                                }),
                            }),
                          ),
                      }),
                      Button(readyRouteScope, {
                        variant: 'secondary',
                        label: fixed('管理分轨场景'),
                        minHitHeight: HIT_TARGET_MIN,
                        palette,
                        interactions: props.interactions,
                        reduced: props.reduced,
                        pressInScroll: true,
                        style: computed<TaffyStyle>(() => ({
                          size: { width: t.Dimension.length(contentWidth()) },
                        })),
                        onClick: () => props.store.openGraphMenu(),
                      }),
                    ),
                  fallback: (skelRouteScope) =>
                    routingSkeletonBlock(skelRouteScope, contentWidth, palette),
                }),
            }),
            Show({
              when: () => item().order,
              children: (orderScope, order) =>
                Column(
                  orderScope,
                  {
                    width: contentWidth,
                    gap: 8,
                    shrink: 0,
                    visual: fixed({ hit: HitMode.PassThroughSelf }),
                  },
                  Text(orderScope, {
                    text: () => {
                      const o = order();
                      return `实时音效顺序  ${o.index + 1} / ${o.count}`;
                    },
                    fontSize: fixed(13),
                    fontWeight: fixed(700),
                    color: () => color4f(palette().ink),
                    maxLines: fixed(1),
                    style: fixed({ padding: { left: t.LengthPercentage.length(3) } }),
                  }),
                  Row(
                    orderScope,
                    {
                      width: contentWidth,
                      gap: 8,
                      align: 'center',
                      shrink: 0,
                      visual: fixed({ hit: HitMode.PassThroughSelf }),
                    },
                    Show({
                      when: () => order().canUp,
                      children: (upScope) =>
                        Button(upScope, {
                          variant: 'secondary',
                          label: fixed('上移'),
                          minHitHeight: HIT_TARGET_MIN,
                          palette,
                          interactions: props.interactions,
                          reduced: props.reduced,
                          pressInScroll: true,
                          style: fixed({ minSize: { width: t.Dimension.length(94) } }),
                          onClick: () => props.store.moveOrder(-1),
                        }),
                    }),
                    Show({
                      when: () => order().canDown,
                      children: (downScope) =>
                        Button(downScope, {
                          variant: 'secondary',
                          label: fixed('下移'),
                          minHitHeight: HIT_TARGET_MIN,
                          palette,
                          interactions: props.interactions,
                          reduced: props.reduced,
                          pressInScroll: true,
                          style: fixed({ minSize: { width: t.Dimension.length(94) } }),
                          onClick: () => props.store.moveOrder(1),
                        }),
                    }),
                  ),
                ),
            }),
            Show({
              when: () => item().running,
              children: (cancelScope) =>
                Row(
                  cancelScope,
                  { width: contentWidth, align: 'start', shrink: 0 },
                  Button(cancelScope, {
                    variant: 'secondary',
                    label: fixed('取消任务'),
                    minHitHeight: HIT_TARGET_MIN,
                    palette,
                    interactions: props.interactions,
                    reduced: props.reduced,
                    pressInScroll: true,
                    style: fixed({ minSize: { width: t.Dimension.length(96) } }),
                    onClick: () => props.store.cancelTask(),
                  }),
                ),
            }),
          ),
      });

      return Column(
        detailScope,
        {
          width: contentWidth,
          gap: 12,
          shrink: 0,
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        headerSection,
        errorSection,
        mbxVersionSection,
        modelsSection,
        enabledOrDisabledSection,
      );
    },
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
    body,
  );
}

export function mountPluginDetailPage(
  scope: Scope,
  ctx: PluginDetailPageContext,
): MountedPluginDetailPage {
  const initial = untrack(ctx.address);
  const store = createPluginDetailStore(emitUiIntent, toDetailProjection(initial));
  const node = PluginDetailView(scope, {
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
    sync(address: PluginDetailPageAddress) {
      store.sync(toDetailProjection(address));
    },
  };
}
