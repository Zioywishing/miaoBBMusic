/**
 * Zero-JS-reentry playback timeline (`PlayerTimeline`).
 *
 * High-frequency playback progress, buffered rail, thumb translation, and second-granular
 * time label are driven directly by Rust `StageSurfaceStore::bindTimeline(...)` via native
 * `Slot<Matrix>` and `DrawOp::Custom` — ZERO JS callbacks, ZERO Taffy relayouts, and ZERO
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
  type Matrix3,
  type NodeHandle,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import {
  For,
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
import { createMatrixTweenController } from '../../native/motion';
import { hostStageSurface, type StageTimelineSpec } from '../../native/stageSurface';
import type { PlayerActionIntent } from '../../native/uiIntents';
import type { PlayerControlsStore } from '../../stores/player/controls';
import { DURATION } from '../../theme/motion';
import { HIT_TARGET_MIN, color4f } from '../../theme/tokens';
import { formatDurationMs } from '../../utils/format';

export interface PlayerTimelineProps {
  readonly stage: Accessor<PlayerStageProjection>;
  readonly controls: PlayerControlsStore;
  readonly width?: Accessor<number> | '100%' | undefined;
  readonly fallbackWidth?: Accessor<number> | undefined;
  readonly interactions: InteractionRegistry;
  readonly reduced: Accessor<boolean>;
  readonly timeLabelNode?: Accessor<NodeHandle | null> | undefined;
  readonly labelWidth?: Prop<number> | undefined;
  readonly labelHeight?: Prop<number> | undefined;
  readonly showTotal?: Prop<boolean> | undefined;
  readonly onAction: (intent: PlayerActionIntent) => void;
}

const RAIL_REST_HEIGHT = 3;
const RAIL_ACTIVE_HEIGHT = 5;
const RAIL_REST_SCALE_Y = RAIL_REST_HEIGHT / RAIL_ACTIVE_HEIGHT;
const RAIL_HEIGHT_DURATION_SECS = DURATION.micro / 1000;
const THUMB_SIZE = 12;
const INK_HEX = '#f2f3f5';
const HUD_HEX = '#121318';

function clampUnit(v: number): number {
  if (!Number.isFinite(v) || v <= 0) return 0;
  return v >= 1 ? 1 : v;
}

function scaleXMatrix(ratio: number): Matrix3 {
  const sx = Math.max(0.0001, clampUnit(ratio));
  return [sx, 0, 0, 0, 1, 0, 0, 0, 1];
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

  const playedMatrixSlot = createSlot(scope, SlotKind.Matrix, scaleXMatrix(0));
  const bufferedMatrixSlot = createSlot(scope, SlotKind.Matrix, scaleXMatrix(0));
  const thumbMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const trackMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());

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
  const labelWidth = computed<number>(() => Math.max(48, readPropOr(props.labelWidth, 116)));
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
          playedMatrixSlot: playedMatrixSlot.handle,
          bufferedMatrixSlot: bufferedMatrixSlot.handle,
          thumbMatrixSlot: thumbMatrixSlot.handle,
          trackMatrixSlot: trackMatrixSlot.handle,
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

  const syncScrubSlots = (ms: number): void => {
    const dur = untrack(durationMs);
    const w = untrack(trackWidth);
    const r = dur > 0 ? clampUnit(ms / dur) : 0;
    const travel = Math.max(0, w - THUMB_SIZE);
    playedMatrixSlot.set(scaleXMatrix(r));
    thumbMatrixSlot.set(skia().Matrix.translate(travel * r, 0));
  };

  // Update slots immediately ONLY while user is actively scrubbing (zero ticks when idle).
  watch(scope, props.controls.scrubMs, (ms) => {
    if (ms !== null) {
      syncScrubSlots(ms);
    }
  });

  const msFromLocalX = (localX: number): number => {
    const dur = untrack(durationMs);
    if (dur <= 0 || !Number.isFinite(localX)) return 0;
    const w = untrack(trackWidth);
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

  const railExpanded = computed<boolean>(
    () => props.controls.scrubMs() !== null || interactive.hovered(),
  );
  const railHeightTop = (HIT_TARGET_MIN - RAIL_ACTIVE_HEIGHT) * 0.5;
  const railPivotY = RAIL_ACTIVE_HEIGHT * 0.5;
  const initialRailSy = untrack(railExpanded) ? 1 : RAIL_REST_SCALE_Y;
  const railHeightMatrixSlot = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const railHeightTween = createMatrixTweenController(scope, railHeightMatrixSlot.handle, {
    pivot: [0, railPivotY],
    initial: [1, initialRailSy, 0, 0],
    curve: 'ease',
    durationSecs: RAIL_HEIGHT_DURATION_SECS,
  });

  watch(
    scope,
    () => [railExpanded(), props.reduced()] as const,
    ([expanded, isReduced]) => {
      const targetSy = expanded ? 1 : RAIL_REST_SCALE_Y;
      if (isReduced) {
        railHeightTween.snap([1, targetSy, 0, 0], [0, railPivotY]);
      } else {
        railHeightTween.start([1, targetSy, 0, 0], {
          durationSecs: RAIL_HEIGHT_DURATION_SECS,
          curve: 'ease',
          pivot: [0, railPivotY],
          reducedMotion: false,
        });
      }
    },
    { equals: shallowArrayEqual },
  );

  const thumbTop = (HIT_TARGET_MIN - THUMB_SIZE) * 0.5;

  const chapterTicks = computed<readonly { readonly key: string; readonly ratio: number }[]>(() => {
    const st = props.stage();
    if (st.live || st.durationMs <= 0 || st.chapters.length === 0) return [];
    const out: { readonly key: string; readonly ratio: number }[] = [];
    for (let i = 0; i < st.chapters.length; i++) {
      const ch = st.chapters[i]!;
      if (ch.fromMs > 0 && ch.fromMs < st.durationMs) {
        out.push({
          key: `${ch.fromMs}:${i}`,
          ratio: clampUnit(ch.fromMs / st.durationMs),
        });
      }
    }
    return out;
  });

  const loopRange = computed<{ readonly left: number; readonly width: number } | null>(() => {
    const st = props.stage();
    if (st.live || st.durationMs <= 0 || st.loopA === null || st.loopB === null) return null;
    if (st.loopB <= st.loopA) return null;
    const w = trackWidth();
    const from = clampUnit(st.loopA / st.durationMs) * w;
    const to = clampUnit(st.loopB / st.durationMs) * w;
    return { left: from, width: Math.max(2, to - from) };
  });

  const scrubPreview = computed<{
    readonly ms: number;
    readonly ratio: number;
    readonly label: string;
    readonly thumbAsset: string;
  } | null>(() => {
    const ms = props.controls.scrubMs();
    const st = props.stage();
    if (ms === null || st.live || st.durationMs <= 0) return null;
    const chapter = resolveChapterTitle(st.chapters, ms, st.scrubChapterTitle);
    const timeStr = formatDurationMs(ms);
    return {
      ms,
      ratio: clampUnit(ms / st.durationMs),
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

  const railGroupStyle = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(railHeightTop),
    },
    size: {
      width: t.Dimension.percent(1),
      height: t.Dimension.length(RAIL_ACTIVE_HEIGHT),
    },
  });

  const fullRailStyle = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.percent(1),
      height: t.Dimension.percent(1),
    },
  });

  const railGroupVisual = fixed<VisualSpec>({
    hit: HitMode.IgnoreSubtree,
    transform: railHeightMatrixSlot.handle,
  });

  const trackBgVisual = fixed<VisualSpec>({
    hit: HitMode.IgnoreSubtree,
    shape: { kind: 'SelfRRect', radius: RAIL_ACTIVE_HEIGHT * 0.5 },
    content: [{ op: 'shape', paint: { color: color4f('#ffffff', 0.22), antiAlias: true } }],
  });

  const bufferedVisual = fixed<VisualSpec>({
    hit: HitMode.IgnoreSubtree,
    transform: bufferedMatrixSlot.handle,
    shape: { kind: 'SelfRRect', radius: RAIL_ACTIVE_HEIGHT * 0.5 },
    content: [{ op: 'shape', paint: { color: color4f('#ffffff', 0.36), antiAlias: true } }],
  });

  const playedVisual = fixed<VisualSpec>({
    hit: HitMode.IgnoreSubtree,
    transform: playedMatrixSlot.handle,
    shape: { kind: 'SelfRRect', radius: RAIL_ACTIVE_HEIGHT * 0.5 },
    content: [{ op: 'shape', paint: { color: color4f(INK_HEX), antiAlias: true } }],
  });

  const thumbVisual = computed<VisualSpec>(() => {
    const showThumb =
      props.stage().coarse || props.controls.scrubMs() !== null || interactive.hovered();
    return {
      hit: HitMode.IgnoreSubtree,
      transform: thumbMatrixSlot.handle,
      shape: { kind: 'SelfRRect', radius: THUMB_SIZE * 0.5 },
      ...(showThumb
        ? {
            content: [{ op: 'shape', paint: { color: color4f('#ffffff'), antiAlias: true } }],
          }
        : {}),
    };
  });

  const trackStretchStyle = fixed<TaffyStyle>({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.percent(1),
      height: t.Dimension.percent(1),
    },
  });

  return LimNode(
    {
      style: containerStyle,
      visual: fixed<VisualSpec>({ hit: HitMode.PassThroughSelf }),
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
    // Interactive hit/scrub container shares `trackMatrixSlot` with rendered rail/thumb so hit target matches 1:1 during fullscreen flight
    LimNode(
      {
        style: trackStretchStyle,
        visual: (): VisualSpec => ({
          hit: interactiveEnabled() ? HitMode.SelfOnly : HitMode.IgnoreSubtree,
          transform: trackMatrixSlot.handle,
        }),
        attach: interactive.attach,
      },
      // 1-4. Rail group animated smoothly between 3 dp (rest) and 5 dp (hover/scrub) over 120 ms
      LimNode(
        { style: railGroupStyle, visual: railGroupVisual },
        // 1. Background rail
        LimNode({ style: fullRailStyle, visual: trackBgVisual }),
        // 2. Native-slot-driven buffered bar
        LimNode({
          style: fullRailStyle,
          visual: bufferedVisual,
          onMountNode: (h) => bufferedNodeSig(h),
          onUnmountNode: () => bufferedNodeSig(null),
        }),
        // 3. Native-slot-driven played bar
        LimNode({
          style: fullRailStyle,
          visual: playedVisual,
          onMountNode: (h) => playedNodeSig(h),
          onUnmountNode: () => playedNodeSig(null),
        }),
        // 4. Optional A-B loop segment highlight
        Show({
          when: loopRange,
          children: (_loopScope, range) =>
            LimNode({
              style: computed<TaffyStyle>(() => ({
                position: t.Position.Absolute,
                inset: {
                  left: t.LengthPercentageAuto.length(range().left),
                  top: t.LengthPercentageAuto.length(0),
                },
                size: {
                  width: t.Dimension.length(range().width),
                  height: t.Dimension.percent(1),
                },
              })),
              visual: fixed({
                hit: HitMode.IgnoreSubtree,
                shape: { kind: 'SelfRRect', radius: RAIL_ACTIVE_HEIGHT * 0.5 },
                content: [
                  { op: 'shape', paint: { color: color4f('#edeef0', 0.72), antiAlias: true } },
                ],
              }),
            }),
        }),
      ),
      // 5. Chapter marker ticks
      For({
        each: chapterTicks,
        key: (item) => item.key,
        children: (_tickScope, item) =>
          LimNode({
            style: computed<TaffyStyle>(() => ({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(item().ratio * trackWidth() - 1),
                top: t.LengthPercentageAuto.length((HIT_TARGET_MIN - 6) * 0.5),
              },
              size: {
                width: t.Dimension.length(2),
                height: t.Dimension.length(6),
              },
            })),
            visual: fixed({
              hit: HitMode.IgnoreSubtree,
              shape: { kind: 'SelfRRect', radius: 1 },
              content: [
                { op: 'shape', paint: { color: color4f('#0e0f12', 0.78), antiAlias: true } },
              ],
            }),
          }),
      }),
      // 6. Native-slot-driven thumb knob
      LimNode({
        style: fixed<TaffyStyle>({
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(0),
            top: t.LengthPercentageAuto.length(thumbTop),
          },
          size: {
            width: t.Dimension.length(THUMB_SIZE),
            height: t.Dimension.length(THUMB_SIZE),
          },
        }),
        visual: thumbVisual,
        onMountNode: (h) => thumbNodeSig(h),
        onUnmountNode: () => thumbNodeSig(null),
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
        const thumbW = computed(() => (trackWidth() <= 520 ? 128 : 160));
        const thumbH = computed(() => (trackWidth() <= 520 ? 72 : 90));
        const bubbleW = computed(() => (hasThumb() ? thumbW() + 12 : Math.min(200, trackWidth())));
        const bubbleH = computed(() => (hasThumb() ? thumbH() + 34 : 30));
        const bubbleLeft = computed(() => {
          const w = trackWidth();
          const bw = bubbleW();
          const raw = preview().ratio * w - bw * 0.5;
          return Math.max(0, Math.min(Math.max(0, w - bw), raw));
        });

        return LimNode(
          {
            style: computed<TaffyStyle>(() => ({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(bubbleLeft()),
                top: t.LengthPercentageAuto.length(-(bubbleH() + 8)),
              },
              size: {
                width: t.Dimension.length(bubbleW()),
                height: t.Dimension.length(bubbleH()),
              },
            })),
            visual: fixed<VisualSpec>({
              hit: HitMode.IgnoreSubtree,
              clip: ClipScope.None,
            }),
          },
          ElevationShadow(bubbleScope, {
            level: fixed('large'),
            dark: fixed(true),
            width: bubbleW,
            height: bubbleH,
            radius: fixed(10),
          }),
          Column(
            bubbleScope,
            {
              align: 'center',
              gap: 4,
              padding: 6,
              style: computed<TaffyStyle>(() => ({
                size: {
                  width: t.Dimension.length(bubbleW()),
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
                  radius: fixed(6),
                  fit: fixed('cover'),
                }),
            }),
            Text(bubbleScope, {
              text: () => preview().label,
              color: fixed(color4f(INK_HEX)),
              fontSize: fixed(12),
              fontWeight: fixed(550),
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
