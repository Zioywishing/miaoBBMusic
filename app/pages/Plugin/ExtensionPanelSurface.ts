/**
 * Native sandboxed MBX 3 extension panel surface (`ExtensionPanelSurface`).
 *
 * Mounts the clipped `sk::Picture` produced by Rust's isolated author QuickJS sub-VM
 * (`src/extension_panel.rs`) via `globalThis.__lim_extension_panel` and positions declarative
 * click/slider hit overlays inside a `Position.Relative` container.
 *
 * Resource disposal strictly follows `unbind -> removeNode -> destroyPicture -> destroySlot`
 * (`NativeResourcePhase.Picture` before `NativeResourcePhase.Slot`) so `PictureInUse` and
 * `SlotInUse` can never occur.
 */

import {
  ClipScope,
  HitMode,
  NodeShapeKind,
  SlotKind,
  skia,
  taffy,
  type NodeHandle,
  type ReactivePictureHandle,
  type TaffyStyleFull,
  type VisualSpec,
} from '@lim/ui-core';
import {
  For,
  LimNode,
  NativeResourcePhase,
  Show,
  computed,
  createSlot,
  deferDisposePicture,
  fixed,
  readProp,
  signal,
  untrack,
  watch,
  type Accessor,
  type LimChild,
  type NodeAttachment,
  type Prop,
  type Scope,
} from '@lim/signals-runtime';
import {
  A11yRole,
  DragPhase,
  autoBounds,
  makeVisual,
  pictureOp,
  useInteractive,
  type InteractionRegistry,
} from '@lim/signals-widgets';
import type { PluginPanelHitProjection } from '../../contracts/m2';
import { hostExtensionPanel } from '../../native/extensionPanel';

export interface ExtensionPanelSurfaceProps {
  readonly pluginId: Prop<string>;
  readonly width: Prop<number>;
  readonly height: Prop<number>;
  readonly revision: Prop<number>;
  readonly hits: Accessor<readonly PluginPanelHitProjection[]>;
  readonly interactive: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onHit: (hitIndex: number) => void;
  readonly onSlider: (hitIndex: number, value: number) => void;
}

const BOUNDS_EPSILON = 0.01;

function clampUnit(value: number): number {
  if (!Number.isFinite(value) || value <= 0) return 0;
  if (value >= 1) return 1;
  return value;
}

export function isValidPanelHitRect(
  rect: readonly [number, number, number, number],
  surfaceWidth: number,
  surfaceHeight: number,
): boolean {
  const [left, top, width, height] = rect;
  return (
    Number.isFinite(left) &&
    Number.isFinite(top) &&
    Number.isFinite(width) &&
    Number.isFinite(height) &&
    width > 0 &&
    height > 0 &&
    left >= 0 &&
    top >= 0 &&
    left + width <= surfaceWidth + BOUNDS_EPSILON &&
    top + height <= surfaceHeight + BOUNDS_EPSILON
  );
}

export function computePanelSliderRatio(localX: number, rectWidth: number): number {
  if (!Number.isFinite(localX) || !Number.isFinite(rectWidth) || rectWidth <= 0) {
    return 0;
  }
  return clampUnit(localX / rectWidth);
}

export function ExtensionPanelSurface(scope: Scope, props: ExtensionPanelSurfaceProps): LimChild {
  const versionSlot = createSlot(scope, SlotKind.Scalar, 0);

  const pluginIdVal = (): string => readProp(props.pluginId);
  const widthVal = (): number => Math.max(0, readProp(props.width));
  const heightVal = (): number => Math.max(0, readProp(props.height));
  const revisionVal = (): number => {
    const rev = readProp(props.revision);
    return Number.isFinite(rev) ? rev : 0;
  };

  const pictureSig = signal<ReactivePictureHandle | null>(null);
  let bindingId: number | null = null;
  let boundPicture: ReactivePictureHandle | null = null;

  const releaseBinding = (): void => {
    if (bindingId !== null) {
      const id = bindingId;
      bindingId = null;
      hostExtensionPanel()?.unbind(id);
    }
  };

  // Phase 2 (`Picture`): destroy the reactive picture strictly AFTER `removeNode` (Phase 1b)
  // and strictly BEFORE `destroySlot` (Phase 3) so `PictureInUse` / `SlotInUse` cannot trigger.
  scope.onResourceDispose(NativeResourcePhase.Picture, () => {
    if (boundPicture !== null) {
      const pic = boundPicture;
      boundPicture = null;
      skia().destroyPicture(pic);
    }
  });

  scope.onCleanup(() => {
    releaseBinding();
  });

  const attachPanel: NodeAttachment = (handle: NodeHandle) => {
    const panelApi = hostExtensionPanel();
    if (panelApi !== null) {
      const res = panelApi.bind(handle, untrack(pluginIdVal), versionSlot.handle);
      bindingId = res.id;
      boundPicture = res.picture;
      pictureSig(res.picture);
    }
    const initialRev = untrack(revisionVal);
    if (initialRev !== 0 && !versionSlot.disposed) {
      versionSlot.set(initialRev);
    }

    return () => {
      releaseBinding();
      if (boundPicture !== null && !scope.closing && !scope.disposed) {
        const pic = boundPicture;
        boundPicture = null;
        pictureSig(null);
        deferDisposePicture(pic);
      }
    };
  };

  watch(scope, pluginIdVal, (nextPluginId) => {
    if (bindingId === null) return;
    hostExtensionPanel()?.update(bindingId, nextPluginId);
  });

  watch(scope, revisionVal, (nextRevision) => {
    if (versionSlot.disposed) return;
    versionSlot.set(nextRevision);
  });

  const containerStyle = computed<TaffyStyleFull>(() => {
    const t = taffy();
    const st = t.Style.default();
    st.display = t.Display.Flex;
    st.position = t.Position.Relative;
    st.flexShrink = 0;
    st.size.width = t.Dimension.length(widthVal());
    st.size.height = t.Dimension.length(heightVal());
    return st;
  });

  const containerVisual = computed<VisualSpec>(() => {
    const pic = pictureSig();
    return makeVisual({
      shape: { kind: NodeShapeKind.SelfBox },
      clip: ClipScope.ContentAndChildren,
      hit: HitMode.PassThroughSelf,
      ...(pic !== null ? { content: [pictureOp(pic, { bounds: autoBounds() })] } : {}),
    });
  });

  const validHits = computed<readonly PluginPanelHitProjection[]>(() => {
    const w = widthVal();
    const h = heightVal();
    const all = props.hits();
    if (w <= 0 || h <= 0 || all.length === 0) return [];
    const filtered: PluginPanelHitProjection[] = [];
    for (let i = 0; i < all.length; i++) {
      const hit = all[i];
      if (hit !== undefined && isValidPanelHitRect(hit.rect, w, h)) {
        filtered.push(hit);
      }
    }
    return filtered;
  });

  const hitOverlays = Show({
    when: props.interactive,
    children: () =>
      For({
        each: validHits,
        key: (hit) => `${hit.kind}:${hit.hitIndex}`,
        children: (hitScope, hit) => {
          const hitKind = untrack(hit).kind;

          const hitStyle = computed<TaffyStyleFull>(() => {
            const t = taffy();
            const st = t.Style.default();
            const [left, top, width, height] = hit().rect;
            st.position = t.Position.Absolute;
            st.inset.left = t.LengthPercentageAuto.length(left);
            st.inset.top = t.LengthPercentageAuto.length(top);
            st.size.width = t.Dimension.length(width);
            st.size.height = t.Dimension.length(height);
            return st;
          });

          if (hitKind === 'slider') {
            const emitFromLocalX = (localX: number | undefined): void => {
              if (localX === undefined || !Number.isFinite(localX)) return;
              const cur = hit();
              const ratio = computePanelSliderRatio(localX, cur.rect[2]);
              props.onSlider(cur.hitIndex, ratio);
            };

            const sliderInteractive = useInteractive(hitScope, props.interactions, {
              onClick: (_handle, pointer) => {
                emitFromLocalX(pointer?.localPos?.[0]);
              },
              onDragEvent: (ev) => {
                if (ev.phase === DragPhase.Cancel) return;
                emitFromLocalX(ev.pointer.localPos?.[0]);
              },
              dragAxis: 'horizontal',
              trackPress: true,
              trackHover: false,
              a11y: () => {
                const cur = hit();
                return {
                  role: A11yRole.Slider,
                  label: `panel-slider-${cur.hitIndex}`,
                };
              },
            });

            return LimNode({
              style: hitStyle,
              visual: fixed<VisualSpec>({ hit: HitMode.Auto }),
              attach: sliderInteractive.attach,
            });
          }

          const clickInteractive = useInteractive(hitScope, props.interactions, {
            onClick: () => {
              props.onHit(hit().hitIndex);
            },
            trackPress: true,
            trackHover: false,
            pressInScroll: true,
            a11y: () => {
              const cur = hit();
              return {
                role: A11yRole.Button,
                label: `panel-hit-${cur.hitIndex}`,
              };
            },
          });

          return LimNode({
            style: hitStyle,
            visual: fixed<VisualSpec>({ hit: HitMode.Auto }),
            attach: clickInteractive.attach,
          });
        },
      }),
  });

  return LimNode(
    {
      style: containerStyle,
      visual: containerVisual,
      attach: attachPanel,
    },
    hitOverlays,
  );
}
