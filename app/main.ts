import { engine, taffy, type NodeHandle, type Color4f } from '@lim/ui-core';
import {
  fixed,
  flushAll,
  LimNode,
  mountLimApp,
  signal,
  type Scope,
  type MountedLimApp,
} from '@lim/signals-runtime';
import { InteractionRegistry, LimText, TextAlign } from '@lim/signals-widgets';
import { mark } from './logo';
import { BTN_H, BTN_W, optics } from './optics';

const events = new InteractionRegistry();
const ink: Color4f = [0.98, 0.98, 0.99, 1];
const t = taffy();
const px = t.Dimension.length;
const center = { alignItems: t.AlignItems.Center, justifyContent: t.JustifyContent.Center };
const fill = { width: t.Dimension.percent(1), height: t.Dimension.percent(1) };
let scene: ReturnType<typeof optics>;

function Home(scope: Scope, w: number, h: number, dpr: number, reduced: boolean) {
  const count = signal(0);
  scene = optics(scope, w, h, dpr, reduced);
  return LimNode(
    {
      style: fixed({
        size: fill,
        flexDirection: t.FlexDirection.Column,
        ...center,
      }),
      visual: fixed(scene.background),
    },
    LimNode({
      style: fixed({ size: { width: px(88), height: px(88) } }),
      visual: fixed({
        content: [{ op: 'shape', geometry: mark, paint: { color: ink, antiAlias: true } }],
      }),
    }),
    LimNode(
      {
        style: fixed({
          size: { width: px(280), height: px(44) },
          margin: { top: t.LengthPercentageAuto.length(18) },
          ...center,
        }),
      },
      LimText(scope, {
        text: fixed('Hello, LIM'),
        fontFamily: fixed('Inter'),
        fontSize: fixed(36),
        letterSpacing: fixed(-0.045),
        color: fixed(ink),
        textAlign: fixed(TextAlign.Center),
      }),
    ),
    LimNode(
      {
        style: fixed({
          size: { width: px(BTN_W), height: px(BTN_H) },
          margin: { top: t.LengthPercentageAuto.length(28) },
        }),
      },
      LimNode({
        style: fixed({
          position: t.Position.Absolute,
          size: { width: px(BTN_W), height: px(BTN_H) },
        }),
        visual: fixed(scene.shadowVisual),
      }),
      LimNode(
        {
          style: fixed({
            alignItems: t.AlignItems.Center,
            size: { width: px(BTN_W), height: px(BTN_H) },
          }),
          visual: scene.button,
          attach: (node) =>
            events.registerScoped(node, {
              onPressChange: scene.onPressChange,
              onClick() {
                scene.click();
                count(count() + 1);
              },
            }),
        },
        LimText(scope, {
          text: () => String(count()),
          fontFamily: fixed('Inter'),
          fontSize: fixed(30),
          letterSpacing: fixed(-0.035),
          color: fixed(ink),
          textAlign: fixed(TextAlign.Center),
          nodeStyle: fixed({ size: { width: px(112) } }),
        }),
      ),
    ),
  );
}

let app: MountedLimApp;
Object.assign(globalThis, {
  __app: {
    mount(viewport: number, root: NodeHandle, w: number, h: number, dpr: number, reduced: boolean) {
      engine().setStyle(root, {
        size: { width: t.Dimension.percent(1), height: t.Dimension.percent(1) },
      });
      app = mountLimApp((s) => Home(s, w, h, dpr, reduced), { viewport, root });
      flushAll();
    },
    resize(w: number, h: number, dpr: number) {
      scene.resize(w, h, dpr);
      flushAll();
    },
    pointer(x: number, y: number, pressed: boolean) {
      scene.pointer(x, y, pressed);
    },
    reduceMotion(value: boolean) {
      scene.reduceMotion(value);
    },
    dispatchNodeClick: events.dispatchClick.bind(events),
    dispatchNodePress: events.dispatchPress.bind(events),
    dispatchNodeHover: events.dispatchHover.bind(events),
    dispatchNodeDrag: events.dispatchDrag.bind(events),
    dispatchSelectionGesture: events.dispatchSelectionGesture.bind(events),
    flush: flushAll,
    unmount() {
      app.unmount();
      flushAll();
    },
  },
});
