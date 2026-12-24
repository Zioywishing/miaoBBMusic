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

const events = new InteractionRegistry();
const ink: Color4f = [0.08, 0.082, 0.094, 1];
const t = taffy();
const px = t.Dimension.length;
const center = { alignItems: t.AlignItems.Center, justifyContent: t.JustifyContent.Center };

function Home(scope: Scope) {
  const count = signal(0);
  return LimNode(
    {
      style: fixed({
        size: { width: t.Dimension.percent(1), height: t.Dimension.percent(1) },
        flexDirection: t.FlexDirection.Column,
        ...center,
        gap: { height: t.LengthPercentage.length(18) },
      }),
    },
    LimNode({
      style: fixed({ size: { width: px(88), height: px(88) } }),
      visual: fixed({
        content: [{ op: 'shape', geometry: mark, paint: { color: ink, antiAlias: true } }],
      }),
    }),
    LimText(scope, {
      text: fixed('Hello, LIM'),
      fontFamily: fixed('Inter'),
      fontSize: fixed(32),
      color: fixed(ink),
      textAlign: fixed(TextAlign.Center),
    }),
    LimNode(
      {
        style: fixed({ ...center, size: { width: px(160), height: px(48) } }),
        visual: fixed({
          hit: 'Opaque',
          content: [
            {
              op: 'shape',
              geometry: { kind: 'RRect', rect: [0, 0, 160, 48], radius: 24 },
              paint: { color: ink, antiAlias: true },
            },
          ],
        }),
        attach: (node) => events.registerActionScoped(node, () => count(count() + 1)),
      },
      LimText(scope, {
        text: () => 'Count   ' + count() + '     +',
        fontFamily: fixed('Inter'),
        fontSize: fixed(16),
        color: fixed([1, 1, 1, 1]),
        textAlign: fixed(TextAlign.Center),
      }),
    ),
  );
}

let app: MountedLimApp;
Object.assign(globalThis, {
  __app: {
    mount(viewport: number, root: NodeHandle) {
      engine().setStyle(root, {
        size: { width: t.Dimension.percent(1), height: t.Dimension.percent(1) },
      });
      app = mountLimApp(Home, { viewport, root });
      flushAll();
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
