/** Transparent headless viewport for the native raster tests. No application chrome. */
import {
  engine,
  skia,
  SlotKind,
  taffy,
  type SlotHandle,
  type ReactivePaintHandle,
  type NodeHandle,
} from '@lim/ui-core';
import { NavigationBar } from './NavigationBar';
import { createChromeStore } from '../stores/chrome';
import { createAppInteractions } from '../native/interactions';
import { flushAll, createSlot, fixed, LimNode, mountLimApp } from '@lim/signals-runtime';
import { computeGlassSpaceMatrix } from '../native/glass';
import { GlassSurface, type GlassSurfaceMode } from '../components/GlassSurface';

// Keep the real NavigationBar geometry, controller slots and paints. Isolate one
// draw op on transparent pixels so source-over cannot hide a wrong alpha or width.
export function mountLens(root: NodeHandle, dpr: number, variant: 'edge' | 'shine', lift: number) {
  const store = createChromeStore({
    width: 390,
    height: 160,
    dpr,
    safeTop: 0,
    safeBottom: 0,
    safeLeft: 0,
    safeRight: 0,
    dark: false,
    reduced: true,
    gpu: false,
    glassMode: 'tint',
    route: 'home',
    fromRoute: null,
    fullscreen: false,
    unread: 0,
    pageScrollable: true,
    mini: null,
    nowMs: 0,
  });
  const { track, buttons } = store.dock();
  const cx = track.x + track.width / 2,
    cy = track.y + track.height / 2;
  const eng = engine(),
    sk = skia();
  const bind = sk.bindShaderPaint,
    set = eng.setVisual;
  let target: ReactivePaintHandle | undefined;
  let liftSlot: SlotHandle<'scalar'> | undefined;
  let isolated = false;
  sk.bindShaderPaint = (spec) => {
    const paint = bind(spec);
    if (spec.uniforms?.['u_edge'] === (variant === 'edge' ? 1 : 0)) {
      target = paint;
      liftSlot = spec.uniforms['u_lift'] as SlotHandle<'scalar'>;
    }
    return paint;
  };
  eng.setVisual = (node, visual) => {
    const op = visual.content?.find((o) => o.op === 'shape' && target && o.paint === target);
    if (op) isolated = true;
    set(node, op ? { ...visual, content: [op] } : {});
  };
  try {
    const app = mountLimApp(
      (scope) =>
        NavigationBar(scope, { store, interactions: createAppInteractions().registry }).node,
      { viewport: 0, root },
    );
    store.beginNavDrag(0, buttons[0].x + buttons[0].width / 2, cy, store.dock());
    store.moveNavDrag(cx, cy);
    flushAll();
    if (!isolated || !liftSlot) throw new Error('Navigation lens paint missing');
    eng.setSlot(liftSlot, lift);
    set(eng.children(root)[0]!, { transform: sk.Matrix.translate(64 - cx, 64 - cy) });
    return app;
  } finally {
    sk.bindShaderPaint = bind;
    eng.setVisual = set;
  }
}

function mountGlass(
  dpr: number,
  variant: 'circle' | 'static' | 'dynamic' | 'edge' | 'shine',
  opacity: number,
  shadow: boolean,
  dark: boolean,
  light: boolean,
  mode: GlassSurfaceMode,
  marker: boolean,
  bare = false,
) {
  const t = taffy();
  const style = t.Style.default();
  style.size.width = style.size.height = t.Dimension.length(128);
  style.display = t.Display.Flex;
  style.alignItems = t.AlignItems.Center;
  style.justifyContent = t.JustifyContent.Center;
  const root = engine().createViewport(0, { width: 128, height: 128 }, dpr, style);
  if (variant === 'edge' || variant === 'shine') {
    mountLens(root, dpr, variant, opacity);
    return;
  }
  const width = variant === 'circle' ? 64 : 80;
  const height = variant === 'circle' ? 64 : 40;
  const radius = height / 2;
  const scale = mode === 'liquid' ? dpr : 1;
  mountLimApp(
    (scope) => {
      const dynamic =
        variant === 'static'
          ? undefined
          : {
              translationSlot: createSlot(
                scope,
                SlotKind.Matrix,
                computeGlassSpaceMatrix(0, 0, scale),
              ).handle,
              shapeRectSlot: createSlot(scope, SlotKind.Vec4, [0, 0, width * scale, height * scale])
                .handle,
              radiusSlot: createSlot(scope, SlotKind.Scalar, radius * scale).handle,
              rimPlacement: variant === 'circle' ? ('centered' as const) : ('inset' as const),
              uniformOwner: 'self' as const,
              groupOpacitySlot:
                variant === 'circle' ? createSlot(scope, SlotKind.Scalar, opacity).handle : null,
              envelopeWidth: fixed(width),
              envelopeHeight: fixed(height),
              rimWidthDp: bare ? 0 : variant === 'circle' ? 2 : 1,
            };
      const child = marker
        ? LimNode({
            style: fixed({
              position: t.Position.Absolute,
              inset: {
                left: t.LengthPercentageAuto.length(width / 2 - 2),
                top: t.LengthPercentageAuto.length(height - 4),
              },
              size: { width: t.Dimension.length(4), height: t.Dimension.length(12) },
            }),
            visual: fixed({ content: [{ op: 'shape', paint: { color: [0, 1, 0, 1] } }] }),
          })
        : null;
      return GlassSurface(
        scope,
        {
          width: fixed(width),
          height: fixed(height),
          radius: fixed(radius),
          dpr: fixed(dpr),
          light: fixed(light),
          dark: fixed(dark),
          shadow: fixed(shadow),
          mode: fixed(mode),
          dynamic,
        },
        child,
      );
    },
    { viewport: 0, root },
  );
}
Object.assign(globalThis, { mountGlass });
