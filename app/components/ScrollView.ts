/**
 * Native slot-driven scrollable container primitive (`ScrollView`).
 *
 * Allocates a `Slot<Vec2>` owned by `scope`, binds a Rust `ScrollStore` controller via
 * `createScrollController` with `autoBounds: true`, and configures Taffy Flex + `flexShrink: 0`
 * on the inner content node so Taffy measures true full content dimensions without compressing
 * overflowing children into the viewport box.
 */

import { ClipScope, HitMode, SlotKind, taffy } from '@lim/ui-core';
import type { NodeHandle, TaffyStyle, TaffyStyleFull } from '@lim/ui-core';
import { LimNode, computed, createSlot, fixed, readProp } from '@lim/signals-runtime';
import type { LimChild, NodeAttachment, Prop, Scope } from '@lim/signals-runtime';
import {
  createScrollController,
  registerDrawerScroll,
  registerPrimaryScroll,
} from '../native/scroll';
import type { ScrollControllerHandle, ScrollStateEvent } from '../native/scroll';
import { isReactiveAccessor, mergeTaffyStyle, toTaffyDim } from './Flex';

export interface ScrollViewProps {
  readonly axes?: 'vertical' | 'horizontal' | undefined;
  readonly width?: Prop<number | '100%' | undefined> | undefined;
  readonly height?: Prop<number | '100%' | undefined> | undefined;
  readonly initialOffset?: readonly [number, number] | undefined;
  readonly primary?: boolean | undefined;
  readonly drawer?: boolean | undefined;
  readonly onScrollStateChange?: ((event: ScrollStateEvent) => void) | undefined;
  readonly scrollEventThreshold?: number | undefined;
  readonly contentStyle?: Prop<TaffyStyle | undefined> | undefined;
  readonly style?: Prop<TaffyStyle | undefined> | undefined;
  readonly onScrollController?: ((ctrl: ScrollControllerHandle) => void) | undefined;
}

export function ScrollView(
  scope: Scope,
  props: ScrollViewProps = {},
  ...children: LimChild[]
): LimChild {
  const axes = props.axes ?? 'vertical';
  const isHorizontal = axes === 'horizontal';
  const initialOffset: readonly [number, number] = props.initialOffset
    ? [props.initialOffset[0], props.initialOffset[1]]
    : [0, 0];

  const scrollSlot = createSlot(scope, SlotKind.Vec2, initialOffset);

  const buildViewportStyle = (): TaffyStyleFull => {
    const t = taffy();
    const st = t.Style.default();
    const extra = readProp(props.style);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    st.flexDirection = isHorizontal ? t.FlexDirection.Row : t.FlexDirection.Column;
    st.overflow.x = isHorizontal ? t.Overflow.Scroll : t.Overflow.Hidden;
    st.overflow.y = isHorizontal ? t.Overflow.Hidden : t.Overflow.Scroll;

    const w = readProp(props.width);
    if (w !== undefined) {
      st.size.width = toTaffyDim(w);
    } else if (extra?.size?.width === undefined) {
      st.size.width = t.Dimension.percent(1);
    }

    const h = readProp(props.height);
    if (h !== undefined) {
      st.size.height = toTaffyDim(h);
    } else if (!isHorizontal && extra?.minSize?.height === undefined) {
      st.minSize.height = t.Dimension.length(0);
    }

    return st;
  };

  const buildContentStyle = (): TaffyStyleFull => {
    const t = taffy();
    const st = t.Style.default();
    const extra = readProp(props.contentStyle);
    mergeTaffyStyle(st, extra);

    st.display = t.Display.Flex;
    st.flexDirection = isHorizontal ? t.FlexDirection.Row : t.FlexDirection.Column;
    if (extra?.flexShrink === undefined) {
      st.flexShrink = 0;
    }

    if (isHorizontal) {
      if (extra?.alignItems === undefined) {
        st.alignItems = t.AlignItems.FlexStart;
      }
      if (extra?.minSize?.width === undefined) {
        st.minSize.width = t.Dimension.percent(1);
      }
      if (extra?.size?.width === undefined) {
        st.size.width = t.Dimension.auto();
      }
    } else {
      if (extra?.size?.width === undefined) {
        st.size.width = t.Dimension.percent(1);
      }
      if (extra?.size?.height === undefined) {
        st.size.height = t.Dimension.auto();
      }
    }

    return st;
  };

  const attachScroll: NodeAttachment = (node: NodeHandle) => {
    const ctrl = createScrollController(scope, scrollSlot.handle, {
      axes,
      node,
      autoBounds: true,
      overscroll: 'clamp',
      physics: { inertia: { deceleration: 5.0, minVelocity: 10.0 } },
      ...(props.initialOffset !== undefined ? { initialOffset: props.initialOffset } : {}),
    });

    const unregisterPrimary =
      props.primary === true && ctrl.id !== null ? registerPrimaryScroll(ctrl.id) : null;
    const unregisterDrawer =
      props.drawer === true && ctrl.id !== null ? registerDrawerScroll(ctrl.id) : null;
    const unsubscribeState =
      props.onScrollStateChange !== undefined
        ? ctrl.subscribe(props.onScrollStateChange, props.scrollEventThreshold)
        : null;

    props.onScrollController?.(ctrl);

    return () => {
      unsubscribeState?.();
      unregisterDrawer?.();
      unregisterPrimary?.();
      ctrl.destroy();
    };
  };

  const reactiveViewportStyle =
    isReactiveAccessor(props.width) ||
    isReactiveAccessor(props.height) ||
    isReactiveAccessor(props.style);

  const reactiveContentStyle = isReactiveAccessor(props.contentStyle);

  const contentNode = LimNode(
    {
      style: reactiveContentStyle ? computed(buildContentStyle) : fixed(buildContentStyle()),
      visual: fixed({ hit: HitMode.PassThroughSelf }),
    },
    ...children,
  );

  return LimNode(
    {
      style: reactiveViewportStyle ? computed(buildViewportStyle) : fixed(buildViewportStyle()),
      visual: fixed({
        scroll: scrollSlot.handle,
        clip: ClipScope.Children,
        hit: HitMode.Auto,
      }),
      attach: attachScroll,
    },
    contentNode,
  );
}
