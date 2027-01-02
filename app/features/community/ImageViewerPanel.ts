/**
 * Shared full-screen lightbox viewer panel (`ImageViewerPanel`) used by both the
 * standalone `Image` route and pure-TS `RouteSheets` gallery overlays.
 *
 * Binds directly to native `GallerySurfaceStore` (`__lim_gallery_surface`) with
 * Scope-managed Slot/Picture disposal (`removeNode -> unbind -> destroyPicture -> destroySlot`)
 * and zero per-frame JS animation.
 */

import { HitMode, SlotKind, engine, skia, taffy } from '@lim/ui-core';
import type { NodeHandle, TaffyStyle, VisualSpec } from '@lim/ui-core';
import {
  LimNode,
  NativeResourcePhase,
  Show,
  computed,
  createRuntimeShader,
  createShaderPaint,
  createSlot,
  fixed,
  shallowArrayEqual,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type LimSlotRef,
  type NodeAttachment,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  envelopeBounds,
  shapeOp,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import {
  Column,
  GlassSurface,
  Row,
  Spacer,
  Icon,
  RetryState,
  Text,
  type GlassSurfaceMode,
  type IconName,
} from '../../components';
import type { ImageViewerProjection } from '../../contracts/imageViewer';
import {
  hostGallerySurface,
  type GallerySurfaceBindSpec,
  type GallerySurfaceSlots,
} from '../../native/gallerySurface';
import { observeWorldRect } from '../../native/layoutMeasure';
import { measureAnchorBox } from '../../native/measureAnchor';
import { createClockController } from '../../native/motion';
import type { AnchorBoxTuple } from '../../native/uiIntents';
import type { ImageViewerStore } from '../../stores/imageViewer';
import {
  HIT_TARGET_MIN,
  RADIUS,
  SPACING,
  TYPOGRAPHY,
  color4f,
  type ThemePalette,
} from '../../theme/tokens';

export interface ImageViewerPanelProps {
  readonly data: Accessor<ImageViewerProjection | null>;
  readonly store: ImageViewerStore;
  readonly width: Accessor<number>;
  readonly height: Accessor<number>;
  readonly dpr?: Accessor<number> | undefined;
  readonly glassMode?: Accessor<GlassSurfaceMode> | undefined;
  readonly safeTop: Accessor<number>;
  readonly safeRight?: Accessor<number> | undefined;
  readonly safeBottom: Accessor<number>;
  readonly safeLeft?: Accessor<number> | undefined;
  readonly palette: Accessor<ThemePalette>;
  readonly reduced: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onClose?: (() => void) | undefined;
}

export interface BoundGallerySurface {
  readonly poseSlot: LimSlotRef<SlotKind.Vec4>;
  readonly alphaSlot: LimSlotRef<SlotKind.Scalar>;
  readonly loadedSlot: LimSlotRef<SlotKind.Scalar>;
  readonly attachCanvas: NodeAttachment;
  readonly attachClip: NodeAttachment;
  readonly attachSlide: (index: 0 | 1 | 2) => NodeAttachment;
}

const LIGHT_INK = '#f2f3f5';
const BACKDROP_HEX = '#08090c';
const PILL_BG_HEX = '#17191f';
const BUTTON_SIZE = HIT_TARGET_MIN;
const TOP_BUTTON_GAP = 8;
const LOADER_SIZE = 32;
const LOADER_STATIC_PHASE = 0.375;
const LOADER_TURNS_PER_SEC = 1 / 0.96;

// Native FrameClock + slot-gated loading spinner: rotates continuously via `u_phase`
// while loading and draws zero pixels the instant `loadedSlot >= 0.5`.
const LOAD_RING_SKSL = `
uniform float u_loaded;
uniform float u_phase;
uniform float u_size;

half4 main(float2 coord) {
    if (u_loaded >= 0.5) {
        return half4(0.0);
    }
    float halfSize = u_size * 0.5;
    float halfStroke = 1.4;
    float edge0 = halfStroke - 0.45;
    float edge1 = halfStroke + 0.45;
    float radius = max(1.0, halfSize - halfStroke - 0.5);
    float2 p = coord - float2(halfSize, halfSize);
    float dist = length(p);
    float ring = 1.0 - smoothstep(edge0, edge1, abs(dist - radius));
    if (ring <= 0.001) {
        return half4(0.0);
    }
    float angle = atan(p.y, p.x);
    float norm = fract(angle / 6.28318530718 - u_phase);
    float arc = 1.0 - smoothstep(0.73, 0.77, norm);
    float a0 = u_phase * 6.28318530718;
    float a1 = a0 + 4.71238898038;
    float2 c0 = float2(cos(a0), sin(a0)) * radius;
    float2 c1 = float2(cos(a1), sin(a1)) * radius;
    float cap0 = 1.0 - smoothstep(edge0, edge1, length(p - c0));
    float cap1 = 1.0 - smoothstep(edge0, edge1, length(p - c1));
    float mask = max(ring * arc, max(cap0, cap1));
    float out_a = clamp(0.82 * mask, 0.0, 1.0);
    return half4(half3(0.95 * out_a), half(out_a));
}
`;

/**
 * Scope-managed binder for native `__lim_gallery_surface`. Allocates all slots
 * inside `scope` and guarantees deterministic disposal ordering:
 * `removeNode -> unbind -> destroyPicture -> destroySlot`.
 */
export function bindGallerySurface(
  scope: Scope,
  specAccessor: Accessor<GallerySurfaceBindSpec | null>,
): BoundGallerySurface {
  const poseSlot = createSlot(scope, SlotKind.Vec4, [1, 0, 0, 0] as const);
  const alphaSlot = createSlot(scope, SlotKind.Scalar, 1);
  const loadedSlot = createSlot(scope, SlotKind.Scalar, 0);
  const cfgSlot = createSlot(scope, SlotKind.Scalar, 0);
  const img0 = createSlot(scope, SlotKind.Image, null);
  const img1 = createSlot(scope, SlotKind.Image, null);
  const img2 = createSlot(scope, SlotKind.Image, null);
  const underlay0 = createSlot(scope, SlotKind.Image, null);
  const underlay1 = createSlot(scope, SlotKind.Image, null);
  const underlay2 = createSlot(scope, SlotKind.Image, null);
  const fade0 = createSlot(scope, SlotKind.Scalar, 1);
  const fade1 = createSlot(scope, SlotKind.Scalar, 1);
  const fade2 = createSlot(scope, SlotKind.Scalar, 1);
  const underlayFade0 = createSlot(scope, SlotKind.Scalar, 1);
  const underlayFade1 = createSlot(scope, SlotKind.Scalar, 1);
  const underlayFade2 = createSlot(scope, SlotKind.Scalar, 1);
  const zeroMatrix = skia().Matrix.scale(0, 0);
  const xform0 = createSlot(scope, SlotKind.Matrix, zeroMatrix);
  const xform1 = createSlot(scope, SlotKind.Matrix, zeroMatrix);
  const xform2 = createSlot(scope, SlotKind.Matrix, zeroMatrix);

  const slots: GallerySurfaceSlots = {
    poseSlot: poseSlot.handle,
    alphaSlot: alphaSlot.handle,
    loadedSlot: loadedSlot.handle,
    cfgSlot: cfgSlot.handle,
    imageSlots: [img0.handle, img1.handle, img2.handle],
    underlaySlots: [underlay0.handle, underlay1.handle, underlay2.handle],
    fadeSlots: [fade0.handle, fade1.handle, fade2.handle],
    underlayFadeSlots: [underlayFade0.handle, underlayFade1.handle, underlayFade2.handle],
    transformSlots: [xform0.handle, xform1.handle, xform2.handle],
  };

  let bindingId: number | null = null;
  let canvasNode: NodeHandle | null = null;
  let clipNode: NodeHandle | null = null;
  const slideNodes: [NodeHandle | null, NodeHandle | null, NodeHandle | null] = [null, null, null];

  const releaseBinding = (): void => {
    if (bindingId !== null) {
      const id = bindingId;
      hostGallerySurface()?.unbind(id);
      bindingId = null;
    }
  };

  const tryBind = (): void => {
    if (
      bindingId !== null ||
      canvasNode === null ||
      clipNode === null ||
      slideNodes[0] === null ||
      slideNodes[1] === null ||
      slideNodes[2] === null
    ) {
      return;
    }
    const api = hostGallerySurface();
    const spec = untrack(specAccessor);
    if (api !== null && spec !== null) {
      const res = api.bind(
        canvasNode,
        [slideNodes[0], slideNodes[1], slideNodes[2]],
        clipNode,
        slots,
        spec,
      );
      bindingId = res.id;
    }
  };

  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    releaseBinding();
  });

  const attachCanvas: NodeAttachment = (node: NodeHandle) => {
    canvasNode = node;
    tryBind();
    return () => {
      canvasNode = null;
      if (!scope.closing && !scope.disposed) {
        releaseBinding();
      }
    };
  };

  const attachClip: NodeAttachment = (node: NodeHandle) => {
    clipNode = node;
    tryBind();
    return () => {
      clipNode = null;
      if (!scope.closing && !scope.disposed) {
        releaseBinding();
      }
    };
  };

  const attachSlide = (index: 0 | 1 | 2): NodeAttachment => {
    return (node: NodeHandle) => {
      slideNodes[index] = node;
      tryBind();
      return () => {
        slideNodes[index] = null;
        if (!scope.closing && !scope.disposed) {
          releaseBinding();
        }
      };
    };
  };

  watch(
    scope,
    () => {
      const spec = specAccessor();
      if (spec === null) return [];
      const slideKey = spec.slides.map((s) => `${s.assetKey}:${s.width}x${s.height}`).join('|');
      return [
        slideKey,
        spec.index,
        spec.stageRect[0],
        spec.stageRect[1],
        spec.stageRect[2],
        spec.stageRect[3],
        spec.reduced,
      ] as const;
    },
    () => {
      if (bindingId === null) return tryBind();
      const spec = untrack(specAccessor);
      if (spec !== null) hostGallerySurface()?.update(bindingId, spec);
    },
    { equals: shallowArrayEqual },
  );

  return {
    poseSlot,
    alphaSlot,
    loadedSlot,
    attachCanvas,
    attachClip,
    attachSlide,
  };
}

function GlassOverlayButton(
  scope: Scope,
  props: {
    readonly icon: IconName;
    readonly label: string;
    readonly dpr: Accessor<number>;
    readonly glassMode: Accessor<GlassSurfaceMode>;
    readonly dark: Accessor<boolean>;
    readonly interactions: InteractionRegistry;
    readonly onClick?: (() => void) | undefined;
    readonly onTrigger?: ((anchor: AnchorBoxTuple) => void) | undefined;
    readonly style?: TaffyStyle | undefined;
  },
): LimChild {
  const t = taffy();
  const origin = signal<readonly [number, number] | undefined>(undefined);
  const measure: NodeAttachment = (node) =>
    observeWorldRect(node, ({ x, y }) => {
      const old = untrack(origin);
      if (old?.[0] !== x || old[1] !== y) origin([x, y]);
    });

  const interactive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      props.onClick?.();
      if (props.onTrigger !== undefined) {
        props.onTrigger(
          measureAnchorBox(handle, pointer, {
            fallbackWidth: BUTTON_SIZE,
            fallbackHeight: BUTTON_SIZE,
          }),
        );
      }
    },
    trackPress: true,
    trackHover: true,
    a11y: {
      role: A11yRole.Button,
      label: props.label,
    },
  });

  return LimNode(
    {
      style: fixed<TaffyStyle>({
        ...props.style,
        display: t.Display.Flex,
        alignItems: t.AlignItems.Center,
        justifyContent: t.JustifyContent.Center,
        flexShrink: 0,
        size: {
          width: t.Dimension.length(BUTTON_SIZE),
          height: t.Dimension.length(BUTTON_SIZE),
        },
        minSize: {
          width: t.Dimension.length(BUTTON_SIZE),
          height: t.Dimension.length(BUTTON_SIZE),
        },
      }),
      visual: () => ({
        hit: HitMode.Auto,
        ...(interactive.pressed() ? { layer: { opacity: 0.72 } } : {}),
      }),
      attach: [interactive.attach, measure],
    },
    GlassSurface(
      scope,
      {
        mode: props.glassMode,
        dpr: props.dpr,
        viewportOrigin: origin,
        dark: props.dark,
        width: fixed(BUTTON_SIZE),
        height: fixed(BUTTON_SIZE),
        radius: fixed(BUTTON_SIZE * 0.5),
        light: fixed(false),
        style: fixed<TaffyStyle>({
          alignItems: t.AlignItems.Center,
          justifyContent: t.JustifyContent.Center,
        }),
      },
      Icon(scope, {
        name: fixed(props.icon),
        size: fixed(20),
        color: fixed(color4f(LIGHT_INK)),
      }),
    ),
  );
}

export function ImageViewerPanel(scope: Scope, props: ImageViewerPanelProps): LimChild {
  const t = taffy();

  const slides = computed(() => props.data()?.slides ?? []);
  const count = computed(() => {
    const d = props.data();
    return d !== null ? Math.max(0, d.count) : 0;
  });
  const activeIndex = computed(() => {
    const c = count();
    if (c === 0) return 0;
    const raw = props.data()?.index ?? 0;
    return Math.max(0, Math.min(c - 1, raw));
  });
  const activeSlide = computed(() => slides()[activeIndex()] ?? null);
  const originalFailed = computed(() => props.data()?.originalFailed === true);
  const isCoarse = computed(() => props.data()?.coarse === true);

  const dprAcc: Accessor<number> = props.dpr ?? (() => 1);
  const glassModeAcc: Accessor<GlassSurfaceMode> = props.glassMode ?? (() => 'liquid');
  const safeLeftAcc: Accessor<number> = props.safeLeft ?? (() => 0);
  const safeRightAcc: Accessor<number> = props.safeRight ?? (() => 0);

  const stageRect = signal<GallerySurfaceBindSpec['stageRect'] | null>(null);
  let viewerRoot: NodeHandle | null = null;
  const measureStage: NodeAttachment = (node) =>
    observeWorldRect(node, (world) => {
      const root = viewerRoot;
      if (!root) return;
      // RouteSheets scales its whole subtree during entry/exit. Native gallery geometry
      // is local to the unscaled canvas, while the glass origins remain world-space.
      const core = engine();
      const local = core.withSpatial(core.nodeViewport(node), (snap) =>
        snap.contains(root)
          ? snap.mapRect(null, root, {
              x: world.x,
              y: world.y,
              width: world.width,
              height: world.height,
            })
          : null,
      );
      if (!local || local.width <= 0 || local.height <= 0) return;
      const next = [local.x, local.y, local.width, local.height] as const;
      const prev = untrack(stageRect);
      if (!prev || next.some((value, i) => Math.abs(value - prev[i]!) > 0.001)) stageRect(next);
    });
  const assets = computed(() =>
    slides().map(({ assetKey, width, height }) => ({ assetKey, width, height })),
  );
  const surface = bindGallerySurface(scope, () => {
    const stage = stageRect();
    return stage === null
      ? null
      : {
          slides: assets(),
          index: activeIndex(),
          stageRect: stage,
          reduced: props.reduced(),
        };
  });

  // Native FrameClock + slot-driven loading spinner (rotates continuously while loading,
  // snaps to static arc under reducedMotion, vanishes natively when `loadedSlot` flips to 1.0).
  const sizeSlot = createSlot(scope, SlotKind.Scalar, LOADER_SIZE);
  const loaderPhaseSlot = createSlot(scope, SlotKind.Scalar, LOADER_STATIC_PHASE);
  const loaderClock = createClockController(scope, loaderPhaseSlot.handle, LOADER_TURNS_PER_SEC);
  const loaderEffect = createRuntimeShader(scope, LOAD_RING_SKSL);
  const loaderPaint = createShaderPaint(scope, {
    effect: loaderEffect.handle,
    uniforms: {
      u_loaded: surface.loadedSlot.handle,
      u_phase: loaderPhaseSlot.handle,
      u_size: sizeSlot.handle,
    },
  });

  const shouldSpinLoader = computed<boolean>(
    () => count() > 0 && !originalFailed() && !props.reduced(),
  );
  const syncLoaderClock = (running: boolean): void => {
    loaderClock.setRunning(running);
    if (!running && !loaderPhaseSlot.disposed) {
      loaderPhaseSlot.set(LOADER_STATIC_PHASE);
    }
  };
  syncLoaderClock(untrack(shouldSpinLoader));
  watch(scope, shouldSpinLoader, syncLoaderClock);

  const showMoreButton = computed<boolean>(() => {
    const d = props.data();
    if (d === null || d.count === 0) return false;
    const cur = activeSlide();
    return cur?.canCopyOriginal === true || d.canCopyPost || d.count > 1;
  });

  const showDesktopArrows = computed<boolean>(() => !isCoarse() && count() > 1);
  const canStepPrev = computed<boolean>(() => showDesktopArrows() && activeIndex() > 0);
  const canStepNext = computed<boolean>(() => showDesktopArrows() && activeIndex() + 1 < count());

  const counterLabel = computed<string>(() => `${activeIndex() + 1} / ${count()}`);
  const buttonProps = {
    dpr: dprAcc,
    glassMode: glassModeAcc,
    dark: () => props.palette().dark,
    interactions: props.interactions,
  };
  const chromeVisual = fixed<VisualSpec>({
    hit: HitMode.PassThroughSelf,
    layer: { opacity: surface.alphaSlot.handle },
  });
  const sidePadding = { left: SPACING.lg, right: SPACING.lg };

  const triggerClose = (): void => {
    if (props.onClose !== undefined) {
      props.onClose();
    } else {
      props.store.close();
    }
  };

  const counterInteractive = useInteractive(scope, props.interactions, {
    onClick: (handle, pointer) => {
      if (!untrack(isCoarse) || untrack(count) <= 1) return;
      props.store.openMoreMenu(
        measureAnchorBox(handle, pointer, {
          fallbackWidth: BUTTON_SIZE,
          fallbackHeight: BUTTON_SIZE,
        }),
      );
    },
    trackPress: true,
    trackHover: false,
    a11y: () =>
      isCoarse() && count() > 1
        ? {
            role: A11yRole.Button,
            label: counterLabel(),
          }
        : {
            role: A11yRole.Label,
            label: counterLabel(),
          },
  });

  const retryInteractive = useInteractive(scope, props.interactions, {
    onClick: () => props.store.retryOriginal(),
    trackPress: true,
    trackHover: true,
    a11y: {
      role: A11yRole.Button,
      label: '原图加载失败 · 重试',
    },
  });

  const fullScreenStyle = computed<TaffyStyle>(() => ({
    position: t.Position.Absolute,
    inset: {
      left: t.LengthPercentageAuto.length(0),
      top: t.LengthPercentageAuto.length(0),
    },
    size: {
      width: t.Dimension.length(Math.max(1, props.width())),
      height: t.Dimension.length(Math.max(1, props.height())),
    },
  }));

  const canvasVisual = fixed<VisualSpec>({
    // Explicitly block pointer & scroll wheel penetration to underlying pages.
    // Never attach `surface.alphaSlot` here so anchored flying images stay 100% opaque
    // while only the dedicated dark backdrop underlay fades in/out (`6d8dfca:src/social_ui.rs:4931-4963`).
    hit: HitMode.SelfOnly,
  });

  const backdropVisual = fixed<VisualSpec>({
    hit: HitMode.IgnoreSubtree,
    layer: { opacity: surface.alphaSlot.handle },
    content: [
      {
        op: 'shape',
        paint: { color: color4f(BACKDROP_HEX, 0.92), antiAlias: true },
      },
    ],
  });

  const overlayRootA11y = useInteractive(scope, props.interactions, {
    a11y: {
      role: A11yRole.Dialog,
      modal: true,
      label: '图片查看器',
    },
  });

  const bannerFailure = computed(() => {
    const f = props.store.loadFailure();
    return f !== null ? { ...f, phase: 'refresh' as const } : null;
  });

  return LimNode(
    {
      style: fullScreenStyle,
      visual: fixed({ hit: HitMode.PassThroughSelf }),
      attach: overlayRootA11y.attach,
      onMountNode: (node) => {
        viewerRoot = node;
      },
      onUnmountNode: () => {
        viewerRoot = null;
      },
    },
    // 1. Full-screen dark canvas + native DrawOp::Image slide nodes (zero PictureRecorder re-recording)
    LimNode(
      {
        style: fullScreenStyle,
        visual: canvasVisual,
        attach: surface.attachCanvas,
      },
      // Dedicated dark backdrop underlay node carrying `surface.alphaSlot` opacity
      LimNode({
        style: fullScreenStyle,
        visual: backdropVisual,
      }),
      // Painter order: prev (0), next (2), then clipped curr (1) on top.
      LimNode({
        style: fullScreenStyle,
        attach: surface.attachSlide(0),
      }),
      LimNode({
        style: fullScreenStyle,
        attach: surface.attachSlide(2),
      }),
      LimNode(
        {
          style: fullScreenStyle,
          attach: surface.attachClip,
        },
        LimNode({
          style: fullScreenStyle,
          attach: surface.attachSlide(1),
        }),
      ),
    ),
    Column(
      scope,
      {
        width: '100%',
        height: '100%',
        align: 'stretch',
        gap: 8,
        visual: chromeVisual,
        padding: () => ({
          top: Math.max(14, props.safeTop()),
          bottom: Math.max(16, props.safeBottom()),
          left: Math.max(0, safeLeftAcc()),
          right: Math.max(0, safeRightAcc()),
        }),
      },
      Row(
        scope,
        {
          height: BUTTON_SIZE,
          shrink: 0,
          align: 'center',
          padding: sidePadding,
          gap: TOP_BUTTON_GAP,
        },
        Show({
          when: () => count() > 1,
          children: (counterScope) =>
            Row(
              counterScope,
              {
                align: 'center',
                justify: 'center',
                height: BUTTON_SIZE,
                minWidth: BUTTON_SIZE,
                shrink: 1,
                padding: { left: 13, right: 13 },
                attach: counterInteractive.attach,
                visual: () => ({
                  hit: isCoarse() ? HitMode.Auto : HitMode.IgnoreSubtree,
                  ...(isCoarse() && counterInteractive.pressed()
                    ? { layer: { opacity: 0.72 } }
                    : {}),
                }),
              },
              Text(counterScope, {
                text: counterLabel,
                fontSize: 13,
                fontWeight: 400,
                color: fixed(color4f(LIGHT_INK)),
                maxLines: 1,
                ellipsis: true,
                a11yHidden: true,
              }),
            ),
        }),
        Spacer({ grow: 1 }),
        Show({
          when: showMoreButton,
          children: (moreScope) =>
            GlassOverlayButton(moreScope, {
              ...buttonProps,
              icon: 'more',
              label: '更多',
              onTrigger: (anchor) => props.store.openMoreMenu(anchor),
            }),
        }),
        GlassOverlayButton(scope, {
          ...buttonProps,
          icon: 'close',
          label: '关闭',
          onClick: triggerClose,
        }),
      ),
      Row(
        scope,
        {
          grow: 1,
          minHeight: 1,
          align: 'center',
          justify: 'between',
          padding: sidePadding,
          attach: measureStage,
          style: fixed({ position: t.Position.Relative, flexBasis: t.Dimension.length(0) }),
        },
        // Matching side slots keep the center stable when one arrow is absent.
        Row(
          scope,
          { width: BUTTON_SIZE, shrink: 0 },
          Show({
            when: canStepPrev,
            children: (s) =>
              GlassOverlayButton(s, {
                ...buttonProps,
                icon: 'chevron-left',
                label: '上一张',
                onClick: () => props.store.step(-1),
              }),
          }),
        ),
        Row(
          scope,
          {
            grow: 1,
            minWidth: 0,
            align: 'center',
            justify: 'center',
            visual: fixed({ hit: HitMode.IgnoreSubtree }),
          },
          Show({
            when: () => count() === 0,
            children: (s) =>
              Text(s, {
                text: '图片不可用',
                fontSize: TYPOGRAPHY.label,
                color: fixed(color4f(LIGHT_INK, 0.85)),
              }),
            fallback: () =>
              Show({
                when: () => !originalFailed(),
                children: () =>
                  LimNode({
                    style: fixed<TaffyStyle>({
                      flexShrink: 0,
                      size: {
                        width: t.Dimension.length(LOADER_SIZE),
                        height: t.Dimension.length(LOADER_SIZE),
                      },
                    }),
                    visual: fixed<VisualSpec>({
                      hit: HitMode.IgnoreSubtree,
                      content: [
                        shapeOp(loaderPaint.handle, {
                          bounds: envelopeBounds([0, 0, LOADER_SIZE, LOADER_SIZE]),
                        }),
                      ],
                    }),
                  }),
              }),
          }),
        ),
        Row(
          scope,
          { width: BUTTON_SIZE, shrink: 0 },
          Show({
            when: canStepNext,
            children: (s) =>
              GlassOverlayButton(s, {
                ...buttonProps,
                icon: 'chevron',
                label: '下一张',
                onClick: () => props.store.step(1),
              }),
          }),
        ),
        Column(
          scope,
          {
            align: 'center',
            gap: SPACING.sm,
            style: fixed({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(SPACING.lg),
                right: t.LengthPercentageAuto.length(SPACING.lg),
                bottom: t.LengthPercentageAuto.length(0),
              },
            }),
          },
          Show({
            when: bannerFailure,
            children: (bannerScope) =>
              RetryState(bannerScope, {
                failure: bannerFailure,
                onRetry: () => props.store.retry(untrack(props.store.loadFailure)?.phase),
                width: () =>
                  Math.min(420, Math.max(1, (stageRect()?.[2] ?? props.width()) - SPACING.lg * 2)),
                palette: props.palette,
                interactions: props.interactions,
                reduced: props.reduced,
              }),
          }),
          Show({
            when: originalFailed,
            children: (retryScope) =>
              LimNode(
                {
                  style: fixed<TaffyStyle>({
                    display: t.Display.Flex,
                    flexDirection: t.FlexDirection.Row,
                    alignItems: t.AlignItems.Center,
                    justifyContent: t.JustifyContent.Center,
                    minSize: {
                      width: t.Dimension.length(162),
                      height: t.Dimension.length(HIT_TARGET_MIN),
                    },
                    padding: {
                      left: t.LengthPercentage.length(12),
                      right: t.LengthPercentage.length(12),
                    },
                  }),
                  visual: () => ({
                    hit: HitMode.Auto,
                    ...(retryInteractive.pressed() ? { layer: { opacity: 0.72 } } : {}),
                  }),
                  attach: retryInteractive.attach,
                },
                Text(retryScope, {
                  text: fixed('原图加载失败 · 重试'),
                  fontSize: fixed(TYPOGRAPHY.label),
                  fontWeight: fixed(400),
                  color: fixed(color4f(LIGHT_INK)),
                  align: fixed('center'),
                  maxLines: fixed(1),
                }),
              ),
          }),
          Show({
            when: () => {
              const cap = activeSlide()?.caption.trim() ?? '';
              return cap.length > 0 ? cap : null;
            },
            children: (capScope, capAcc) =>
              Column(
                capScope,
                {
                  align: 'center',
                  padding: { left: 12, right: 12, top: 6, bottom: 6 },
                  visual: fixed({
                    shape: { kind: 'SelfRRect', radius: RADIUS.thumb },
                    hit: HitMode.IgnoreSubtree,
                    underlay: [
                      {
                        op: 'shape',
                        paint: { color: color4f(PILL_BG_HEX, 0.72), antiAlias: true },
                      },
                    ],
                  }),
                },
                Text(capScope, {
                  text: capAcc,
                  fontSize: fixed(TYPOGRAPHY.caption),
                  align: fixed('center'),
                  maxLines: fixed(2),
                  color: fixed(color4f(LIGHT_INK)),
                }),
              ),
          }),
        ),
      ),
    ),
  );
}
