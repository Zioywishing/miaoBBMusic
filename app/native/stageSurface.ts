/**
 * Scope-managed wrapper for `globalThis.__lim_stage_surface` bridging the
 * native decoupled video/danmaku/subtitle stage (`src/bindings/stage_surface.rs`)
 * and zero-JS-reentry playback timeline slots to `PlayerStageView` & `PlayerTimeline`.
 */

import type { NodeHandle, SlotHandle, SlotKind } from '@lim/ui-core';

export type StageAspectMode = 'fit' | 'fill' | '16:9' | '4:3';

/** `[top, right, bottom, left]` safe-area inset tuple in logical dp. */
export type StageSafeInsetsTuple = readonly [
  top: number,
  right: number,
  bottom: number,
  left: number,
];

export interface StageSurfaceNodes {
  readonly clipNode: NodeHandle;
  readonly videoNode: NodeHandle;
  readonly danmakuNode: NodeHandle;
  readonly subtitleNode: NodeHandle;
  readonly gestureNode: NodeHandle;
}

export interface StageSurfaceSlots {
  readonly stageRectSlot: SlotHandle<SlotKind.Vec4>;
  readonly stageRadiusSlot: SlotHandle<SlotKind.Scalar>;
  readonly frameSlot: SlotHandle<SlotKind.Image>;
  readonly videoMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly colorRevSlot: SlotHandle<SlotKind.Scalar>;
  readonly danmakuMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly subtitleMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly barsAlphaSlot: SlotHandle<SlotKind.Scalar>;
  readonly flightClipRectSlot?: SlotHandle<SlotKind.Vec4> | undefined;
  readonly flightClipRadiusSlot?: SlotHandle<SlotKind.Scalar> | undefined;
  readonly topScrimMatrixSlot?: SlotHandle<SlotKind.Matrix> | undefined;
  readonly bottomScrimMatrixSlot?: SlotHandle<SlotKind.Matrix> | undefined;
  readonly topStartShiftSlot?: SlotHandle<SlotKind.Matrix> | undefined;
  readonly topEndShiftSlot?: SlotHandle<SlotKind.Matrix> | undefined;
  readonly bottomStartShiftSlot?: SlotHandle<SlotKind.Matrix> | undefined;
  readonly bottomEndShiftSlot?: SlotHandle<SlotKind.Matrix> | undefined;
  readonly leftCenterShiftSlot?: SlotHandle<SlotKind.Matrix> | undefined;
  readonly spinnerShiftSlot?: SlotHandle<SlotKind.Matrix> | undefined;
  readonly titleClipRectSlot?: SlotHandle<SlotKind.Vec4> | undefined;
}

export interface StageSurfaceSpec {
  readonly stageRect: readonly [x: number, y: number, width: number, height: number];
  readonly radius: number;
  readonly aspect: StageAspectMode;
  readonly mirror: boolean;
  readonly active: boolean;
  readonly audioOnly: boolean;
  /** Opaque poster asset key bound to the stage for zero-seam poster rendering inside `videoNode`. */
  readonly posterAsset?: string | undefined;
  /** Safe-area insets `[top, right, bottom, left]` at flight start (`p = 0`). */
  readonly fromSafe?: StageSafeInsetsTuple | undefined;
  /** Resting/target safe-area insets `[top, right, bottom, left]` (`p = 1`). */
  readonly toSafe?: StageSafeInsetsTuple | undefined;
  /** Optional top inset above the embedded stage (e.g. phone black status filler). */
  readonly stageTopInset?: number | undefined;
  /** Optional non-safe bottom bar base padding so `max(baseBottom, safeBottom)` interpolates cleanly. */
  readonly bottomBaseInset?: number | undefined;
  readonly topScrimHeight?: number | undefined;
  readonly bottomScrimHeight?: number | undefined;
  readonly topRightToolsWidth?: number | undefined;
  readonly topLeftReserveWidth?: number | undefined;
}

export interface StageTimelineNodes {
  readonly playedNode: NodeHandle;
  readonly bufferedNode: NodeHandle;
  readonly thumbNode: NodeHandle;
  readonly timeLabelNode: NodeHandle;
}

export interface StageTimelineSlots {
  readonly playedMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly bufferedMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly thumbMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly trackMatrixSlot?: SlotHandle<SlotKind.Matrix> | undefined;
}

export interface StageTimelineSpec {
  readonly trackWidth: number;
  readonly thumbSize: number;
  readonly labelWidth: number;
  readonly labelHeight: number;
  readonly fontSize?: number | undefined;
  readonly showTotal: boolean;
  readonly pip: boolean;
  readonly durationMs: number;
}

export interface StageSurfaceBindResult {
  readonly id: number;
}

export interface LimStageSurfaceGlobal {
  bindStage(
    nodes: StageSurfaceNodes,
    slots: StageSurfaceSlots,
    spec: StageSurfaceSpec,
  ): StageSurfaceBindResult;
  updateStage(id: number, spec: StageSurfaceSpec): void;
  unbindStage(id: number): boolean;
  bindTimeline(
    nodes: StageTimelineNodes,
    slots: StageTimelineSlots,
    spec: StageTimelineSpec,
  ): StageSurfaceBindResult;
  updateTimeline(id: number, spec: StageTimelineSpec): void;
  unbindTimeline(id: number): boolean;
}

interface StageSurfaceGlobalScope {
  __lim_stage_surface?: LimStageSurfaceGlobal | undefined;
}

const g = globalThis as unknown as StageSurfaceGlobalScope;

export function hostStageSurface(): LimStageSurfaceGlobal | null {
  return g.__lim_stage_surface ?? null;
}
