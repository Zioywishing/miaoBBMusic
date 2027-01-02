/**
 * Unified player settings drawer host (`PlayerDrawerHost`).
 *
 * Replaces `src/drawer.rs`, `src/drawer_extensions.rs`, and `src/tracks/panel.rs` UI routing.
 * - `livePopup` (`live quality/line, anchored and w > 600`): anchored `<Popover>`
 * - `split` (`fullscreen && w >= 960`): right-docked 360 dp split panel with zero scrim
 * - `embedded` (`!fullscreen && w > 750`): embedded right-column panel with zero scrim
 * - `modal` (narrow / narrow fullscreen): `<ModalSheet>` (`bottom-sheet` | `side-sheet`) with scrim
 */

import {
  LimNode,
  Show,
  batch,
  computed,
  createSlot,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type Vec4,
  type VisualSpec,
} from '@lim/ui-core';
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
  createTabContentFade,
  type ModalSheetVariant,
  type PopoverPlacement,
} from '../../components';
import type { DrawerSectionId, PlayerDrawerProjection } from '../../contracts/drawer';
import { createMatrixTweenController, createScalarTweenController } from '../../native/motion';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { readingRailWidth, DRAWER_SPLIT_WIDTH, LIVE_COLUMN_GAP } from '../playback/stageSafeArea';
import { isLiveOptions, liveOptionsLayout } from '../playback/LiveOptions';
import type { DrawerStore } from '../../stores/drawer';
import type { DownloadsPageStore } from '../../stores/downloads';
import type { TsOverlayStore } from '../../stores/overlay';
import { DURATION } from '../../theme/motion';
import {
  DARK_PALETTE,
  HIT_TARGET_MIN,
  TYPOGRAPHY,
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

export { DRAWER_SPLIT_WIDTH };
const DRAWER_PAD_X = 16;
const STANDARD_DURATION_SECS = DURATION.standard / 1000;
const OPEN_MATRIX: Vec4 = [1, 1, 0, 0];
const DEFAULT_SAFE_AREA: readonly [number, number, number, number] = Object.freeze([0, 0, 0, 0]);

export type DrawerLayoutMode = 'closed' | 'livePopup' | 'split' | 'embedded' | 'modal';

export interface PlayerDrawerHostProps {
  readonly controls?: PlayerControlsStore | undefined;
  readonly drawer: DrawerStore;
  readonly downloads: DownloadsPageStore;
  readonly overlay: TsOverlayStore;
  readonly viewportWidth: Accessor<number>;
  readonly viewportHeight: Accessor<number>;
  readonly safeArea?: Accessor<readonly [number, number, number, number]> | undefined;
  readonly dark: Accessor<boolean>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly zIndex?: number | undefined;
}

const SECTION_TITLES: Readonly<Record<DrawerSectionId, string>> = {
  hub: '播放器设置',
  quality: '画质',
  line: '线路',
  audio: '音轨质量',
  speed: '播放速度',
  sleep: '定时关闭',
  plugins: '音效与插件',
  display: '画面设置',
  info: '媒体信息',
  queue: '播放队列',
  loop: '区间循环与书签',
  subtitles: '字幕',
  danmaku: '弹幕设置',
  download: '缓存到本地',
  extension: '播放器插件',
};

export function resolveDrawerLayoutMode(
  p: PlayerDrawerProjection | null,
  placement: PopoverPlacement | null = null,
): DrawerLayoutMode {
  if (p === null || !p.open) return 'closed';
  if (isLiveOptions(p.live, p.section)) return placement ? 'livePopup' : 'modal';
  if (p.split) return 'split';
  if (p.embedded) return 'embedded';
  return 'modal';
}

export function resolveDrawerSectionTitle(p: PlayerDrawerProjection): string {
  if (p.section === 'extension') {
    const name = p.plugins.extensionDetail?.item?.name?.trim();
    if (name && name.length > 0) return name;
  }
  if (isLiveOptions(p.live, p.section)) {
    return `直播${SECTION_TITLES[p.section]}`;
  }
  if (p.section === 'queue') {
    const q = p.queue;
    if (q.enabled) {
      return q.episodes.length > 0 ? '合集与队列' : '播放队列';
    }
    if (q.episodes.length > 0) return '合集';
    if (q.chapters.length > 0) return '章节';
    if (q.parts.length > 1) return '分 P';
    return '播放模式';
  }
  return SECTION_TITLES[p.section] ?? '播放器设置';
}

/**
 * Computes mobile bottom-sheet height so it opens cleanly from the video stage bottom
 * edge downward without invading video pixels when space below the stage exists.
 */
export function computeBottomSheetHeight(vh: number, p: PlayerDrawerProjection | null): number {
  const safeVh = Math.max(1, vh);
  const fallback = Math.min(safeVh * 0.76, 620);
  if (p !== null && !p.fullscreen && p.stageRect[3] > 0) {
    const stageBottom = p.stageRect[1] + p.stageRect[3];
    const remaining = Math.max(0, safeVh - stageBottom);
    const belowStage = Math.max(180, remaining);
    const base = Math.min(belowStage, safeVh * 0.76, 620);
    if (stageBottom < safeVh - 120) {
      return Math.min(base, remaining);
    }
    return base;
  }
  return fallback;
}

/**
 * Before the reading column is measured, use the stage edge or the same Grid track when unmounted.
 */
export function computeDockedDrawerWidth(vw: number, p: PlayerDrawerProjection | null): number {
  const safeVw = Math.max(1, vw);
  if (p?.split) return Math.min(safeVw, DRAWER_SPLIT_WIDTH);
  if (p?.embedded) {
    const remaining = safeVw - p.stageRect[0] - p.stageRect[2] - (p.live ? LIVE_COLUMN_GAP : 0);
    if (p.stageRect[2] > 0 && remaining > 0 && remaining < safeVw) {
      return remaining;
    }
    return Math.min(safeVw, readingRailWidth(safeVw));
  }
  return Math.min(safeVw, DRAWER_SPLIT_WIDTH);
}

function drawerSectionDepth(section: DrawerSectionId): number {
  if (section === 'hub') return 0;
  if (section === 'extension') return 2;
  return 1;
}

const SUBVIEW_SLIDE_DP = 14;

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
    readonly safeBottom: Accessor<number>;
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
    safeBottom,
    palette,
    interactions,
    reduced,
  } = opts;
  const isSelector = computed(() => isLiveOptions(projection().live, projection().section));
  const padX = computed(() => (isSelector() ? 5 : DRAWER_PAD_X));
  const contentWidth = computed(() => Math.max(1, panelWidth() - padX() * 2));
  const scrollHeight = computed(() => Math.max(60, panelHeight() - 56));
  const sectionFade = createTabContentFade(scope, () => projection().section, reduced);
  const sectionSlideSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const sectionSlideTween = createMatrixTweenController(scope, sectionSlideSlot.handle, {
    pivot: [0, 0],
    initial: OPEN_MATRIX,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });
  let prevSection = untrack(() => projection().section);

  watch(
    scope,
    () => [projection().section, reduced()] as const,
    ([nextSection, isReduced]) => {
      if (nextSection === prevSection) return;
      const forward = drawerSectionDepth(nextSection) >= drawerSectionDepth(prevSection);
      prevSection = nextSection;
      if (isReduced) {
        sectionSlideTween.snap(OPEN_MATRIX, [0, 0]);
        return;
      }
      const fromX = forward ? SUBVIEW_SLIDE_DP : -SUBVIEW_SLIDE_DP;
      sectionSlideTween.start(OPEN_MATRIX, {
        from: [1, 1, fromX, 0],
        durationSecs: STANDARD_DURATION_SECS,
        curve: 'ease',
        pivot: [0, 0],
        reducedMotion: false,
      });
    },
    { equals: shallowArrayEqual },
  );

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
        contentStyle: computed(() => ({
          padding: {
            left: t.LengthPercentage.length(padX()),
            right: t.LengthPercentage.length(padX()),
            top: t.LengthPercentage.length(isSelector() ? 5 : 12),
            bottom: t.LengthPercentage.length(isSelector() ? 5 : Math.max(16, safeBottom() + 12)),
          },
        })),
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
            transform: sectionSlideSlot.handle,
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
              liveRowHeight: () => (isSelector() ? 44 : undefined),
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
              actions: drawer,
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

type DockedPhase = 'closed' | 'opening' | 'open' | 'closing';

interface FrozenDockedGeometry {
  readonly top: number;
  readonly width: number;
  readonly height: number;
}

function sanitizeSafeInset(v: number | undefined): number {
  return v !== undefined && Number.isFinite(v) && v > 0 ? v : 0;
}

export function PlayerDrawerHost(scope: Scope, props: PlayerDrawerHostProps): LimChild {
  const t = taffy();
  const { drawer, downloads, overlay, viewportWidth, viewportHeight, interactions, reduced } =
    props;
  const zIndex = props.zIndex ?? 20;

  const safeInsets = computed<readonly [number, number, number, number]>(() => {
    const raw = props.safeArea?.() ?? DEFAULT_SAFE_AREA;
    return [
      sanitizeSafeInset(raw[0]),
      sanitizeSafeInset(raw[1]),
      sanitizeSafeInset(raw[2]),
      sanitizeSafeInset(raw[3]),
    ];
  });
  const safeBottom = computed(() => safeInsets()[2]);

  // Preserve the last open projection so modal / popover / docked exit transitions
  // never blank out on frame 1 when `drawer.projection()` becomes closed or null.
  const lastRenderedProjection = signal<PlayerDrawerProjection | null>(
    untrack(() => {
      const p = drawer.projection();
      return p !== null && p.open ? p : null;
    }),
  );
  watch(
    scope,
    () => drawer.projection(),
    (next) => {
      if (next !== null && next.open) {
        lastRenderedProjection(next);
      }
    },
  );
  const renderedProjection = computed<PlayerDrawerProjection | null>(() => {
    const cur = drawer.projection();
    if (cur !== null && cur.open) return cur;
    return lastRenderedProjection();
  });

  const palette = computed<ThemePalette>(() =>
    renderedProjection()?.fullscreen ? DARK_PALETTE : resolvePalette(props.dark()),
  );

  const liveOptions = computed(() => {
    const p = renderedProjection();
    if (!p || !isLiveOptions(p.live, p.section)) return null;
    const key = p.section === 'line' ? 'line' : 'quality';
    const anchor = p.livePopup ? (props.controls ? props.controls.rect(key) : p.anchorRect) : null;
    const count = key === 'line' ? p.liveLines.length : p.videoQualities.length;
    return liveOptionsLayout(
      viewportWidth(),
      viewportHeight(),
      safeInsets(),
      anchor,
      count,
      p.coarse,
    );
  });
  const mode = computed(() =>
    resolveDrawerLayoutMode(drawer.projection(), liveOptions()?.placement ?? null),
  );
  // Popover needs an initial geometry even while closed. It freezes its actual placement on exit.
  const closedPlacement: PopoverPlacement = {
    panel: { x: 0, y: 0, width: 0, height: 0 },
    pivotX: 0,
    pivotY: 0,
    flippedUp: false,
  };
  const livePopupPlacement = computed(() => liveOptions()?.placement ?? closedPlacement);
  const popoverChildrenMounted = signal(false);
  const modalChildrenMounted = signal(false);

  const livePopover = Popover(scope, {
    open: () => mode() === 'livePopup',
    presentationKey: () => {
      const p = renderedProjection();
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
    children: (popScope) => {
      popoverChildrenMounted(true);
      popScope.onCleanup(() => popoverChildrenMounted(false));
      return Show({
        when: renderedProjection,
        children: (innerScope, proj) =>
          Column(
            innerScope,
            { width: () => livePopupPlacement().panel.width, padding: 5 },
            ScrollView(
              innerScope,
              {
                axes: 'vertical',
                drawer: true,
                width: () => Math.max(1, livePopupPlacement().panel.width - 10),
                height: () => Math.max(1, livePopupPlacement().panel.height - 10),
              },
              MediaSelectSection(innerScope, {
                drawer,
                projection: proj,
                contentWidth: () => Math.max(1, livePopupPlacement().panel.width - 10),
                palette,
                interactions,
                reduced,
                liveRowHeight: () => liveOptions()?.row ?? 44,
              }),
            ),
          ),
      });
    },
  });

  const reading = computed(() => props.controls?.rect('reading'));
  const dockedWidth = computed(() => {
    const p = renderedProjection();
    const box = reading();
    if (p?.embedded && box) return box[2];
    return computeDockedDrawerWidth(viewportWidth(), p);
  });
  const modalVariant = computed<ModalSheetVariant>(() =>
    !liveOptions() && renderedProjection()?.dockedRight ? 'side-sheet' : 'bottom-sheet',
  );
  const modalSheetWidth = computed<number>(() => {
    const vw = Math.max(1, viewportWidth());
    return (
      liveOptions()?.width ??
      (modalVariant() === 'side-sheet' ? Math.min(vw * 0.88, DRAWER_SPLIT_WIDTH) : vw)
    );
  });
  const modalSheetHeight = computed<number>(() => {
    const vh = Math.max(1, viewportHeight());
    if (modalVariant() === 'side-sheet') return vh;
    const p = renderedProjection();
    const box = reading();
    if (liveOptions()) return liveOptions()!.height;
    if (p && !p.fullscreen && box) return Math.min(box[3], vh * 0.76, 620);
    return computeBottomSheetHeight(vh, p);
  });

  const modalSheet = ModalSheet(scope, {
    open: () => mode() === 'modal',
    variant: modalVariant,
    presentationKey: modalVariant,
    bottomInset: () => liveOptions()?.inset ?? 0,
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
    children: (sheetScope) => {
      modalChildrenMounted(true);
      sheetScope.onCleanup(() => modalChildrenMounted(false));
      return Show({
        when: renderedProjection,
        children: (innerScope, proj) =>
          Column(
            innerScope,
            {
              width: () => (modalVariant() === 'side-sheet' ? modalSheetWidth() : viewportWidth()),
              align: 'center',
            },
            DrawerPanelBody(innerScope, {
              drawer,
              downloads,
              overlay,
              projection: proj,
              panelWidth: modalSheetWidth,
              panelHeight: modalSheetHeight,
              safeBottom,
              palette,
              interactions,
              reduced,
              roundedTop: modalVariant() === 'bottom-sheet',
              leftBorder: modalVariant() === 'side-sheet',
            }),
          ),
      });
    },
  });

  // 160ms slide-in/out + fade transition for docked (`embedded` / `split`) drawer containers.
  const dockedTop = computed(() =>
    renderedProjection()?.embedded
      ? Math.max(0, reading()?.[1] ?? renderedProjection()?.stageRect[1] ?? safeInsets()[0])
      : 0,
  );
  const dockedHeight = computed(() =>
    Math.max(
      1,
      renderedProjection()?.embedded && reading() ? reading()![3] : viewportHeight() - dockedTop(),
    ),
  );
  const readDockedGeom = (): FrozenDockedGeometry => ({
    width: dockedWidth(),
    top: dockedTop(),
    height: dockedHeight(),
  });
  const initialDockedGeom = untrack(readDockedGeom);
  const dockedMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const dockedOpacitySlot = createSlot(scope, SlotKind.Scalar, 0);
  const dockedMatrixTween = createMatrixTweenController(scope, dockedMatrixSlot.handle, {
    pivot: [0, 0],
    initial: [1, 1, initialDockedGeom.width, 0],
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });
  const dockedOpacityTween = createScalarTweenController(scope, dockedOpacitySlot.handle, {
    initial: 0,
    curve: 'ease',
    durationSecs: STANDARD_DURATION_SECS,
  });

  let dockedPhase: DockedPhase = 'closed';
  const dockedMounted = signal(false);
  const dockedClosing = signal(false);
  const frozenDockedGeom = signal<FrozenDockedGeometry>(initialDockedGeom);

  const maybeSettleExit = (): void => {
    if (scope.disposed || scope.closing) return;
    if (untrack(mode) !== 'closed') return;
    if (
      untrack(dockedMounted) ||
      untrack(modalChildrenMounted) ||
      untrack(popoverChildrenMounted)
    ) {
      return;
    }
    if (untrack(lastRenderedProjection) !== null || untrack(drawer.isExitFrozen)) {
      batch(() => {
        lastRenderedProjection(null);
        drawer.settleExit();
      });
    }
  };

  const handleDockedOpenSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (dockedPhase === 'opening') dockedPhase = 'open';
  };
  const handleDockedCloseSettled = (): void => {
    if (scope.disposed || scope.closing) return;
    if (dockedPhase !== 'closing') return;
    batch(() => {
      dockedPhase = 'closed';
      dockedClosing(false);
      dockedMounted(false);
    });
    maybeSettleExit();
  };

  const syncDockedTransition = (curMode: DrawerLayoutMode, isReduced: boolean): void => {
    const isDocked = curMode === 'split' || curMode === 'embedded';
    if (isDocked) {
      const nextGeom = untrack(readDockedGeom);
      frozenDockedGeom(nextGeom);
      const closedMatrix: Vec4 = [1, 1, nextGeom.width, 0];
      if (isReduced) {
        dockedPhase = 'open';
        dockedClosing(false);
        dockedMounted(true);
        dockedMatrixTween.snap(OPEN_MATRIX, [0, 0]);
        dockedOpacityTween.snap(1);
        return;
      }
      if (dockedPhase === 'closed') {
        dockedPhase = 'opening';
        dockedClosing(false);
        dockedMounted(true);
        dockedMatrixTween.start(OPEN_MATRIX, {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          pivot: [0, 0],
          from: closedMatrix,
          reducedMotion: false,
        });
        dockedOpacityTween.start(
          1,
          {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            from: 0,
            reducedMotion: false,
          },
          handleDockedOpenSettled,
        );
      } else if (dockedPhase === 'closing') {
        dockedPhase = 'opening';
        dockedClosing(false);
        dockedMounted(true);
        dockedMatrixTween.start(OPEN_MATRIX, {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          pivot: [0, 0],
          reducedMotion: false,
        });
        dockedOpacityTween.start(
          1,
          {
            durationSecs: STANDARD_DURATION_SECS,
            curve: 'ease',
            reducedMotion: false,
          },
          handleDockedOpenSettled,
        );
      }
      return;
    }

    if (dockedPhase === 'closed') return;
    const frozen = untrack(frozenDockedGeom);
    const closedMatrix: Vec4 = [1, 1, frozen.width, 0];

    const curOpacity = dockedOpacityTween.current();

    // Snap immediately on reducedMotion, t=0 immediate close (zero 0.01 flash), or when
    // switching directly to another active surface (`livePopup` / `modal`).
    if (isReduced || curMode !== 'closed' || curOpacity <= 1e-4) {
      batch(() => {
        dockedPhase = 'closed';
        dockedClosing(false);
        dockedMounted(false);
      });
      dockedMatrixTween.snap(closedMatrix, [0, 0]);
      dockedOpacityTween.snap(0);
      return;
    }

    if (dockedPhase !== 'closing') {
      dockedPhase = 'closing';
      dockedClosing(true);
      dockedMatrixTween.start(closedMatrix, {
        durationSecs: STANDARD_DURATION_SECS,
        curve: 'ease',
        pivot: [0, 0],
        reducedMotion: false,
      });
      dockedOpacityTween.start(
        0,
        {
          durationSecs: STANDARD_DURATION_SECS,
          curve: 'ease',
          reducedMotion: false,
        },
        handleDockedCloseSettled,
      );
    }
  };

  untrack(() => {
    const initMode = mode();
    const initReduced = reduced();
    if (initMode === 'split' || initMode === 'embedded') {
      syncDockedTransition(initMode, initReduced);
    } else {
      dockedMatrixTween.snap([1, 1, initialDockedGeom.width, 0], [0, 0]);
      dockedOpacityTween.snap(0);
    }
  });

  watch(
    scope,
    () => [mode(), reduced()] as const,
    ([curMode, isReduced]) => {
      syncDockedTransition(curMode, isReduced);
      maybeSettleExit();
    },
    { equals: shallowArrayEqual },
  );

  watch(
    scope,
    () => [mode(), dockedMounted(), modalChildrenMounted(), popoverChildrenMounted()] as const,
    () => {
      maybeSettleExit();
    },
    { equals: shallowArrayEqual },
  );

  watch(
    scope,
    () => [dockedWidth(), dockedTop(), dockedHeight()] as const,
    () => {
      if (dockedPhase === 'opening' || dockedPhase === 'open') {
        frozenDockedGeom(untrack(readDockedGeom));
      }
    },
    { equals: shallowArrayEqual },
  );

  const dockedPanelWidth = computed(() => frozenDockedGeom().width);
  const dockedPanelHeight = computed(() => frozenDockedGeom().height);

  const dockedNode = Show({
    when: dockedMounted,
    children: () =>
      Show({
        when: renderedProjection,
        children: (innerScope, proj) =>
          LimNode(
            {
              style: computed(() => ({
                position: t.Position.Absolute,
                inset: {
                  right: t.LengthPercentageAuto.length(0),
                  top: t.LengthPercentageAuto.length(frozenDockedGeom().top),
                },
                size: {
                  width: t.Dimension.length(dockedPanelWidth()),
                  height: t.Dimension.length(dockedPanelHeight()),
                },
              })),
              visual: () => ({
                shape: {
                  kind: 'Rect',
                  rect: { x: 0, y: 0, width: dockedPanelWidth(), height: dockedPanelHeight() },
                },
                clip: ClipScope.Children,
                hit: dockedClosing() ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
              }),
              zIndex: fixed(zIndex),
            },
            LimNode(
              {
                style: computed(() => ({
                  display: t.Display.Flex,
                  flexDirection: t.FlexDirection.Column,
                  size: {
                    width: t.Dimension.length(dockedPanelWidth()),
                    height: t.Dimension.length(dockedPanelHeight()),
                  },
                })),
                visual: () => ({
                  hit: dockedClosing() ? HitMode.IgnoreSubtree : HitMode.PassThroughSelf,
                  transform: dockedMatrixSlot.handle,
                  layer: { opacity: dockedOpacitySlot.handle },
                }),
              },
              DrawerPanelBody(innerScope, {
                drawer,
                downloads,
                overlay,
                projection: proj,
                panelWidth: dockedPanelWidth,
                panelHeight: dockedPanelHeight,
                safeBottom,
                palette,
                interactions,
                reduced,
                roundedTop: false,
                leftBorder: true,
              }),
            ),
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
