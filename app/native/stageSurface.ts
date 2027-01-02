/** Retained native media facts, drag input and generic shaped text resources. */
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
  readonly gestureNode: NodeHandle;
}

export interface StageSurfaceSlots {
  readonly stageRectSlot: SlotHandle<SlotKind.Vec4>;
  readonly stageRadiusSlot: SlotHandle<SlotKind.Scalar>;
  readonly frameSlot: SlotHandle<SlotKind.Image>;
  readonly videoMatrixSlot: SlotHandle<SlotKind.Matrix>;
  readonly colorRevSlot: SlotHandle<SlotKind.Scalar>;
  /** Media position, duration, buffered end and scrub override (-1 for none), in ms. */
  readonly playbackSlot: SlotHandle<'vec4'>;
  /** World origin, media time in milliseconds and brightness. */
  readonly originSlot: SlotHandle<'vec4'>;
  readonly gestureSlot: SlotHandle<'vec4'>;
  readonly contact: SlotHandle<'vec4'>;
  readonly initial: SlotHandle<'vec4'>;
  readonly request: SlotHandle<'vec4'>;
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
  readonly contentWidthDeltaSlot?: SlotHandle<SlotKind.Scalar> | undefined;
}

export interface GesturePolicy {
  seekMs: number;
  split: number;
  brightnessMin: number;
  boostSpeed: number;
  volumeRight: boolean;
  vertical: boolean;
  rollback: boolean;
  slop: number;
}
export interface StageSurfaceSpec {
  readonly gesturePolicy: GesturePolicy;
  readonly window: readonly [number, number, number, number];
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
}

export interface GlyphRun {
  text: string;
  font: string;
  weight: number;
  size: number;
  width: number;
  lines: number;
  color: number;
  center: boolean;
  stroke: number;
  outline: number;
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
  bindDrag(node: NodeHandle, slot: SlotHandle<'scalar'>): number;
  unbindDrag(id: number): boolean;
  measureRuns?(runs: readonly GlyphRun[]): number[];
  attachRun?(node: NodeHandle, run: GlyphRun): void;
  bindSample?(slot: SlotHandle<'vec4'>): number;
  unbindSample?(id: number): boolean;
}

interface StageSurfaceGlobalScope {
  __lim_stage_surface?: LimStageSurfaceGlobal | undefined;
}

const g = globalThis as unknown as StageSurfaceGlobalScope;

export function hostStageSurface(): LimStageSurfaceGlobal | null {
  return g.__lim_stage_surface ?? null;
}
