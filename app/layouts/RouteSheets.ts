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
  ClipScope,
  HitMode,
  SlotKind,
  taffy,
  type TaffyStyle,
  type VisualSpec,
} from '@lim/ui-core';
import { modalBackdropA11y } from '../components/ModalSheet';
import { useInteractive, type InteractionRegistry } from '@lim/signals-widgets';
import type { GlassSurfaceMode } from '../components';
import { ImageViewerPanel } from '../features/community/ImageViewerPanel';
import { SpaceRelationsPanel } from '../features/community/SpaceRelationsPanel';
import { emitUiIntent } from '../native/uiIntents';
import type { SheetResource } from '../contracts/sections';
import type { DomainStores } from '../stores/domains';
import { screen } from '../theme/layout';
import { tryTransitionInputs } from '../native/transition';
import { observeWorldRect } from '../native/layoutMeasure';
import { sheetMotion, sheetSize } from './sheetMotion';
export type { SheetMotionMeta } from './sheetMotion';
import { RADIUS, color4f, resolvePalette } from '../theme/tokens';

export function sheetPlan(list: readonly SheetResource[], _width: number, _coarse: boolean) {
  return list.map((r, index) => ({
    key: r.widget + '/' + r.id + '/' + index,
    ...r,
    isGallery: r.widget === 'lightbox',
    scrim: index === 0 && r.widget === 'relations',
    interactive: r.phase === 'current' || r.phase === 'enter',
  }));
}

const empty: readonly SheetResource[] = [];

export interface RouteSheetsProps {
  readonly dark: Accessor<boolean>;
  readonly reduced?: Accessor<boolean> | undefined;
  readonly safeArea?: Accessor<readonly [number, number, number, number]> | undefined;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly interactions: InteractionRegistry;
  readonly stores?:
    | (Pick<DomainStores, 'space' | 'imageViewer'> & Partial<Pick<DomainStores, 'chrome'>>)
    | undefined;
}

export function RouteSheets(scope: Scope, props: RouteSheetsProps) {
  const t = taffy();
  const list = signal<readonly SheetResource[]>(empty);
  const width = signal(0);
  const height = signal(0);
  const coarse = signal(false);
  const ordered = computed(() => sheetPlan(list(), width(), coarse()));
  const palette = computed(() => resolvePalette(props.dark()));
  const reducedAcc: Accessor<boolean> = props.reduced ?? (() => false);
  const safeTop = computed(() => props.safeArea?.()[0] ?? 0);
  const safeRight = computed(() => props.safeArea?.()[1] ?? 0);
  const safeBottom = computed(() => props.safeArea?.()[2] ?? 0);
  const safeLeft = computed(() => props.safeArea?.()[3] ?? 0);
  const dprAcc: Accessor<number> = computed(
    () => props.dpr?.() ?? props.stores?.chrome?.dpr() ?? 1,
  );
  const glassModeAcc: Accessor<GlassSurfaceMode> = computed(
    () => props.glassMode?.() ?? props.stores?.chrome?.glassMode() ?? 'liquid',
  );

  // Dual independent slot pairs so nested returns keep the parent sheet
  // completely opaque and static while only the departing child slides out.
  const input = tryTransitionInputs()?.sheet ?? createSlot(scope, SlotKind.Scalar, 1).handle;
  const motion = sheetMotion(scope, input);
  const { enterMatrix, leaveMatrix, enterOpacity, leaveOpacity } = motion;
  const node = For({
    each: ordered,
    key: (row) => row.key,
    children: (rowScope, row) => {
      const scrimInteractive = useInteractive(rowScope, props.interactions, {
        a11y: () => modalBackdropA11y(!row().interactive),
        onClick: () => {
          if (!untrack(() => row().interactive)) return;
          emitUiIntent({ kind: 'back' });
        },
        trackPress: false,
        trackHover: false,
      });

      const contentVisual = (): VisualSpec => {
        const cur = row();
        const hit = cur.interactive ? HitMode.PassThroughSelf : HitMode.IgnoreSubtree;
        if (cur.phase === 'enter') {
          return {
            hit,
            transform: enterMatrix.handle,
            ...(cur.isGallery ? { layer: { opacity: enterOpacity.handle } } : {}),
          };
        }
        if (cur.phase === 'leave') {
          return {
            hit,
            transform: leaveMatrix.handle,
            ...(cur.isGallery ? { layer: { opacity: leaveOpacity.handle } } : {}),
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

      const size = computed(() => sheetSize(Math.max(1, width()), Math.max(1, height())));
      const isMobileSheet = () => size().mobile;
      const sheetW = () => size().width;
      const sheetH = () => size().height;
      const relationsPanelStyle = computed<TaffyStyle>(() => {
        const w = Math.max(1, width());
        const h = Math.max(1, height());
        const sw = sheetW();
        const sh = sheetH();
        return {
          position: t.Position.Absolute,
          inset: {
            left: t.LengthPercentageAuto.length(Math.max(0, w - sw)),
            top: t.LengthPercentageAuto.length(Math.max(0, h - sh)),
          },
          size: {
            width: t.Dimension.length(sw),
            height: t.Dimension.length(sh),
          },
          display: t.Display.Flex,
          flexDirection: t.FlexDirection.Column,
        };
      });

      const relationsPanelVisual = computed<VisualSpec>(() => {
        const cur = row();
        const p = palette();
        const radius = isMobileSheet() ? RADIUS.dialog : 0;
        return {
          hit: cur.interactive ? HitMode.SelfOnly : HitMode.IgnoreSubtree,
          clip: ClipScope.Children,
          shape: radius > 0 ? { kind: 'SelfRRect', radius } : { kind: 'SelfBox' },
          underlay: [
            {
              op: 'shape',
              paint: { color: color4f(p.surface), antiAlias: true },
            },
          ],
          overlay: [
            {
              op: 'shape',
              paint: {
                color: color4f(p.line),
                style: 'Stroke',
                strokeWidth: 1,
                antiAlias: true,
              },
            },
          ],
        };
      });

      return LimNode(
        {
          style: fixed(screen),
          visual: fixed({ hit: HitMode.PassThroughSelf }),
        },
        // Explicit HitMode.SelfOnly backdrop scrim blocks pointer/wheel penetration to backing page.
        Show({
          when: () => !row().isGallery && (row().scrim || row().interactive),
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
          Show({
            when: () => row().widget === 'relations' && props.stores !== undefined,
            children: (relScope) =>
              LimNode(
                {
                  style: relationsPanelStyle,
                  visual: relationsPanelVisual,
                  onMountNode: (node) => relScope.onCleanup(observeWorldRect(node, motion.measure)),
                },
                SpaceRelationsPanel(relScope, {
                  data: () => row().spaceData ?? null,
                  store: props.stores!.space,
                  width: sheetW,
                  height: sheetH,
                  safeBottom,
                  coarse,
                  palette,
                  reduced: reducedAcc,
                  interactions: props.interactions,
                  asSheet: true,
                  onClose: () => emitUiIntent({ kind: 'back' }),
                }),
              ),
          }),
          Show({
            when: () => row().widget === 'lightbox' && props.stores !== undefined,
            children: (imgScope) =>
              ImageViewerPanel(imgScope, {
                data: () => row().imageViewerData ?? null,
                store: props.stores!.imageViewer,
                width,
                height,
                dpr: dprAcc,
                glassMode: glassModeAcc,
                safeTop,
                safeRight,
                safeBottom,
                safeLeft,
                palette,
                reduced: reducedAcc,
                interactions: props.interactions,
                onClose: () => emitUiIntent({ kind: 'back' }),
              }),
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
    height(h);
    coarse(touch);
    const nextRows = rows?.length ? rows : empty;
    list(nextRows);

    // Sync isolated sheet slice so drawer state never overwrites the backing Space page's projection/scroll.
    if (props.stores !== undefined) {
      const activeRow =
        nextRows.find((r) => r.phase === 'current' || r.phase === 'enter') ?? nextRows[0];
      if (activeRow?.widget === 'relations' && activeRow.spaceData) {
        props.stores.space.syncRelationsSheet(activeRow.spaceData);
      } else {
        props.stores.space.syncRelationsSheet(null);
      }
      if (activeRow?.widget === 'lightbox' && activeRow.imageViewerData) {
        props.stores.imageViewer.sync(activeRow.imageViewerData);
      }
    }

    const enterRow = nextRows.find((r) => r.phase === 'enter');
    const leaveRow = nextRows.find((r) => r.phase === 'leave');
    const enterGallery = enterRow?.widget === 'lightbox';
    const leaveGallery = leaveRow?.widget === 'lightbox';
    motion.update(
      {
        hasEnter: enterRow !== undefined,
        enterGallery,
        hasLeave: leaveRow !== undefined,
        leaveGallery,
        viewerAnchored: Boolean(viewerAnchored),
        width: w,
        height: h,
      },
      Boolean(reduced ?? reducedAcc()) || elapsedMs === undefined,
      {
        enter: enterRow && enterRow.widget + '/' + enterRow.id,
        leave: leaveRow && leaveRow.widget + '/' + leaveRow.id,
      },
    );
  }

  return {
    node,
    present,
    slots: () => ({
      enterMatrix: enterMatrix.handle,
      enterOpacity: enterOpacity.handle,
      leaveMatrix: leaveMatrix.handle,
      leaveOpacity: leaveOpacity.handle,
    }),
    sheetMotionMeta: motion.meta,
  };
}
