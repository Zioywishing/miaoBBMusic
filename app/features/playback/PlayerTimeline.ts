/**
 * Zero-JS-reentry playback timeline (`PlayerTimeline`).
 *
 * High-frequency playback progress, buffered rail, thumb translation, and second-granular
 * time label are driven directly by Rust `StageSurfaceStore::bindTimeline(...)` via raw
 * playback inputs, native motion mappings and a native label — ZERO JS callbacks, ZERO Taffy relayouts, and ZERO
 * `SkPicture` re-records during steady playback.
 *
 * Only explicit user scrubbing (`DragAxis = 'horizontal'` or track tap) updates local scrub
 * slots, shows the preview bubble (thumbnail + target time + chapter), and emits `scrubPreview`
 * / `seek` intents.
 */

import {
  ClipScope,
  HitMode,
  SlotKind,
  skia,
  taffy,
  type NodeHandle,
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
  readPropOr,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  DragPhase,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import { ElevationShadow } from '../../components/ElevationShadow';
import { Column } from '../../components/Flex';
import { Image } from '../../components/Image';
import { Text } from '../../components/Text';
import type { PlayerStageProjection } from '../../contracts/player';
import { observeNodeLayout } from '../../native/layoutMeasure';
import { bindMotionMapping } from '../../native/motionMapping';
import { THUMB_SIZE, TimelineTrack, timelineWidth } from './TimelineTrack';
import { hostStageSurface, type StageTimelineSpec } from '../../native/stageSurface';
import type { PlayerActionIntent } from '../../native/uiIntents';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { HIT_TARGET_MIN, color4f } from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';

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
  readonly timeLabelNode?: Accessor<NodeHandle | null> | undefined;
  readonly labelWidth?: Prop<number> | undefined;
  readonly labelHeight?: Prop<number> | undefined;
  readonly showTotal?: Prop<boolean> | undefined;
  readonly onAction: (intent: PlayerActionIntent) => void;
}

const INK_HEX = '#f2f3f5';
const HUD_HEX = '#121318';

function clampUnit(v: number): number {
  if (!Number.isFinite(v) || v <= 0) return 0;
  return v >= 1 ? 1 : v;
}

export function resolveChapterTitle(
  chapters: readonly { readonly fromMs: number; readonly title: string }[],
  ms: number,
  explicitTitle?: string,
): string {
  const trimmed = explicitTitle?.trim() ?? '';
  if (trimmed.length > 0) return trimmed;
  let matched = '';
  for (let i = 0; i < chapters.length; i++) {
    const ch = chapters[i]!;
    if (ch.fromMs <= ms) {
      matched = ch.title;
    } else {
      break;
    }
  }
  return matched;
}

export function PlayerTimeline(scope: Scope, props: PlayerTimelineProps): LimChild {
  const t = taffy();

  const initial = untrack(props.stage);
  const playbackSlot = createSlot(scope, SlotKind.Vec4, [
    initial.positionMs,
    initial.durationMs,
    initial.bufferedMs,
    0,
  ]);
  const widthDeltaSlot = createSlot(scope, SlotKind.Scalar, 0);
  const scrubSlot = createSlot(scope, SlotKind.Scalar, untrack(props.controls.scrubMs) ?? -1);
  const hitRect = createSlot(scope, SlotKind.Vec4, [0, 0, 0, HIT_TARGET_MIN]);

  const playedNodeSig = signal<NodeHandle | null>(null);
  const bufferedNodeSig = signal<NodeHandle | null>(null);
  const thumbNodeSig = signal<NodeHandle | null>(null);
  const internalTimeLabelNodeSig = signal<NodeHandle | null>(null);
  const measuredTrackWidth = signal<number | null>(null);

  let unobserveTrack: (() => void) | undefined;
  const cleanupTrackObserver = (): void => {
    unobserveTrack?.();
    unobserveTrack = undefined;
  };
  scope.onCleanup(cleanupTrackObserver);

  const resolvedTimeLabelNode = computed<NodeHandle | null>(() =>
    props.timeLabelNode !== undefined ? props.timeLabelNode() : internalTimeLabelNodeSig(),
  );

  const trackWidth = computed<number>(() => {
    const measured = measuredTrackWidth();
    if (measured !== null && measured > 0) return measured;
    if (typeof props.width === 'function') return Math.max(1, props.width());
    if (props.fallbackWidth !== undefined) return Math.max(1, props.fallbackWidth());
    return 1;
  });
  const durationMs = computed<number>(() => Math.max(0, props.stage().durationMs));
  const isPip = computed<boolean>(() => props.stage().pip);
  const showTotal = computed<boolean>(() =>
    readPropOr(props.showTotal, trackWidth() > 300 || isPip()),
  );
  const labelWidth = computed<number>(() => Math.max(0, readPropOr(props.labelWidth, 0)));
  const labelHeight = computed<number>(() => Math.max(16, readPropOr(props.labelHeight, 20)));
  const interactiveEnabled = computed<boolean>(() => {
    const st = props.stage();
    return (
      !st.live &&
      st.durationMs > 0 &&
      (st.error === null || st.error.length === 0) &&
      !props.controls.locked()
    );
  });

  let timelineBindingId: number | null = null;

  const buildSpec = (): StageTimelineSpec => ({
    trackWidth: untrack(trackWidth),
    thumbSize: THUMB_SIZE,
    labelWidth: untrack(labelWidth),
    labelHeight: untrack(labelHeight),
    fontSize: 12,
    showTotal: untrack(showTotal),
    pip: untrack(isPip),
    durationMs: untrack(durationMs),
  });

  const unbindTimeline = (): void => {
    if (timelineBindingId === null) return;
    const surface = hostStageSurface();
    if (surface === null) {
      timelineBindingId = null;
      return;
    }
    surface.unbindTimeline(timelineBindingId);
    timelineBindingId = null;
  };

  scope.onCleanup(unbindTimeline);
  scope.onResourceDispose(NativeResourcePhase.Reactive, unbindTimeline);

  // Bind native timeline slots once all four nodes are mounted; unbind immediately if any unmounts.
  watch(
    scope,
    () => [playedNodeSig(), bufferedNodeSig(), thumbNodeSig(), resolvedTimeLabelNode()] as const,
    ([playedNode, bufferedNode, thumbNode, timeLabelNode]) => {
      if (
        playedNode === null ||
        bufferedNode === null ||
        thumbNode === null ||
        timeLabelNode === null
      ) {
        unbindTimeline();
        return;
      }
      if (timelineBindingId !== null) return;
      const surface = hostStageSurface();
      if (surface === null) return;
      const res = surface.bindTimeline(
        {
          playedNode,
          bufferedNode,
          thumbNode,
          timeLabelNode,
        },
        {
          playbackSlot: playbackSlot.handle,
          widthDeltaSlot: widthDeltaSlot.handle,
        },
        buildSpec(),
      );
      timelineBindingId = res.id;
    },
    { equals: shallowArrayEqual },
  );

  // Update structural timeline parameters ONLY (never watches positionMs / bufferedMs!).
  watch(
    scope,
    () => [trackWidth(), durationMs(), showTotal(), isPip(), labelWidth(), labelHeight()] as const,
    () => {
      if (timelineBindingId === null) return;
      hostStageSurface()?.updateTimeline(timelineBindingId, buildSpec());
    },
    { equals: shallowArrayEqual },
  );

  watch(scope, props.controls.scrubMs, (ms) => {
    scrubSlot.set(ms ?? -1);
  });

  const msFromLocalX = (localX: number): number => {
    const dur = untrack(durationMs);
    if (dur <= 0 || !Number.isFinite(localX)) return 0;
    const w = Math.max(1, untrack(trackWidth) + widthDeltaSlot.get());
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
      if (!untrack(interactiveEnabled)) return;
      if (phase === DragPhase.Down) {
        const ms = msFromLocalX(localX);
        props.controls.beginScrub(ms);
        props.onAction({ kind: 'playerAction', op: 'scrubPreview', ms });
        return;
      }
      if (phase === DragPhase.Move) {
        const ms = msFromLocalX(localX);
        if (untrack(props.controls.scrubMs) !== ms) {
          props.controls.updateScrub(ms);
          props.onAction({ kind: 'playerAction', op: 'scrubPreview', ms });
        }
        return;
      }
      if (phase === DragPhase.Up) {
        const finalMs = Number.isFinite(localX)
          ? msFromLocalX(localX)
          : (untrack(props.controls.scrubMs) ?? 0);
        props.controls.commitScrub(finalMs);
        props.onAction({ kind: 'playerAction', op: 'scrubPreview', ms: null });
        props.onAction({ kind: 'playerAction', op: 'seek', ms: finalMs });
        return;
      }
      // DragPhase.Cancel: abort preview cleanly without seeking.
      props.controls.cancelScrub();
      props.onAction({ kind: 'playerAction', op: 'scrubPreview', ms: null });
    },
    a11y: () => ({
      role: A11yRole.Slider,
      label: '播放进度',
      disabled: !interactiveEnabled(),
    }),
  });

  const scrubPreview = computed<{
    readonly label: string;
    readonly thumbAsset: string;
  } | null>(() => {
    const ms = props.controls.scrubMs();
    const st = props.stage();
    if (ms === null || st.live || st.pip || st.durationMs <= 0) return null;
    const chapter = resolveChapterTitle(st.chapters, ms, st.scrubChapterTitle);
    const timeStr = formatDurationMs(ms);
    return {
      label: chapter.length > 0 ? `${timeStr} · ${chapter}` : timeStr,
      thumbAsset: st.scrubThumbAsset,
    };
  });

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
      },
      TimelineTrack(scope, {
        width: trackWidth,
        stage: props.stage,
        dark: props.dark,
        dpr: props.dpr,
        playbackSlot: playbackSlot.handle,
        widthDeltaSlot: widthDeltaSlot.handle,
        hitRect: hitRect.handle,
        scrubSlot: scrubSlot.handle,
        expanded: computed(
          () =>
            props.controls.scrubMs() !== null || (!props.stage().coarse && interactive.hovered()),
        ),
        reduced: props.reduced,
        played: playedNodeSig,
        buffered: bufferedNodeSig,
        thumb: thumbNodeSig,
      }),
    ),
    // 7. Internal time label node fallback when mounted standalone (outside PlayerControls)
    Show({
      when: () => props.timeLabelNode === undefined,
      children: () =>
        LimNode({
          style: fixed<TaffyStyle>({
            position: t.Position.Absolute,
            inset: {
              left: t.LengthPercentageAuto.length(0),
              top: t.LengthPercentageAuto.length(0),
            },
            size: {
              width: t.Dimension.length(0),
              height: t.Dimension.length(0),
            },
          }),
          visual: fixed({ hit: HitMode.IgnoreSubtree }),
          onMountNode: (h) => internalTimeLabelNodeSig(h),
          onUnmountNode: () => internalTimeLabelNodeSig(null),
        }),
    }),
    // 8. Scrub preview bubble (thumbnail + target timestamp + chapter title)
    Show({
      when: scrubPreview,
      children: (bubbleScope, preview) => {
        const hasThumb = computed(() => preview().thumbAsset.length > 0);
        const narrow = computed(() => (props.stageWidth?.() ?? trackWidth()) <= 600);
        const thumbW = computed(() => (narrow() ? 128 : 160));
        const thumbH = computed(() => (narrow() ? 72 : 90));
        const bubbleH = computed(() => (hasThumb() ? thumbH() + 32.6 : 27.8));
        const measured = signal(0);
        let stop: (() => void) | undefined;
        bubbleScope.onCleanup(() => stop?.());
        const bubbleW = computed(() => (hasThumb() ? thumbW() + 10 : measured()));
        const matrix = createSlot(bubbleScope, SlotKind.Matrix, skia().Matrix.identity());
        bindMotionMapping(bubbleScope, (m) => {
          const w = timelineWidth(m, trackWidth(), widthDeltaSlot.handle);
          const offset = m.min(m.mul(w, 0.5), hasThumb() ? thumbW() / 2 + 12 : 56);
          const center = m.clamp(
            m.mul(w, m.div(m.max(0, m.read(scrubSlot.handle)), Math.max(1, durationMs()))),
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
              padding: () => (hasThumb() ? 5 : { left: 15.4, right: 15.4 }),
              style: computed<TaffyStyle>(() => ({
                maxSize: {
                  width: t.Dimension.length(
                    hasThumb() ? thumbW() + 10 : Math.min(thumbW() + 22.8, trackWidth() * 0.78),
                  ),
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
              children: (imgScope) =>
                Image(imgScope, {
                  assetKey: () => preview().thumbAsset,
                  role: fixed('scrub'),
                  width: thumbW,
                  height: thumbH,
                  radius: fixed(7),
                  fit: fixed('cover'),
                }),
            }),
            Text(bubbleScope, {
              text: () => preview().label,
              color: fixed(color4f(INK_HEX)),
              fontSize: fixed(12),
              fontWeight: fixed(500),
              maxLines: fixed(1),
              ellipsis: fixed(true),
              align: fixed('center'),
            }),
          ),
        );
      },
    }),
  );
}
