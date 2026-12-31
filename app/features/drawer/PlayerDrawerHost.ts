/**
 * Unified player settings drawer host (`PlayerDrawerHost`).
 *
 * Replaces `src/drawer.rs`, `src/drawer_extensions.rs`, and `src/tracks/panel.rs` UI routing.
 * - `livePopup` (`live && quality|line && w >= 750`): anchored `<Popover>`
 * - `split` (`fullscreen && w >= 960`): right-docked 360 dp split panel with zero scrim
 * - `embedded` (`!fullscreen && w > 750`): embedded right-column panel with zero scrim
 * - `modal` (narrow / narrow fullscreen): `<ModalSheet>` (`bottom-sheet` | `side-sheet`) with scrim
 */

import {
  LimNode,
  Show,
  computed,
  fixed,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import { HitMode, taffy, type VisualSpec } from '@lim/ui-core';
import type { InteractionRegistry } from '@lim/signals-widgets';
import {
  Column,
  Divider,
  IconActionButton,
  ModalSheet,
  Popover,
  Row,
  ScrollView,
  Text,
  computePopoverPlacement,
  createTabContentFade,
  type ModalSheetVariant,
  type PopoverPlacement,
} from '../../components';
import type { DrawerSectionId, PlayerDrawerProjection } from '../../contracts/drawer';
import type { DrawerStore } from '../../stores/drawer';
import type { DownloadsPageStore } from '../../stores/downloads';
import type { TsOverlayStore } from '../../stores/overlay';
import {
  DARK_PALETTE,
  HIT_TARGET_MIN,
  TYPOGRAPHY,
  WIDE_BREAKPOINT,
  color4f,
  resolvePalette,
  type ThemePalette,
} from '../../theme/tokens';
import { DanmakuSection } from './DanmakuSection';
import { DisplaySection } from './DisplaySection';
import { DownloadSection } from './DownloadSection';
import { HubSection } from './HubSection';
import { LoopAndSleepSection } from './LoopAndSleepSection';
import { MediaSelectSection } from './MediaSelectSection';
import { PluginsSection } from './PluginsSection';
import { QueueSection } from './QueueSection';
import { SubtitlesSection } from './SubtitlesSection';

export const DRAWER_SPLIT_WIDTH = 360;
const DRAWER_PAD_X = 16;

export type DrawerLayoutMode = 'closed' | 'livePopup' | 'split' | 'embedded' | 'modal';

export interface PlayerDrawerHostProps {
  readonly drawer: DrawerStore;
  readonly downloads: DownloadsPageStore;
  readonly overlay: TsOverlayStore;
  readonly viewportWidth: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly zIndex?: number | undefined;
}

const SECTION_TITLES: Readonly<Record<DrawerSectionId, string>> = {
  hub: '播放器设置',
  quality: '清晰度',
  line: '直播线路',
  audio: '音轨质量',
  speed: '播放速度',
  sleep: '定时关闭',
  plugins: '音效与插件',
  display: '画面显示',
  info: '媒体信息',
  queue: '播放队列',
  loop: 'AB 循环与书签',
  subtitles: '字幕与歌词',
  danmaku: '弹幕设置',
  download: '离线下载',
  extension: '插件详情',
};

export function resolveDrawerLayoutMode(p: PlayerDrawerProjection | null): DrawerLayoutMode {
  if (p === null || !p.open) return 'closed';
  if (p.livePopup) return 'livePopup';
  if (p.split) return 'split';
  if (p.embedded) return 'embedded';
  return 'modal';
}

export function resolveDrawerSectionTitle(p: PlayerDrawerProjection): string {
  if (p.section === 'extension') {
    const name = p.plugins.extensionDetail?.item?.name?.trim();
    if (name && name.length > 0) return name;
  }
  return SECTION_TITLES[p.section] ?? '播放器设置';
}

function isMediaSelectSection(section: DrawerSectionId): boolean {
  return (
    section === 'quality' ||
    section === 'line' ||
    section === 'audio' ||
    section === 'speed' ||
    section === 'info'
  );
}

function DrawerPanelBody(
  scope: Scope,
  opts: {
    readonly drawer: DrawerStore;
    readonly downloads: DownloadsPageStore;
    readonly overlay: TsOverlayStore;
    readonly projection: Accessor<PlayerDrawerProjection>;
    readonly panelWidth: Accessor<number>;
    readonly panelHeight: Accessor<number>;
    readonly palette: Accessor<ThemePalette>;
    readonly interactions: InteractionRegistry;
    readonly reduced: Accessor<boolean>;
    readonly roundedTop?: boolean | undefined;
    readonly leftBorder?: boolean | undefined;
  },
): LimChild {
  const t = taffy();
  const {
    drawer,
    downloads,
    overlay,
    projection,
    panelWidth,
    panelHeight,
    palette,
    interactions,
    reduced,
  } = opts;
  const contentWidth = computed(() => Math.max(120, panelWidth() - DRAWER_PAD_X * 2));
  const scrollHeight = computed(() => Math.max(60, panelHeight() - 56));
  const sectionFade = createTabContentFade(scope, () => projection().section, reduced);
  const showBack = computed(() => {
    const p = projection();
    return p.section !== 'hub' && (p.fromHub || p.section === 'extension');
  });

  const panelVisual = (): VisualSpec => {
    const p = palette();
    const radius = opts.roundedTop ? 16 : 0;
    return {
      shape: radius > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' },
      hit: HitMode.Auto,
      underlay: [
        { op: 'shape', paint: { color: color4f(p.surface), antiAlias: true } },
        ...(opts.leftBorder
          ? [
              {
                op: 'shape' as const,
                geometry: {
                  kind: 'Rect' as const,
                  rect: { x: 0, y: 0, width: 1, height: panelHeight() },
                },
                paint: { color: color4f(p.line) },
              },
            ]
          : []),
      ],
    };
  };

  return LimNode(
    {
      style: computed(() => ({
        display: t.Display.Flex,
        flexDirection: t.FlexDirection.Column,
        size: {
          width: t.Dimension.length(panelWidth()),
          height: t.Dimension.length(panelHeight()),
        },
        flexShrink: 0,
      })),
      visual: panelVisual,
    },
    Row(
      scope,
      {
        width: panelWidth,
        minHeight: 56,
        align: 'center',
        gap: 4,
        padding: { left: 8, right: 8, top: 6, bottom: 6 },
        shrink: 0,
      },
      Show({
        when: showBack,
        children: (bScope) =>
          IconActionButton(bScope, {
            icon: fixed('back'),
            size: fixed(HIT_TARGET_MIN),
            iconSize: fixed(18),
            tone: fixed('ghost'),
            label: fixed('返回上级'),
            palette,
            reduced,
            interactions,
            onClick: () => drawer.goBack(),
          }),
      }),
      Text(scope, {
        text: () => resolveDrawerSectionTitle(projection()),
        fontSize: fixed(TYPOGRAPHY.body),
        fontWeight: fixed(600),
        color: () => color4f(palette().ink),
        maxLines: fixed(1),
        ellipsis: fixed(true),
        style: computed(() => ({
          flexGrow: 1,
          flexShrink: 1,
          minSize: { width: t.Dimension.length(0) },
          padding: { left: t.LengthPercentage.length(showBack() ? 2 : 8) },
        })),
      }),
      IconActionButton(scope, {
        icon: fixed('close'),
        size: fixed(HIT_TARGET_MIN),
        iconSize: fixed(18),
        tone: fixed('ghost'),
        label: fixed('关闭设置抽屉'),
        palette,
        reduced,
        interactions,
        onClick: () => drawer.close(),
      }),
    ),
    Divider(scope, { palette }),
    ScrollView(
      scope,
      {
        axes: 'vertical',
        drawer: true,
        width: panelWidth,
        height: scrollHeight,
        contentStyle: fixed({
          padding: {
            left: t.LengthPercentage.length(DRAWER_PAD_X),
            right: t.LengthPercentage.length(DRAWER_PAD_X),
            top: t.LengthPercentage.length(12),
            bottom: t.LengthPercentage.length(24),
          },
        }),
      },
      LimNode(
        {
          style: computed(() => ({
            display: t.Display.Flex,
            flexDirection: t.FlexDirection.Column,
            size: { width: t.Dimension.length(contentWidth()) },
            flexShrink: 0,
          })),
          visual: () => ({
            hit: HitMode.PassThroughSelf,
            ...(sectionFade.active() ? { layer: { opacity: sectionFade.handle } } : {}),
          }),
        },
        Show({
          when: () => projection().section === 'hub',
          children: (s) =>
            HubSection(s, { drawer, projection, contentWidth, palette, interactions, reduced }),
        }),
        Show({
          when: () => isMediaSelectSection(projection().section),
          children: (s) =>
            MediaSelectSection(s, {
              drawer,
              projection,
              contentWidth,
              palette,
              interactions,
              reduced,
            }),
        }),
        Show({
          when: () => projection().section === 'display',
          children: (s) =>
            DisplaySection(s, { drawer, projection, contentWidth, palette, interactions, reduced }),
        }),
        Show({
          when: () => projection().section === 'danmaku',
          children: (s) =>
            DanmakuSection(s, { drawer, projection, contentWidth, palette, interactions, reduced }),
        }),
        Show({
          when: () => projection().section === 'subtitles',
          children: (s) =>
            SubtitlesSection(s, {
              tracks: () => projection().tracks,
              currentPositionMs: () => projection().positionMs,
              palette,
              interactions,
              reduced,
              overlay,
              width: contentWidth,
              onSeek: (ms) => drawer.seekBookmark(ms),
              onLoginRequest: () => drawer.goLogin(),
            }),
        }),
        Show({
          when: () => projection().section === 'queue',
          children: (s) =>
            QueueSection(s, {
              drawer,
              projection,
              overlay,
              contentWidth,
              palette,
              interactions,
              reduced,
            }),
        }),
        Show({
          when: () => projection().section === 'loop' || projection().section === 'sleep',
          children: (s) =>
            LoopAndSleepSection(s, {
              drawer,
              projection,
              overlay,
              contentWidth,
              palette,
              interactions,
              reduced,
            }),
        }),
        Show({
          when: () => projection().section === 'download',
          children: (s) =>
            DownloadSection(s, {
              drawer,
              downloads,
              projection,
              contentWidth,
              palette,
              interactions,
              reduced,
            }),
        }),
        Show({
          when: () => projection().section === 'plugins' || projection().section === 'extension',
          children: (s) =>
            PluginsSection(s, {
              drawer,
              projection,
              overlay,
              contentWidth,
              palette,
              interactions,
              reduced,
            }),
        }),
      ),
    ),
  );
}

export function PlayerDrawerHost(scope: Scope, props: PlayerDrawerHostProps): LimChild {
  const t = taffy();
  const { drawer, downloads, overlay, viewportWidth, viewportHeight, interactions, reduced } =
    props;
  const zIndex = props.zIndex ?? 20;

  const mode = computed<DrawerLayoutMode>(() => resolveDrawerLayoutMode(drawer.projection()));
  const palette = computed<ThemePalette>(() =>
    drawer.projection()?.fullscreen ? DARK_PALETTE : resolvePalette(props.dark()),
  );

  const livePopupPlacement = computed<PopoverPlacement>(() => {
    const p = drawer.projection();
    const vw = Math.max(1, viewportWidth());
    const vh = Math.max(1, viewportHeight());
    const count =
      p?.section === 'line'
        ? Math.max(2, p.liveLines.length)
        : Math.max(2, p?.videoQualities.length ?? 3);
    const panelW = 160;
    const panelH = Math.min(240, count * HIT_TARGET_MIN + 16);
    const anchor = p?.anchorRect ?? [
      (p?.stageRect[0] ?? 0) + (p?.stageRect[2] ?? vw) - 96,
      (p?.stageRect[1] ?? 0) + (p?.stageRect[3] ?? vh) - 52,
      80,
      36,
    ];
    return computePopoverPlacement({
      anchor: { x: anchor[0], y: anchor[1], width: anchor[2], height: anchor[3] },
      viewport: { x: 8, y: 8, width: Math.max(1, vw - 16), height: Math.max(1, vh - 16) },
      viewportHeight: vh,
      panelWidth: panelW,
      panelHeight: panelH,
      align: 'end',
      gap: 8,
    });
  });

  const livePopover = Popover(scope, {
    open: () => mode() === 'livePopup',
    presentationKey: () => {
      const p = drawer.projection();
      return p ? `live:${p.section}` : 'live:none';
    },
    placement: livePopupPlacement,
    palette,
    reduced,
    interactions,
    viewportWidth,
    viewportHeight,
    radius: 12,
    zIndex,
    onDismiss: () => drawer.close(),
    children: () =>
      Show({
        when: drawer.projection,
        children: (innerScope, proj) =>
          Column(
            innerScope,
            { width: () => livePopupPlacement().panel.width, padding: 6 },
            MediaSelectSection(innerScope, {
              drawer,
              projection: proj,
              contentWidth: () => Math.max(80, livePopupPlacement().panel.width - 12),
              palette,
              interactions,
              reduced,
              compact: () => true,
            }),
          ),
      }),
  });

  const dockedWidth = computed<number>(() => {
    const p = drawer.projection();
    const vw = Math.max(1, viewportWidth());
    if (p?.split) return Math.min(vw, DRAWER_SPLIT_WIDTH);
    if (p?.embedded) {
      const remaining = vw - ((p.stageRect[0] ?? 0) + (p.stageRect[2] ?? 0));
      if (remaining >= 280 && remaining < vw - 1) return Math.round(remaining);
      return vw >= WIDE_BREAKPOINT ? 416 : 368;
    }
    return Math.min(vw, DRAWER_SPLIT_WIDTH);
  });

  const modalVariant = computed<ModalSheetVariant>(() =>
    drawer.projection()?.dockedRight ? 'side-sheet' : 'bottom-sheet',
  );
  const modalSheetWidth = computed<number>(() => {
    const vw = Math.max(1, viewportWidth());
    return modalVariant() === 'side-sheet' ? Math.min(vw * 0.88, DRAWER_SPLIT_WIDTH) : vw;
  });
  const modalSheetHeight = computed<number>(() => {
    const vh = Math.max(1, viewportHeight());
    return modalVariant() === 'side-sheet' ? vh : Math.min(vh * 0.76, 620);
  });

  const modalSheet = ModalSheet(scope, {
    open: () => mode() === 'modal',
    variant: modalVariant,
    presentationKey: modalVariant,
    sheetWidth: modalSheetWidth,
    sheetHeight: modalSheetHeight,
    viewportWidth,
    viewportHeight,
    palette,
    reduced,
    interactions,
    showScrim: () => true,
    zIndex,
    onDismiss: () => drawer.close(),
    children: () =>
      Show({
        when: drawer.projection,
        children: (innerScope, proj) =>
          DrawerPanelBody(innerScope, {
            drawer,
            downloads,
            overlay,
            projection: proj,
            panelWidth: modalSheetWidth,
            panelHeight: modalSheetHeight,
            palette,
            interactions,
            reduced,
            roundedTop: modalVariant() === 'bottom-sheet',
            leftBorder: modalVariant() === 'side-sheet',
          }),
      }),
  });

  const dockedNode = Show({
    when: () => mode() === 'split' || mode() === 'embedded',
    children: () =>
      Show({
        when: drawer.projection,
        children: (innerScope, proj) =>
          LimNode(
            {
              style: computed(() => ({
                position: t.Position.Absolute,
                inset: {
                  right: t.LengthPercentageAuto.length(0),
                  top: t.LengthPercentageAuto.length(0),
                },
                size: {
                  width: t.Dimension.length(dockedWidth()),
                  height: t.Dimension.length(Math.max(1, viewportHeight())),
                },
              })),
              visual: fixed({ hit: HitMode.PassThroughSelf }),
              zIndex: fixed(zIndex),
            },
            DrawerPanelBody(innerScope, {
              drawer,
              downloads,
              overlay,
              projection: proj,
              panelWidth: dockedWidth,
              panelHeight: () => Math.max(1, viewportHeight()),
              palette,
              interactions,
              reduced,
              roundedTop: false,
              leftBorder: true,
            }),
          ),
      }),
  });

  return LimNode(
    {
      style: computed(() => ({
        position: t.Position.Absolute,
        inset: { left: t.LengthPercentageAuto.length(0), top: t.LengthPercentageAuto.length(0) },
        size: {
          width: t.Dimension.length(Math.max(0, viewportWidth())),
          height: t.Dimension.length(Math.max(0, viewportHeight())),
        },
      })),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
      zIndex: fixed(zIndex),
    },
    livePopover.node,
    dockedNode,
    modalSheet.node,
  );
}
