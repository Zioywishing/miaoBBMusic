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
  engine,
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
  shallowArrayEqual,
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
import type { PluginPanelHitProjection } from '../../contracts/plugins';
import { hostExtensionPanel } from '../../native/extensionPanel';

export interface ExtensionPanelSurfaceProps {
  readonly pluginId: Prop<string>;
  readonly mount: Prop<string>;
  readonly width: Prop<number>;
  readonly height: Prop<number>;
  readonly revision: Prop<number>;
  readonly hits: Accessor<readonly PluginPanelHitProjection[]>;
  readonly interactive: Accessor<boolean>;
  readonly interactions: InteractionRegistry;
  readonly onHit: (hitIndex: number, mount: string, revision: number) => void;
  readonly onSlider: (
    hitIndex: number,
    value: number,
    mount: string,
    paramIndex?: number,
    revision?: number,
    dragContinue?: boolean,
  ) => void;
}

const BOUNDS_EPSILON = 0.01;
const MAX_EXACT_F32_VERSION = 16_000_000;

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
  const mountVal = (): string => {
    const raw = readProp(props.mount);
    return typeof raw === 'string' ? raw : '';
  };
  const widthVal = (): number => Math.max(0, readProp(props.width));
  const heightVal = (): number => Math.max(0, readProp(props.height));
  const revisionVal = (): number => {
    const rev = readProp(props.revision);
    return Number.isFinite(rev) && rev >= 0 ? Math.trunc(rev) : 0;
  };

  const pictureSig = signal<ReactivePictureHandle | null>(null);
  let bindingId: number | null = null;
  let boundPicture: ReactivePictureHandle | null = null;
  let localVersionCounter = 0;

  const bumpLocalVersion = (): void => {
    if (versionSlot.disposed) return;
    let current = 0;
    try {
      const raw = engine().getSlot(versionSlot.handle);
      if (typeof raw === 'number' && Number.isFinite(raw)) {
        current = raw;
      }
    } catch {
      // Ignore if slot read is unavailable in a minimal test environment.
    }
    if (current >= localVersionCounter && current < MAX_EXACT_F32_VERSION) {
      localVersionCounter = Math.floor(current) + 1;
    } else {
      localVersionCounter =
        localVersionCounter >= MAX_EXACT_F32_VERSION ? 1 : localVersionCounter + 1;
      if (Math.abs(localVersionCounter - current) < 0.5) {
        localVersionCounter =
          localVersionCounter >= MAX_EXACT_F32_VERSION ? 1 : localVersionCounter + 1;
      }
    }
    versionSlot.set(localVersionCounter);
  };

  const releaseBinding = (): void => {
    if (bindingId !== null) {
      const id = bindingId;
      // Preserve bindingId on failure so subsequent disposal retries cleanly.
      hostExtensionPanel()?.unbind(id);
      bindingId = null;
    }
  };

  const releasePicture = (): void => {
    if (boundPicture !== null) {
      const pic = boundPicture;
      // Preserve boundPicture on failure so subsequent disposal retries cleanly.
      skia().destroyPicture(pic);
      boundPicture = null;
      pictureSig(null);
    }
  };

  // Phase 1a: unbind host panel BEFORE `removeNode` (Phase 1b) in the normal path.
  scope.onCleanup(() => {
    releaseBinding();
  });

  // Phase 2 (`Reactive`): independent retryable disposer for `bindingId` if Phase 1a unbind threw.
  scope.onResourceDispose(NativeResourcePhase.Reactive, () => {
    releaseBinding();
  });

  // Phase 2 (`Picture`): independent retryable disposer for `boundPicture`, running strictly
  // AFTER `removeNode` (Phase 1b) and strictly BEFORE `destroySlot` (Phase 3) so
  // `PictureInUse` / `SlotInUse` cannot trigger.
  scope.onResourceDispose(NativeResourcePhase.Picture, () => {
    releasePicture();
  });

  const attachPanel: NodeAttachment = (handle: NodeHandle) => {
    const panelApi = hostExtensionPanel();
    const initialPluginId = untrack(pluginIdVal);
    const initialMount = untrack(mountVal);
    const initialRev = untrack(revisionVal);
    if (panelApi !== null) {
      const res = panelApi.bind(
        handle,
        initialPluginId,
        versionSlot.handle,
        initialMount,
        initialRev,
      );
      bindingId = res.id;
      boundPicture = res.picture;
      pictureSig(res.picture);
    }
    bumpLocalVersion();

    return () => {
      if (scope.closing || scope.disposed) return;
      if (boundPicture !== null) {
        const pic = boundPicture;
        boundPicture = null;
        pictureSig(null);
        deferDisposePicture(pic);
      }
      releaseBinding();
    };
  };

  watch(
    scope,
    () => [pluginIdVal(), mountVal(), revisionVal()] as const,
    ([nextPluginId, nextMount, nextRevision]) => {
      if (bindingId !== null) {
        hostExtensionPanel()?.update(bindingId, nextPluginId, nextMount, nextRevision);
      }
      bumpLocalVersion();
    },
    { equals: shallowArrayEqual },
  );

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
        key: (hit) =>
          hit.kind === 'slider'
            ? `slider:${hit.paramIndex ?? hit.hitIndex}`
            : `${hit.kind}:${hit.hitIndex}`,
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
            let dragLease: { readonly mount: string; readonly revision: number } | null = null;
            const emitFromLocalX = (
              localX: number | undefined,
              lease: { readonly mount: string; readonly revision: number },
              dragContinue: boolean,
            ): void => {
              if (localX === undefined || !Number.isFinite(localX)) return;
              if (
                lease.mount.length === 0 ||
                !Number.isSafeInteger(lease.revision) ||
                lease.revision < 0
              ) {
                return;
              }
              const cur = untrack(hit);
              const ratio = computePanelSliderRatio(localX, cur.rect[2]);
              props.onSlider(
                cur.hitIndex,
                ratio,
                lease.mount,
                cur.paramIndex,
                lease.revision,
                dragContinue,
              );
            };
            const readCurrentLease = (): { readonly mount: string; readonly revision: number } => ({
              mount: untrack(mountVal).trim(),
              revision: untrack(() => readProp(props.revision)),
            });

            const sliderInteractive = useInteractive(hitScope, props.interactions, {
              onClick: (_handle, pointer) => {
                emitFromLocalX(pointer?.localPos?.[0], readCurrentLease(), false);
              },
              onDragEvent: (ev) => {
                if (ev.phase === DragPhase.Cancel) {
                  dragLease = null;
                  return;
                }
                if (ev.phase === DragPhase.Down || dragLease === null) {
                  dragLease = readCurrentLease();
                  emitFromLocalX(ev.pointer.localPos?.[0], dragLease, false);
                  return;
                }
                const activeLease = dragLease;
                if (ev.phase === DragPhase.Up) {
                  dragLease = null;
                }
                emitFromLocalX(ev.pointer.localPos?.[0], activeLease, true);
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
              const cur = untrack(hit);
              const curMount = untrack(mountVal).trim();
              const rawRev = untrack(() => readProp(props.revision));
              if (curMount.length === 0 || !Number.isSafeInteger(rawRev) || rawRev < 0) return;
              props.onHit(cur.hitIndex, curMount, rawRev);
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
