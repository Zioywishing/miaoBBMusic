/** Retained playback progress and slider. Only drag boundaries dispatch intents. */
import { PlaybackTime, ChapterReadout, paddedTimeWidth } from './PlaybackTime';
import {
  engine,
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type SlotHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  LimNode,
  NativeResourcePhase,
  Show,
  computed,
  createSlot,
  fixed,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  DragPhase,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import { ElevationShadow } from '../../components/ElevationShadow';
import { Column, Row } from '../../components/Flex';
import { Image } from '../../components/Image';
import type { PlayerStageProjection } from '../../contracts/player';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { bindMotionMapping } from '../../native/motionMapping';
import { THUMB_SIZE, TimelineTrack, timelineWidth } from './TimelineTrack';
import { hostStageSurface } from '../../native/stageSurface';
import type { PlayerActionIntent } from '../../native/uiIntents';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { HIT_TARGET_MIN, color4f } from '../../theme/tokens';

export interface PlayerTimelineProps {
  readonly stage: Accessor<PlayerStageProjection>;
  readonly controls: PlayerControlsStore;
  readonly width?: Accessor<number> | '100%' | undefined;
  readonly stageWidth?: Accessor<number> | undefined;
  readonly dark?: Accessor<boolean> | undefined;
  readonly dpr?: Accessor<number> | undefined;
  readonly fallbackWidth?: Accessor<number> | undefined;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly playbackSlot?: SlotHandle<'vec4'>;
  readonly scrubSlot?: SlotHandle<'scalar'>;
  readonly widthDeltaSlot?: SlotHandle<'scalar'> | undefined;
  readonly onAction: (intent: PlayerActionIntent) => void;
}

const HUD_HEX = '#121318';

function clampUnit(v: number): number {
  if (!Number.isFinite(v) || v <= 0) return 0;
  return v >= 1 ? 1 : v;
}

export function PlayerTimeline(scope: Scope, props: PlayerTimelineProps): LimChild {
  const t = taffy();

  const initial = untrack(props.stage);
  const playbackSlot =
    props.playbackSlot ??
    createSlot(scope, SlotKind.Vec4, [
      initial.positionMs,
      initial.durationMs,
      initial.bufferedMs,
      -1,
    ]).handle;
  const widthDeltaSlot = props.widthDeltaSlot ?? createSlot(scope, SlotKind.Scalar, 0).handle;
  const scrubSlot = props.scrubSlot ?? createSlot(scope, SlotKind.Scalar, -1).handle;
  const dragX = createSlot(scope, SlotKind.Scalar, 0);
  const dragging = createSlot(scope, SlotKind.Scalar, 0);
  const hitRect = createSlot(scope, SlotKind.Vec4, [0, 0, 0, HIT_TARGET_MIN]);

  const measuredTrackWidth = signal<number | null>(null);

  let unobserveTrack: (() => void) | undefined;
  const cleanupTrackObserver = (): void => {
    unobserveTrack?.();
    unobserveTrack = undefined;
  };
  scope.onCleanup(cleanupTrackObserver);

  const trackWidth = computed<number>(() => {
    const measured = measuredTrackWidth();
    if (measured !== null && measured > 0) return measured;
    if (typeof props.width === 'function') return Math.max(1, props.width());
    if (props.fallbackWidth !== undefined) return Math.max(1, props.fallbackWidth());
    return 1;
  });
  const durationMs = computed<number>(() => Math.max(0, props.stage().durationMs));
  const interactiveEnabled = computed<boolean>(() => {
    const st = props.stage();
    return (
      st.active &&
      st.foreground !== false &&
      !st.drawerOpen &&
      !st.live &&
      st.durationMs > 0 &&
      (st.error === null || st.error.length === 0) &&
      !props.controls.locked()
    );
  });

  watch(
    scope,
    () => props.controls.scrubMs(),
    (ms) => {
      if (ms === null) dragging.set(0);
    },
  );
  let lease: number | undefined;
  function release() {
    if (lease !== undefined) {
      hostStageSurface()?.unbindDrag(lease);
      lease = undefined;
    }
  }
  scope.onCleanup(release);
  scope.onResourceDispose(NativeResourcePhase.Reactive, release);
  bindMotionMapping(scope, (m) => {
    const travel = m.max(1, m.sub(timelineWidth(m, trackWidth(), widthDeltaSlot), THUMB_SIZE));
    const fraction = m.clamp(m.div(m.sub(m.read(dragX.handle), THUMB_SIZE / 2), travel), 0, 1);
    m.write(
      scrubSlot,
      m.select(m.read(dragging.handle), m.round(m.mul(fraction, m.read(playbackSlot, 1))), -1),
    );
  });

  const msFromLocalX = (localX: number): number => {
    const dur = untrack(durationMs);
    if (dur <= 0 || !Number.isFinite(localX)) return 0;
    const w = Math.max(1, untrack(trackWidth) + engine().getSlot(widthDeltaSlot));
    const travel = Math.max(1, w - THUMB_SIZE);
    const ratio = clampUnit((localX - THUMB_SIZE * 0.5) / travel);
    return Math.round(ratio * dur);
  };

  const interactive = useInteractive(scope, props.interactions, {
    dragAxis: 'horizontal',
    trackPress: false,
    trackHover: true,
    onClick: (_handle, pointer) => {
      if (!untrack(interactiveEnabled) || !pointer?.localPos) return;
      const target = msFromLocalX(pointer.localPos[0]);
      props.controls.commitScrub(target);
      props.onAction({ kind: 'playerAction', op: 'scrubPreview', ms: null });
      props.onAction({ kind: 'playerAction', op: 'seek', ms: target });
    },
    onDrag: (_normX, _normY, phase, localX) => {
      if (!untrack(interactiveEnabled) || phase === DragPhase.Cancel) {
        dragging.set(0);
        props.controls.cancelScrub();
        props.onAction({ kind: 'playerAction', op: 'scrubPreview', ms: null });
        return;
      }
      if (phase === DragPhase.Down) {
        const ms = msFromLocalX(localX);
        dragX.set(localX);
        dragging.set(1);
        props.controls.beginScrub(ms);
        props.onAction({ kind: 'playerAction', op: 'scrubPreview', ms });
        return;
      }
      if (phase === DragPhase.Move) {
        // Synthetic registry events use the same input slot as the native host.
        dragX.set(localX);
        return;
      }
      dragging.set(0);
      if (phase === DragPhase.Up) {
        const finalMs = Number.isFinite(localX)
          ? msFromLocalX(localX)
          : (untrack(props.controls.scrubMs) ?? 0);
        props.controls.commitScrub(finalMs);
        props.onAction({ kind: 'playerAction', op: 'scrubPreview', ms: null });
        props.onAction({ kind: 'playerAction', op: 'seek', ms: finalMs });
        return;
      }
    },
    a11y: () => ({
      role: A11yRole.Slider,
      label: '播放进度',
      disabled: !interactiveEnabled(),
    }),
  });

  const scrubPreview = computed(
    () => props.controls.scrubMs() !== null && interactiveEnabled() && !props.stage().pip,
  );
  const containerStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Relative,
    size: {
      width:
        typeof props.width === 'function'
          ? t.Dimension.length(Math.max(1, props.width()))
          : t.Dimension.percent(1),
      height: t.Dimension.length(HIT_TARGET_MIN),
    },
    flexShrink: 0,
  }));

  return LimNode(
    {
      style: containerStyle,
      visual: fixed<VisualSpec>({ hit: HitMode.PassThroughSelf, clip: ClipScope.None }),
      onMountNode: (handle) => {
        if (typeof props.width === 'function') return;
        cleanupTrackObserver();
        unobserveTrack = observeNodeLayout(handle, (box) => {
          if (box.width > 0) {
            const prev = untrack(measuredTrackWidth);
            if (prev === null || Math.abs(prev - box.width) > 0.25) {
              measuredTrackWidth(box.width);
            }
          }
        });
      },
      onUnmountNode: () => {
        cleanupTrackObserver();
        measuredTrackWidth(null);
      },
    },
    // Hit geometry and all visual layers read the same current width.
    LimNode(
      {
        style: fixed<TaffyStyle>({
          size: { width: t.Dimension.percent(1), height: t.Dimension.percent(1) },
        }),
        visual: (): VisualSpec => ({
          clip: ClipScope.None,
          hit: interactiveEnabled() ? HitMode.SelfOnly : HitMode.IgnoreSubtree,
          shape: { kind: 'SlotRRect', rect: hitRect.handle, radius: 0 },
        }),
        attach: interactive.attach,
        onMountNode(h) {
          lease = hostStageSurface()?.bindDrag?.(h, dragX.handle);
        },
        onUnmountNode: release,
      },
      TimelineTrack(scope, {
        width: trackWidth,
        stage: props.stage,
        dark: props.dark,
        dpr: props.dpr,
        playbackSlot: playbackSlot,
        widthDeltaSlot: widthDeltaSlot,
        hitRect: hitRect.handle,
        scrubSlot: scrubSlot,
        expanded: computed(
          () =>
            props.controls.scrubMs() !== null || (!props.stage().coarse && interactive.hovered()),
        ),
        reduced: props.reduced,
      }),
    ),
    // 8. Scrub preview bubble (thumbnail + target timestamp + chapter title)
    Show({
      when: scrubPreview,
      children: (bubbleScope) => {
        const hasThumb = computed(
          () =>
            !!props.stage().scrubThumbAsset || props.stage().chapters.some((ch) => !!ch.coverAsset),
        );
        const narrow = computed(() => (props.stageWidth?.() ?? trackWidth()) <= 600);
        const thumbW = computed(() => (narrow() ? 128 : 160));
        const thumbH = computed(() => (narrow() ? 72 : 90));
        const bubbleH = computed(() => (hasThumb() ? thumbH() + 32.6 : 27.8));
        const textPadding = 15.4;
        const gap = 4;
        const maxWidth = computed(() =>
          hasThumb() ? thumbW() + 10 : Math.min(thumbW() + 22.8, trackWidth() * 0.78),
        );
        const titleWidth = computed(() =>
          Math.max(
            0,
            maxWidth() - 2 * (hasThumb() ? 5 : textPadding) - gap - paddedTimeWidth(durationMs()),
          ),
        );
        const measured = signal(0);
        let stop: (() => void) | undefined;
        bubbleScope.onCleanup(() => stop?.());
        const bubbleW = computed(() => (hasThumb() ? thumbW() + 10 : measured()));
        const matrix = createSlot(bubbleScope, SlotKind.Matrix, skia().Matrix.identity());
        bindMotionMapping(bubbleScope, (m) => {
          const w = timelineWidth(m, trackWidth(), widthDeltaSlot);
          const offset = m.min(m.mul(w, 0.5), bubbleW() / 2 + 8);
          const center = m.clamp(
            m.mul(w, m.div(m.max(0, m.read(scrubSlot)), Math.max(1, durationMs()))),
            offset,
            m.sub(w, offset),
          );
          m.write(matrix.handle, 1, 0, m.sub(center, bubbleW() / 2), 0, 1, 0);
        });
        return LimNode(
          {
            style: computed<TaffyStyle>(() => ({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(0),
                top: t.LengthPercentageAuto.length(-(bubbleH() + 8)),
              },
              size: {
                width: hasThumb() ? t.Dimension.length(bubbleW()) : t.Dimension.auto(),
                height: t.Dimension.length(bubbleH()),
              },
            })),
            onMountNode: (h) => {
              stop = observeNodeLayout(h, (box) => measured(box.width));
            },
            onUnmountNode: () => stop?.(),
            visual: fixed<VisualSpec>({
              transform: matrix.handle,
              hit: HitMode.IgnoreSubtree,
              clip: ClipScope.None,
            }),
          },
          ElevationShadow(bubbleScope, {
            level: fixed('large'),
            dark: props.dark ?? fixed(true),
            dpr: props.dpr,
            width: bubbleW,
            height: bubbleH,
            radius: fixed(10),
          }),
          Column(
            bubbleScope,
            {
              align: 'center',
              gap: 4,
              justify: 'center',
              padding: () => (hasThumb() ? 5 : { left: textPadding, right: textPadding }),
              style: computed<TaffyStyle>(() => ({
                maxSize: {
                  width: t.Dimension.length(maxWidth()),
                },
                size: {
                  width: hasThumb() ? t.Dimension.length(bubbleW()) : t.Dimension.auto(),
                  height: t.Dimension.length(bubbleH()),
                },
              })),
              visual: fixed<VisualSpec>({
                hit: HitMode.IgnoreSubtree,
                shape: { kind: 'SelfRRect', radius: 10 },
                underlay: [
                  { op: 'shape', paint: { color: color4f(HUD_HEX, 0.94), antiAlias: true } },
                  {
                    op: 'shape',
                    geometry: { kind: 'SelfRRect', radius: 10, inset: 0.5 },
                    paint: {
                      style: 'Stroke',
                      strokeWidth: 1,
                      color: color4f('#ffffff', 0.16),
                      antiAlias: true,
                    },
                  },
                ],
              }),
            },
            Show({
              when: hasThumb,
              children: () =>
                Show({
                  when: () => props.stage().scrubThumbAsset || false,
                  children: (imgScope, assetKey) =>
                    Image(imgScope, {
                      assetKey,
                      role: fixed('scrub'),
                      width: thumbW,
                      height: thumbH,
                      radius: fixed(7),
                      fit: fixed('cover'),
                    }),
                  fallback: () =>
                    ChapterReadout(props.stage, (m) => m.read(scrubSlot), {
                      width: thumbW,
                      height: thumbH,
                    }),
                }),
            }),
            Row(
              bubbleScope,
              { align: 'center', gap },
              PlaybackTime(bubbleScope, (m) => m.read(scrubSlot), {
                padded: true,
                durationMs,
              }),
              Show({
                when: () => props.stage().chapters.length > 0,
                children: () =>
                  ChapterReadout(props.stage, (m) => m.read(scrubSlot), { width: titleWidth }),
              }),
            ),
          ),
        );
      },
    }),
  );
}
