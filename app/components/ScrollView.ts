/**
 * Native slot-driven scrollable container primitive (`ScrollView`).
 *
 * Allocates a `Slot<Vec2>` owned by `scope`, binds a Rust `ScrollStore` controller via
 * `createScrollController` with `autoBounds: true`, and configures Taffy Flex + `flexShrink: 0`
 * on the inner content node so Taffy measures true full content dimensions without compressing
 * overflowing children into the viewport box.
 */

import { ClipScope, HitMode, SlotKind, taffy } from '@lim/ui-core';
import type { NodeHandle, SlotHandle, TaffyStyle, TaffyStyleFull } from '@lim/ui-core';
import {
  LimNode,
  computed,
  createSlot,
  fixed,
  readProp,
  untrack,
  watch,
} from '@lim/signals-runtime';
import type { Accessor, LimChild, NodeAttachment, Prop, Scope } from '@lim/signals-runtime';
import {
  createScrollController,
  registerDrawerScroll,
  registerPrimaryScroll,
} from '../native/scroll';
import type {
  PullOverscrollConfig,
  ScrollControllerHandle,
  ScrollStateEvent,
} from '../native/scroll';
import { isReactiveAccessor, mergeTaffyStyle, toTaffyDim } from './Flex';

export interface ScrollPullConfig {
  readonly deadzone?: number | undefined;
  readonly triggerDistance?: number | undefined;
  readonly cancelDistance?: number | undefined;
  readonly resistance?: number | undefined;
  readonly maxOffset?: number | undefined;
  readonly progressDistance?: number | undefined;
}

export interface ScrollPullSlots {
  readonly offsetSlot: SlotHandle<'scalar'>;
  readonly progressSlot: SlotHandle<'scalar'>;
  readonly armedSlot: SlotHandle<'scalar'>;
}

export const DEFAULT_PULL_OVERSCROLL = Object.freeze({
  deadzone: 12,
  triggerDistance: 120,
  cancelDistance: 90,
  resistance: 0.45,
  maxOffset: 84,
  progressDistance: 54,
});

const PULL_EDGE_ONLY_THRESHOLD = 1e6;

function isFullPullConfig(
  value: PullOverscrollConfig | ScrollPullConfig | boolean | undefined,
): value is PullOverscrollConfig {
  return (
    typeof value === 'object' &&
    value !== null &&
    'offsetSlot' in value &&
    'progressSlot' in value &&
    'armedSlot' in value
  );
}

export interface ScrollViewProps {
  readonly axes?: 'vertical' | 'horizontal' | undefined;
  readonly width?: Prop<number | '100%' | undefined> | undefined;
  readonly height?: Prop<number | '100%' | undefined> | undefined;
  readonly initialOffset?: readonly [number, number] | undefined;
  readonly scrollSlot?: SlotHandle<'vec2'> | undefined;
  readonly primary?: boolean | undefined;
  readonly drawer?: boolean | undefined;
  readonly pull?: PullOverscrollConfig | ScrollPullConfig | boolean | undefined;
  readonly pullEnabled?: Accessor<boolean> | boolean | undefined;
  readonly onPullRefresh?: (() => void) | undefined;
  readonly onPullStateChange?: ((event: ScrollStateEvent) => void) | undefined;
  readonly onPullSlots?: ((slots: ScrollPullSlots) => void) | undefined;
  readonly onScrollSlot?: ((slot: SlotHandle<'vec2'>) => void) | undefined;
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

  const ownedScrollSlot =
    props.scrollSlot === undefined ? createSlot(scope, SlotKind.Vec2, initialOffset) : null;
  const scrollSlotHandle: SlotHandle<'vec2'> = props.scrollSlot ?? ownedScrollSlot!.handle;
  props.onScrollSlot?.(scrollSlotHandle);

  const hasPull =
    !isHorizontal &&
    props.pull !== false &&
    (props.pull !== undefined ||
      props.pullEnabled !== undefined ||
      props.onPullRefresh !== undefined ||
      props.onPullStateChange !== undefined);

  let resolvedPullConfig: PullOverscrollConfig | undefined;
  if (hasPull) {
    const initialEnabled =
      typeof props.pullEnabled === 'function'
        ? untrack(props.pullEnabled)
        : (props.pullEnabled ?? true);
    if (isFullPullConfig(props.pull)) {
      resolvedPullConfig = {
        ...props.pull,
        enabled: props.pullEnabled !== undefined ? initialEnabled : (props.pull.enabled ?? true),
      };
    } else {
      const custom = typeof props.pull === 'object' && props.pull !== null ? props.pull : undefined;
      const offsetSlot = createSlot(scope, SlotKind.Scalar, 0).handle;
      const progressSlot = createSlot(scope, SlotKind.Scalar, 0).handle;
      const armedSlot = createSlot(scope, SlotKind.Scalar, 0).handle;
      resolvedPullConfig = {
        deadzone: custom?.deadzone ?? DEFAULT_PULL_OVERSCROLL.deadzone,
        triggerDistance: custom?.triggerDistance ?? DEFAULT_PULL_OVERSCROLL.triggerDistance,
        cancelDistance: custom?.cancelDistance ?? DEFAULT_PULL_OVERSCROLL.cancelDistance,
        resistance: custom?.resistance ?? DEFAULT_PULL_OVERSCROLL.resistance,
        maxOffset: custom?.maxOffset ?? DEFAULT_PULL_OVERSCROLL.maxOffset,
        progressDistance: custom?.progressDistance ?? DEFAULT_PULL_OVERSCROLL.progressDistance,
        enabled: initialEnabled,
        offsetSlot,
        progressSlot,
        armedSlot,
      };
    }
    props.onPullSlots?.({
      offsetSlot: resolvedPullConfig.offsetSlot,
      progressSlot: resolvedPullConfig.progressSlot,
      armedSlot: resolvedPullConfig.armedSlot,
    });
  }

  let activeCtrl: ScrollControllerHandle | null = null;
  if (hasPull && typeof props.pullEnabled === 'function') {
    watch(scope, props.pullEnabled, (enabled) => {
      activeCtrl?.setPullEnabled(enabled);
    });
  }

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
    const pullForCreate =
      resolvedPullConfig !== undefined
        ? {
            ...resolvedPullConfig,
            enabled:
              typeof props.pullEnabled === 'function'
                ? untrack(props.pullEnabled)
                : (props.pullEnabled ?? resolvedPullConfig.enabled ?? true),
          }
        : undefined;

    const ctrl = createScrollController(scope, scrollSlotHandle, {
      axes,
      node,
      autoBounds: true,
      overscroll: 'clamp',
      physics: { inertia: { deceleration: 5.0, minVelocity: 10.0 } },
      ...(props.initialOffset !== undefined ? { initialOffset: props.initialOffset } : {}),
      ...(pullForCreate !== undefined ? { pull: pullForCreate } : {}),
    });
    activeCtrl = ctrl;

    const unregisterPrimary =
      props.primary === true && ctrl.id !== null ? registerPrimaryScroll(ctrl.id) : null;
    const unregisterDrawer =
      props.drawer === true && ctrl.id !== null ? registerDrawerScroll(ctrl.id) : null;

    const unsubscribeState =
      props.onScrollStateChange !== undefined
        ? ctrl.subscribe(props.onScrollStateChange, props.scrollEventThreshold)
        : null;

    const unsubscribePull =
      hasPull && (props.onPullRefresh !== undefined || props.onPullStateChange !== undefined)
        ? ctrl.subscribe((event) => {
            props.onPullStateChange?.(event);
            if (event.pullTriggered === true) {
              props.onPullRefresh?.();
            }
          }, props.scrollEventThreshold ?? PULL_EDGE_ONLY_THRESHOLD)
        : null;

    props.onScrollController?.(ctrl);

    return () => {
      if (activeCtrl === ctrl) {
        activeCtrl = null;
      }
      unsubscribePull?.();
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
        scroll: scrollSlotHandle,
        clip: ClipScope.Children,
        hit: HitMode.Auto,
      }),
      attach: attachScroll,
    },
    contentNode,
  );
}
