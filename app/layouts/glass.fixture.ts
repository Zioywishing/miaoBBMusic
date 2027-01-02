/** Transparent headless viewport for the native raster tests. No application chrome. */
import { engine, SlotKind, taffy } from '@lim/ui-core';
import { LENS_SHINE_SKSL } from './NavigationBar';
import {
  createRuntimeShader,
  createShaderPaint,
  createSlot,
  fixed,
  LimNode,
  mountLimApp,
} from '@lim/signals-runtime';
import { computeGlassSpaceMatrix } from '../native/glass';
import { GlassSurface, type GlassSurfaceMode } from '../components/GlassSurface';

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
  const width = variant === 'circle' ? 64 : 80;
  const height = variant === 'circle' ? 64 : 40;
  const radius = height / 2;
  const scale = mode === 'liquid' ? dpr : 1;
  mountLimApp(
    (scope) => {
      if (variant === 'shine' || variant === 'edge') {
        const effect = createRuntimeShader(scope, LENS_SHINE_SKSL);
        const paint = createShaderPaint(scope, {
          effect: effect.handle,
          uniforms: {
            u_lift: opacity,
            u_lens: [24, 24, 28, 22],
            u_edge: variant === 'edge' ? 1 : 0,
          },
        });
        return LimNode({
          style: fixed({ size: { width: t.Dimension.length(48), height: t.Dimension.length(48) } }),
          visual: fixed({ content: [{ op: 'shape', paint: paint.handle }] }),
        });
      }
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
              ...(variant === 'circle'
                ? { opacitySlot: createSlot(scope, SlotKind.Scalar, opacity).handle }
                : {}),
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
