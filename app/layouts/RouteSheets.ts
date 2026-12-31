import {
  computed,
  createSlot,
  fixed,
  For,
  LimNode,
  Show,
  signal,
  untrack,
  type Accessor,
  type Scope,
} from '@lim/signals-runtime';
import {
  HitMode,
  skia,
  SlotKind,
  type Matrix3,
  type NodeHandle,
  type VisualSpec,
} from '@lim/ui-core';
import { useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import { photoControls } from '../features/community/photo';
import { emitUiIntent } from '../native/uiIntents';
import { relationsHeading } from '../router/pages';
import type { SheetResource } from '../contracts/sections';
import { screen } from '../theme/layout';
import { DURATION, easeCurve } from '../theme/motion';
import { color4f, resolvePalette } from '../theme/tokens';
import { NativePart } from './NativePart';

export function sheetPlan(list: readonly SheetResource[], width: number, coarse: boolean) {
  return list.map((r, index) => ({
    key: r.widget + '/' + r.id + '/' + index,
    ...r,
    photo: r.widget === 'lightbox' ? photoControls(width, coarse) : null,
    scrim: index === 0 && r.widget === 'relations',
    interactive: r.phase === 'current' || r.phase === 'enter',
    ...(r.widget === 'relations' ? relationsHeading(r.own) : { title: '', placeholder: '' }),
  }));
}

function sheetMatrix(w: number, h: number, progress: number, gallery: boolean): Matrix3 {
  const a = Math.max(0, Math.min(1, progress));
  const k = 1 - a;
  if (k <= 0) return skia().Matrix.identity();
  if (gallery) {
    const scale = 1 - 0.04 * k;
    return [scale, 0, w * 0.5 * (1 - scale), 0, scale, h * 0.5 * (1 - scale), 0, 0, 1];
  }
  if (w <= 600) {
    return skia().Matrix.translate(0, h * 0.82 * k);
  }
  return skia().Matrix.translate(Math.min(w * 0.9, 416) * k, 0);
}

const empty: readonly SheetResource[] = [];

export interface SheetMotionMeta {
  readonly hasEnter: boolean;
  readonly enterGallery: boolean;
  readonly hasLeave: boolean;
  readonly leaveGallery: boolean;
  readonly viewerAnchored: boolean;
  readonly width: number;
  readonly height: number;
}

export function RouteSheets(
  scope: Scope,
  props: {
    readonly dark: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
  },
) {
  const list = signal<readonly SheetResource[]>(empty);
  const width = signal(0);
  const coarse = signal(false);
  const ordered = computed(() => sheetPlan(list(), width(), coarse()));
  const palette = computed(() => resolvePalette(props.dark()));
  const mounts = new Map<string, NodeHandle>();

  // Dual independent slot pairs so nested returns keep the parent sheet
  // completely opaque and static while only the departing child slides out.
  const enterMatrix = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const enterOpacity = createSlot(scope, SlotKind.Scalar, 1);
  const leaveMatrix = createSlot(scope, SlotKind.Matrix, skia().Matrix.identity());
  const leaveOpacity = createSlot(scope, SlotKind.Scalar, 1);

  let enterDirty = false;
  let leaveDirty = false;
  let motionMeta: SheetMotionMeta = {
    hasEnter: false,
    enterGallery: false,
    hasLeave: false,
    leaveGallery: false,
    viewerAnchored: false,
    width: 0,
    height: 0,
  };

  const node = For({
    each: ordered,
    key: (row) => row.key,
    children: (rowScope, row) => {
      const key = row().key;
      const scrimInteractive = useInteractive(rowScope, props.interactions, {
        onClick: () => {
          if (!untrack(() => row().interactive)) return;
          emitUiIntent({ kind: 'back' });
        },
        trackPress: false,
        trackHover: false,
      });

      const contentVisual = (): VisualSpec => {
        const cur = row();
        const isGallery = cur.photo !== null;
        const hit = cur.interactive ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree;
        if (cur.phase === 'enter') {
          return {
            hit,
            transform: enterMatrix.handle,
            ...(isGallery ? { layer: { opacity: enterOpacity.handle } } : {}),
          };
        }
        if (cur.phase === 'leave') {
          return {
            hit,
            transform: leaveMatrix.handle,
            ...(isGallery ? { layer: { opacity: leaveOpacity.handle } } : {}),
          };
        }
        return { hit };
      };

      const scrimVisual = (): VisualSpec => {
        const cur = row();
        const opacity =
          cur.phase === 'enter'
            ? enterOpacity.handle
            : cur.phase === 'leave'
              ? leaveOpacity.handle
              : 1;
        return {
          hit: cur.interactive ? HitMode.SelfOnly : HitMode.IgnoreSubtree,
          layer: { opacity },
          content: [{ op: 'shape', paint: { color: color4f(palette().scrim) } }],
        };
      };

      return LimNode(
        {
          style: fixed(screen),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        Show({
          when: () => row().photo === null && (row().scrim || row().interactive),
          children: () =>
            LimNode({
              style: fixed(screen),
              visual: () =>
                row().scrim
                  ? scrimVisual()
                  : { hit: row().interactive ? HitMode.SelfOnly : HitMode.IgnoreSubtree },
              attach: scrimInteractive.attach,
            }),
        }),
        LimNode(
          {
            style: fixed(screen),
            visual: contentVisual,
          },
          NativePart((handle) => {
            if (mounts.has(key)) throw new Error('Duplicate sheet lease');
            mounts.set(key, handle);
            return () => {
              if (mounts.get(key) === handle) mounts.delete(key);
            };
          }),
        ),
      );
    },
  });

  function present(
    w: number,
    h: number,
    touch: boolean,
    rows?: SheetResource[],
    elapsedMs?: number,
    viewerAnchored?: boolean,
    reduced?: boolean,
  ): void {
    width(w);
    coarse(touch);
    const nextRows = rows?.length ? rows : empty;
    list(nextRows);

    if (nextRows.length === 0) {
      motionMeta = {
        hasEnter: false,
        enterGallery: false,
        hasLeave: false,
        leaveGallery: false,
        viewerAnchored: Boolean(viewerAnchored),
        width: w,
        height: h,
      };
      if (enterDirty) {
        enterMatrix.set(skia().Matrix.identity());
        enterOpacity.set(1);
        enterDirty = false;
      }
      if (leaveDirty) {
        leaveMatrix.set(skia().Matrix.identity());
        leaveOpacity.set(1);
        leaveDirty = false;
      }
      return;
    }

    const t =
      reduced || elapsedMs === undefined
        ? 1
        : easeCurve(Math.max(0, Math.min(1, elapsedMs / DURATION.standard)));

    const enterRow = nextRows.find((r) => r.phase === 'enter');
    const leaveRow = nextRows.find((r) => r.phase === 'leave');
    const enterGallery = enterRow?.widget === 'lightbox';
    const leaveGallery = leaveRow?.widget === 'lightbox';
    motionMeta = {
      hasEnter: enterRow !== undefined,
      enterGallery,
      hasLeave: leaveRow !== undefined,
      leaveGallery,
      viewerAnchored: Boolean(viewerAnchored),
      width: w,
      height: h,
    };

    if (enterRow) {
      const a = enterGallery && viewerAnchored ? 1 : t;
      enterMatrix.set(sheetMatrix(w, h, a, enterGallery));
      enterOpacity.set(a);
      enterDirty = true;
    } else if (enterDirty) {
      enterMatrix.set(skia().Matrix.identity());
      enterOpacity.set(1);
      enterDirty = false;
    }

    if (leaveRow) {
      const a = leaveGallery && viewerAnchored ? 1 : 1 - t;
      leaveMatrix.set(sheetMatrix(w, h, a, leaveGallery));
      leaveOpacity.set(a);
      leaveDirty = true;
    } else if (leaveDirty) {
      leaveMatrix.set(skia().Matrix.identity());
      leaveOpacity.set(1);
      leaveDirty = false;
    }
  }

  return {
    node,
    present,
    bindings() {
      return ordered().map(
        ({ key, widget, interactive, scrim, title, placeholder, phase, photo }) => {
          const mount = mounts.get(key);
          if (!mount) throw new Error('Unbound sheet');
          return { mount, widget, interactive, scrim, title, placeholder, phase, photo };
        },
      );
    },
    slots: () => ({
      enterMatrix: enterMatrix.handle,
      enterOpacity: enterOpacity.handle,
      leaveMatrix: leaveMatrix.handle,
      leaveOpacity: leaveOpacity.handle,
    }),
    sheetMotionMeta: (): SheetMotionMeta => motionMeta,
  };
}
