import type {
  AnyPictureHandle,
  BackdropFilterBindingSpec,
  Color4fObject,
  Dim,
  DrawOp,
  LayoutRect,
  LimCoreGlobal,
  LP,
  LPA,
  NativePictureCmd,
  NodeHandle,
  PictureHandle,
  Point,
  ReactiveImageFilterHandle,
  ReactivePaintHandle,
  RuntimeEffectHandle,
  ShaderPaintBindingSpec,
  Size,
  SlotHandle,
  SlotKindValue as SlotKind,
  SlotTypes,
  SpatialSnapshot,
  TaffyStyle,
  TaffyStyleFull,
  Track,
  Vec2,
  VisualSpec,
} from '@lim/ui-core';

interface MockNodeRecord {
  id: number;
  handle: NodeHandle;
  viewport: number;
  parent: NodeHandle | null;
  children: NodeHandle[];
  style: TaffyStyle;
  visual: VisualSpec;
  boundSlots: Set<SlotHandle>;
  boundReactives: Set<ReactivePaintHandle | ReactiveImageFilterHandle>;
  boundPictures: Set<PictureHandle>;
}

interface MockSlotRecord<K extends SlotKind = SlotKind> {
  id: number;
  kind: K;
  handle: SlotHandle<K>;
  value: SlotTypes[K];
}

interface MockReactiveRecord {
  id: number;
  kind: 'paint' | 'filter';
  handle: ReactivePaintHandle | ReactiveImageFilterHandle;
  effects: Set<RuntimeEffectHandle>;
  slots: Set<SlotHandle>;
}

export interface InsertBeforeCall {
  readonly parent: NodeHandle;
  readonly child: NodeHandle;
  readonly anchor: NodeHandle | null;
}

export interface MockLimCoreHarness {
  readonly core: LimCoreGlobal;
  readonly trace: string[];
  readonly insertBeforeCalls: InsertBeforeCall[];
  readonly setVisualCalls: Map<NodeHandle, VisualSpec[]>;
  readonly setStyleCalls: Map<NodeHandle, TaffyStyle[]>;
  liveNodeCount(): number;
  liveEffectCount(): number;
  liveReactiveCount(): number;
  livePictureCount(): number;
  getNodeVisual(handle: NodeHandle): VisualSpec | undefined;
  getNodeStyle(handle: NodeHandle): TaffyStyle | undefined;
  getNodeId(handle: NodeHandle): number;
  setOnSetVisualHook(hook: ((handle: NodeHandle, visual: VisualSpec) => void) | null): void;
  setOnSetSlotHook(hook: ((slot: SlotHandle, value: unknown) => void) | null): void;
  setOnBindShaderPaintHook(hook: ((spec: ShaderPaintBindingSpec) => void) | null): void;
  setOnRecordPictureHook(hook: ((cmds: readonly NativePictureCmd[]) => void) | null): void;
  setOnDestroyPictureHook(hook: ((handle: AnyPictureHandle) => void) | null): void;
  setOnDestroyReactiveHook(
    hook: ((handle: ReactivePaintHandle | ReactiveImageFilterHandle) => void) | null,
  ): void;
}

function isObjectRecord(value: unknown): value is Readonly<Record<string, unknown>> {
  return value !== null && typeof value === 'object';
}

function isSlotHandle(value: unknown): value is SlotHandle {
  return isObjectRecord(value) && value['__limBrand'] === 'SlotHandle';
}

function isReactiveHandle(
  value: unknown,
): value is ReactivePaintHandle | ReactiveImageFilterHandle {
  if (!isObjectRecord(value)) return false;
  const brand = value['__limBrand'];
  return brand === 'ReactivePaintHandle' || brand === 'ReactiveImageFilterHandle';
}

function isPictureHandle(value: unknown): value is PictureHandle {
  return isObjectRecord(value) && value['__limBrand'] === 'PictureHandle';
}

function isRuntimeEffectHandle(value: unknown): value is RuntimeEffectHandle {
  return isObjectRecord(value) && value['__limBrand'] === 'RuntimeEffectHandle';
}

function collectFromFilterSpec(
  node: BackdropFilterBindingSpec,
  outEffects: Set<RuntimeEffectHandle>,
  outSlots: Set<SlotHandle>,
): void {
  switch (node.kind) {
    case 'runtimeShader':
      outEffects.add(node.effect);
      if (node.uniforms) {
        for (const val of Object.values(node.uniforms)) {
          if (isSlotHandle(val)) outSlots.add(val);
        }
      }
      if (node.input) collectFromFilterSpec(node.input, outEffects, outSlots);
      return;
    case 'blend':
      outEffects.add(node.blender);
      if (node.uniforms) {
        for (const val of Object.values(node.uniforms)) {
          if (isSlotHandle(val)) outSlots.add(val);
        }
      }
      if (node.background) collectFromFilterSpec(node.background, outEffects, outSlots);
      if (node.foreground) collectFromFilterSpec(node.foreground, outEffects, outSlots);
      return;
    case 'shader':
      outEffects.add(node.effect);
      if (node.uniforms) {
        for (const val of Object.values(node.uniforms)) {
          if (isSlotHandle(val)) outSlots.add(val);
        }
      }
      return;
    case 'matrixTransform':
      if ('matrix' in node && isSlotHandle(node.matrix)) outSlots.add(node.matrix);
      if (node.input) collectFromFilterSpec(node.input, outEffects, outSlots);
      return;
    case 'blur':
    case 'crop':
      if (node.input) collectFromFilterSpec(node.input, outEffects, outSlots);
      return;
  }
}

function collectShapeSlots(shape: unknown, outSlots: Set<SlotHandle>): void {
  if (!isObjectRecord(shape)) return;
  const kind = shape['kind'];
  if (kind === 'SlotRRect') {
    if (isSlotHandle(shape['rect'])) outSlots.add(shape['rect']);
    if (isSlotHandle(shape['radius'])) outSlots.add(shape['radius']);
  } else if (kind === 'SelfRRect') {
    if (isSlotHandle(shape['radius'])) outSlots.add(shape['radius']);
    if (isSlotHandle(shape['rx'])) outSlots.add(shape['rx']);
    if (isSlotHandle(shape['ry'])) outSlots.add(shape['ry']);
    const radii = shape['radii'];
    if (Array.isArray(radii)) {
      for (const item of radii) {
        if (isSlotHandle(item)) outSlots.add(item);
      }
    }
  }
}

function collectVisualRefs(
  visual: VisualSpec,
  outSlots: Set<SlotHandle>,
  outReactives: Set<ReactivePaintHandle | ReactiveImageFilterHandle>,
  outPictures: Set<PictureHandle>,
): void {
  collectShapeSlots(visual.shape, outSlots);
  if (isSlotHandle(visual.transform)) outSlots.add(visual.transform);
  if (isSlotHandle(visual.scroll)) outSlots.add(visual.scroll);
  if (visual.layer) {
    if (isSlotHandle(visual.layer.opacity)) outSlots.add(visual.layer.opacity);
    if (isReactiveHandle(visual.layer.paint)) outReactives.add(visual.layer.paint);
    if (isReactiveHandle(visual.layer.backdrop)) outReactives.add(visual.layer.backdrop);
  }

  const scanOps = (ops?: readonly DrawOp[]): void => {
    if (!ops) return;
    for (const op of ops) {
      if (op.op === 'shape') {
        collectShapeSlots(op.geometry, outSlots);
        if (isReactiveHandle(op.paint)) outReactives.add(op.paint);
      } else if (op.op === 'image') {
        if (isSlotHandle(op.source)) outSlots.add(op.source);
        if (isReactiveHandle(op.paint)) outReactives.add(op.paint);
      } else if (op.op === 'picture') {
        if (isPictureHandle(op.handle)) outPictures.add(op.handle);
        if (isSlotHandle(op.matrix)) outSlots.add(op.matrix);
        if (isReactiveHandle(op.paint)) outReactives.add(op.paint);
      } else if (op.op === 'backdrop') {
        if (isReactiveHandle(op.filter)) outReactives.add(op.filter);
      }
    }
  };

  scanOps(visual.underlay);
  scanOps(visual.content);
  scanOps(visual.overlay);
}

function makeDim(tag: string, value?: number): Dim {
  return Object.freeze(
    value === undefined ? { __limTaffyKind: 'Dim', tag } : { __limTaffyKind: 'Dim', tag, value },
  );
}

function makeLP(tag: string, value: number): LP {
  return Object.freeze({ __limTaffyKind: 'LP', tag, value });
}

function makeLPA(tag: string, value?: number): LPA {
  return Object.freeze(
    value === undefined ? { __limTaffyKind: 'LPA', tag } : { __limTaffyKind: 'LPA', tag, value },
  );
}

function makeTrack(tag: string, value?: number): Track {
  return Object.freeze(
    value === undefined
      ? { __limTaffyKind: 'Track', tag }
      : { __limTaffyKind: 'Track', tag, value },
  );
}

function defaultTaffyStyle(): TaffyStyleFull {
  const autoDim = makeDim('auto');
  const zeroLP = makeLP('length', 0);
  const zeroLPA = makeLPA('length', 0);
  const autoLPA = makeLPA('auto');
  return {
    display: 0,
    boxSizing: 0,
    position: 1,
    direction: 0,
    overflow: { x: 0, y: 0 },
    scrollbarWidth: 0,
    inset: { left: autoLPA, right: autoLPA, top: autoLPA, bottom: autoLPA },
    size: { width: autoDim, height: autoDim },
    minSize: { width: autoDim, height: autoDim },
    maxSize: { width: autoDim, height: autoDim },
    aspectRatio: null,
    margin: { left: zeroLPA, right: zeroLPA, top: zeroLPA, bottom: zeroLPA },
    padding: { left: zeroLP, right: zeroLP, top: zeroLP, bottom: zeroLP },
    border: { left: zeroLP, right: zeroLP, top: zeroLP, bottom: zeroLP },
    alignItems: 0,
    alignSelf: null,
    justifyItems: 0,
    justifySelf: null,
    alignContent: 0,
    justifyContent: 0,
    gap: { width: zeroLP, height: zeroLP },
    flexDirection: 0,
    flexWrap: 0,
    flexBasis: autoDim,
    flexGrow: 0,
    flexShrink: 1,
    gridAutoFlow: 0,
    gridTemplateRows: [],
    gridTemplateColumns: [],
    gridAutoRows: [],
    gridAutoColumns: [],
    gridRow: { start: { kind: 'auto' }, end: { kind: 'auto' } },
    gridColumn: { start: { kind: 'auto' }, end: { kind: 'auto' } },
  };
}

/**
 * Strict mock implementation of `globalThis.__lim_core` enforcing:
 * - `EngineError::SlotInUse` if `destroySlot` runs while ANY live node or `Reactive` holds it.
 * - `SkiaError::ReactiveInUse`, `PictureInUse`, `RuntimeEffectInUse`.
 * - Frozen handles matching non-extensible QuickJS host objects.
 */
export function createStrictMockLimCore(): MockLimCoreHarness {
  let nextNodeId = 1;
  let nextSlotId = 1;
  let nextEffectId = 1;
  let nextReactiveId = 1;
  let nextPictureId = 1;

  const viewports = new Map<
    number,
    { root: NodeHandle; size: Size; dpr: number; round: boolean }
  >();
  const nodes = new Map<NodeHandle, MockNodeRecord>();
  const slots = new Map<SlotHandle, MockSlotRecord>();
  const effects = new Map<
    RuntimeEffectHandle,
    { id: number; kind: 'shader' | 'blender'; sksl: string }
  >();
  const reactives = new Map<ReactivePaintHandle | ReactiveImageFilterHandle, MockReactiveRecord>();
  const pictures = new Map<PictureHandle, { id: number; commands: readonly NativePictureCmd[] }>();

  const trace: string[] = [];
  const insertBeforeCalls: InsertBeforeCall[] = [];
  const setVisualCalls = new Map<NodeHandle, VisualSpec[]>();
  const setStyleCalls = new Map<NodeHandle, TaffyStyle[]>();
  let onSetVisualHook: ((handle: NodeHandle, visual: VisualSpec) => void) | null = null;
  let onSetSlotHook: ((slot: SlotHandle, value: unknown) => void) | null = null;
  let onBindShaderPaintHook: ((spec: ShaderPaintBindingSpec) => void) | null = null;
  let onRecordPictureHook: ((cmds: readonly NativePictureCmd[]) => void) | null = null;
  let onDestroyPictureHook: ((handle: AnyPictureHandle) => void) | null = null;
  let onDestroyReactiveHook:
    | ((handle: ReactivePaintHandle | ReactiveImageFilterHandle) => void)
    | null = null;

  function requireNode(handle: NodeHandle, op: string): MockNodeRecord {
    const rec = nodes.get(handle);
    if (!rec) {
      throw new Error(`EngineError::InvalidNode in ${op}`);
    }
    return rec;
  }

  function makeNodeRecord(
    viewport: number,
    style?: TaffyStyle,
    visual?: VisualSpec,
  ): MockNodeRecord {
    const id = nextNodeId++;
    const handle: NodeHandle = Object.freeze({ __limBrand: 'NodeHandle' as const });
    const rec: MockNodeRecord = {
      id,
      handle,
      viewport,
      parent: null,
      children: [],
      style: style ?? defaultTaffyStyle(),
      visual: visual ?? {},
      boundSlots: new Set(),
      boundReactives: new Set(),
      boundPictures: new Set(),
    };
    if (visual) {
      collectVisualRefs(visual, rec.boundSlots, rec.boundReactives, rec.boundPictures);
    }
    nodes.set(handle, rec);
    return rec;
  }

  function detachFromParent(rec: MockNodeRecord): void {
    if (rec.parent !== null) {
      const parentRec = nodes.get(rec.parent);
      if (parentRec) {
        const idx = parentRec.children.indexOf(rec.handle);
        if (idx !== -1) parentRec.children.splice(idx, 1);
      }
      rec.parent = null;
    }
  }

  function isSlotInUse(slot: SlotHandle): boolean {
    for (const node of nodes.values()) {
      if (node.boundSlots.has(slot)) return true;
      for (const reactive of node.boundReactives) {
        const r = reactives.get(reactive);
        if (r && r.slots.has(slot)) return true;
      }
    }
    for (const r of reactives.values()) {
      if (r.slots.has(slot)) return true;
    }
    return false;
  }

  function isReactiveInUse(handle: ReactivePaintHandle | ReactiveImageFilterHandle): boolean {
    for (const node of nodes.values()) {
      if (node.boundReactives.has(handle)) return true;
    }
    return false;
  }

  function isEffectInUse(handle: RuntimeEffectHandle): boolean {
    for (const r of reactives.values()) {
      if (r.effects.has(handle)) return true;
    }
    return false;
  }

  function isPictureInUse(handle: PictureHandle): boolean {
    for (const node of nodes.values()) {
      if (node.boundPictures.has(handle)) return true;
    }
    return false;
  }

  function removeSubtree(rootRec: MockNodeRecord, removed: NodeHandle[]): void {
    for (const childHandle of [...rootRec.children]) {
      const childRec = nodes.get(childHandle);
      if (childRec) {
        removeSubtree(childRec, removed);
      }
    }
    rootRec.children.length = 0;
    rootRec.boundSlots.clear();
    rootRec.boundReactives.clear();
    rootRec.boundPictures.clear();
    nodes.delete(rootRec.handle);
    removed.push(rootRec.handle);
  }

  const core: LimCoreGlobal = {
    engine: {
      createViewport(id, size, dpr, rootStyle) {
        if (viewports.has(id)) {
          throw new Error(`EngineError::ViewportAlreadyExists(${id})`);
        }
        const rootRec = makeNodeRecord(id, rootStyle);
        viewports.set(id, { root: rootRec.handle, size, dpr, round: true });
        trace.push(`createViewport(${id})->#${rootRec.id}`);
        return rootRec.handle;
      },

      destroyViewport(id) {
        const vp = viewports.get(id);
        if (!vp) throw new Error(`EngineError::InvalidViewport(${id})`);
        const removed: NodeHandle[] = [];
        const rootRec = nodes.get(vp.root);
        if (rootRec) removeSubtree(rootRec, removed);
        viewports.delete(id);
        return removed;
      },

      viewportRoot(id) {
        const vp = viewports.get(id);
        if (!vp) throw new Error(`EngineError::InvalidViewport(${id})`);
        return vp.root;
      },

      setViewportRoot(id, root) {
        const vp = viewports.get(id);
        if (!vp) throw new Error(`EngineError::InvalidViewport(${id})`);
        requireNode(root, 'setViewportRoot');
        const removed: NodeHandle[] = [];
        const oldRoot = nodes.get(vp.root);
        if (oldRoot && oldRoot.handle !== root) removeSubtree(oldRoot, removed);
        vp.root = root;
        return removed;
      },

      setViewportSize(id, size, dpr) {
        const vp = viewports.get(id);
        if (!vp) throw new Error(`EngineError::InvalidViewport(${id})`);
        vp.size = size;
        vp.dpr = dpr;
      },

      setViewportRoundPixels(id, round) {
        const vp = viewports.get(id);
        if (!vp) throw new Error(`EngineError::InvalidViewport(${id})`);
        vp.round = round;
      },

      viewportStats(id) {
        if (!viewports.has(id)) throw new Error(`EngineError::InvalidViewport(${id})`);
        return { totalLayoutPasses: 0, totalPlanCompiles: 0 };
      },

      createNode(viewport, style, visual) {
        if (!viewports.has(viewport)) {
          throw new Error(`EngineError::InvalidViewport(${viewport})`);
        }
        const rec = makeNodeRecord(viewport, style, visual);
        trace.push(`createNode(vp=${viewport})->#${rec.id}`);
        return rec.handle;
      },

      appendChild(parent, child) {
        core.engine.insertBefore(parent, child, null);
      },

      insertChild(parent, index, child) {
        const parentRec = requireNode(parent, 'insertChild(parent)');
        const childRec = requireNode(child, 'insertChild(child)');
        if (parentRec.viewport !== childRec.viewport) {
          throw new Error('EngineError::CrossViewportParenting');
        }
        detachFromParent(childRec);
        parentRec.children.splice(index, 0, child);
        childRec.parent = parent;
      },

      insertBefore(parent, child, anchor) {
        const parentRec = requireNode(parent, 'insertBefore(parent)');
        const childRec = requireNode(child, 'insertBefore(child)');
        if (parentRec.viewport !== childRec.viewport) {
          throw new Error('EngineError::CrossViewportParenting');
        }
        if (anchor === child) {
          throw new Error('EngineError::StructuralCycle');
        }
        if (anchor !== null) {
          const anchorRec = requireNode(anchor, 'insertBefore(anchor)');
          if (anchorRec.parent !== parent) {
            throw new Error('EngineError::AnchorNotChild');
          }
        }
        detachFromParent(childRec);
        if (anchor === null) {
          parentRec.children.push(child);
        } else {
          const idx = parentRec.children.indexOf(anchor);
          if (idx === -1) throw new Error('EngineError::AnchorNotChild');
          parentRec.children.splice(idx, 0, child);
        }
        childRec.parent = parent;
        insertBeforeCalls.push({ parent, child, anchor });
        const anchorLabel = anchor !== null ? `#${nodes.get(anchor)!.id}` : 'null';
        trace.push(`insertBefore(#${parentRec.id}, #${childRec.id}, ${anchorLabel})`);
      },

      detachNode(node) {
        const rec = requireNode(node, 'detachNode');
        detachFromParent(rec);
      },

      removeNode(node) {
        const rec = requireNode(node, 'removeNode');
        detachFromParent(rec);
        const removed: NodeHandle[] = [];
        removeSubtree(rec, removed);
        trace.push(`removeNode(#${rec.id})[count=${removed.length}]`);
        return removed;
      },

      parent(node) {
        return requireNode(node, 'parent').parent;
      },

      children(node) {
        return [...requireNode(node, 'children').children];
      },

      containsNode(node) {
        return nodes.has(node);
      },

      nodeKey(node) {
        const rec = nodes.get(node);
        return rec ? `${rec.id}:0` : '0:0';
      },

      sameNode(a, b) {
        return a === b;
      },

      nodeViewport(node) {
        return requireNode(node, 'nodeViewport').viewport;
      },

      moveSubtreeToViewport(node, targetViewport) {
        const rec = requireNode(node, 'moveSubtreeToViewport');
        if (!viewports.has(targetViewport)) {
          throw new Error(`EngineError::InvalidViewport(${targetViewport})`);
        }
        rec.viewport = targetViewport;
      },

      resourceStats() {
        let reactivePaints = 0;
        let reactiveFilters = 0;
        for (const r of reactives.values()) {
          if (r.kind === 'paint') reactivePaints++;
          else reactiveFilters++;
        }
        return {
          slots: slots.size,
          jsSlots: slots.size,
          runtimeEffects: effects.size,
          reactivePaints,
          reactiveFilters,
          pictures: pictures.size,
          reactivePictures: 0,
        };
      },

      setStyle(node, style) {
        const rec = requireNode(node, 'setStyle');
        rec.style = style;
        const list = setStyleCalls.get(node) ?? [];
        list.push(style);
        setStyleCalls.set(node, list);
        trace.push(`setStyle(#${rec.id})`);
      },

      setVisual(node, visual) {
        const rec = requireNode(node, 'setVisual');
        if (onSetVisualHook) {
          onSetVisualHook(node, visual);
        }
        const nextSlots = new Set<SlotHandle>();
        const nextReactives = new Set<ReactivePaintHandle | ReactiveImageFilterHandle>();
        const nextPictures = new Set<PictureHandle>();
        collectVisualRefs(visual, nextSlots, nextReactives, nextPictures);

        for (const s of nextSlots) {
          if (!slots.has(s)) throw new Error('EngineError::InvalidSlot');
        }
        for (const r of nextReactives) {
          if (!reactives.has(r)) throw new Error('EngineError::InvalidReactive');
        }
        for (const p of nextPictures) {
          if (!pictures.has(p)) throw new Error('EngineError::InvalidPicture');
        }

        rec.visual = visual;
        rec.boundSlots = nextSlots;
        rec.boundReactives = nextReactives;
        rec.boundPictures = nextPictures;

        const list = setVisualCalls.get(node) ?? [];
        list.push(visual);
        setVisualCalls.set(node, list);
        trace.push(`setVisual(#${rec.id})`);
      },

      layout(node): LayoutRect {
        requireNode(node, 'layout');
        return { x: 0, y: 0, width: 100, height: 100 };
      },

      invalidateNodeLayout(node) {
        requireNode(node, 'invalidateNodeLayout');
      },

      invalidateNodeVisual(node) {
        requireNode(node, 'invalidateNodeVisual');
      },

      createSlot<K extends SlotKind>(kind: K, value: SlotTypes[K]): SlotHandle<K> {
        const id = nextSlotId++;
        const handle: SlotHandle<K> = Object.freeze({
          __limBrand: 'SlotHandle' as const,
          kind,
        });
        slots.set(handle, { id, kind, handle, value });
        trace.push(`createSlot(${kind})->S${id}`);
        return handle;
      },

      getSlot<K extends SlotKind>(slot: SlotHandle<K>): SlotTypes[K] {
        const rec = slots.get(slot);
        if (!rec) throw new Error('EngineError::InvalidSlot');
        return rec.value as SlotTypes[K];
      },

      setSlot<K extends SlotKind>(slot: SlotHandle<K>, value: SlotTypes[K]): boolean {
        const rec = slots.get(slot);
        if (!rec) throw new Error('EngineError::InvalidSlot');
        if (onSetSlotHook) {
          onSetSlotHook(slot, value);
        }
        const changed = !Object.is(rec.value, value);
        rec.value = value;
        trace.push(`setSlot(S${rec.id})`);
        return changed;
      },

      destroySlot<K extends SlotKind>(slot: SlotHandle<K>): void {
        const rec = slots.get(slot);
        if (!rec) throw new Error('EngineError::InvalidSlot');
        if (isSlotInUse(slot)) {
          throw new Error(`EngineError::SlotInUse(S${rec.id})`);
        }
        slots.delete(slot);
        trace.push(`destroySlot(S${rec.id})`);
      },

      slotCount() {
        return slots.size;
      },

      withSpatial<T>(viewport: number, cb: (snapshot: SpatialSnapshot) => T): T {
        if (!viewports.has(viewport)) {
          throw new Error(`EngineError::InvalidViewport(${viewport})`);
        }
        let expired = false;
        const guard = (): void => {
          if (expired) throw new Error('ExpiredScope');
        };
        const snapshot: SpatialSnapshot = {
          viewport() {
            guard();
            return viewport;
          },
          version() {
            guard();
            return 1;
          },
          spatialVersion() {
            guard();
            return 1;
          },
          contains(node) {
            guard();
            return nodes.has(node);
          },
          visualPath(node) {
            guard();
            requireNode(node, 'visualPath');
            return [node];
          },
          visualParent(node) {
            guard();
            return requireNode(node, 'visualParent').parent;
          },
          worldMatrix(node) {
            guard();
            requireNode(node, 'worldMatrix');
            return [1, 0, 0, 0, 1, 0, 0, 0, 1];
          },
          worldRect(node) {
            guard();
            requireNode(node, 'worldRect');
            return { x: 0, y: 0, width: 0, height: 0 };
          },
          mapPoint(
            _from: NodeHandle | null,
            _to: NodeHandle | null,
            pointOrX: number | Point | Vec2,
            yOpt?: number,
          ) {
            guard();
            if (typeof pointOrX === 'number') {
              return [pointOrX, yOpt ?? 0] as const;
            }
            if (Array.isArray(pointOrX)) {
              return [pointOrX[0], pointOrX[1]] as const;
            }
            const pt = pointOrX as Point;
            return [pt.x, pt.y] as const;
          },
          mapRect(_from, _to, rect) {
            guard();
            if (Array.isArray(rect)) {
              const tuple = rect as readonly [number, number, number, number];
              return {
                x: tuple[0],
                y: tuple[1],
                width: tuple[2] - tuple[0],
                height: tuple[3] - tuple[1],
              };
            }
            if ('left' in rect) {
              return {
                x: rect.left,
                y: rect.top,
                width: rect.right - rect.left,
                height: rect.bottom - rect.top,
              };
            }
            const lr = rect as LayoutRect;
            return { x: lr.x, y: lr.y, width: lr.width, height: lr.height };
          },
          hitTestTop() {
            guard();
            return null;
          },
          hitTest() {
            guard();
            return [];
          },
        };
        try {
          return cb(snapshot);
        } finally {
          expired = true;
        }
      },
    },

    taffy: {
      Display: { Block: 0, FlowRoot: 1, Flex: 2, Grid: 3, None: 4 },
      Position: { Static: 0, Relative: 1, Absolute: 2, Fixed: 3, Sticky: 4 },
      BoxSizing: { BorderBox: 0, ContentBox: 1 },
      Direction: { Ltr: 0, Rtl: 1 },
      Overflow: { Visible: 0, Clip: 1, Hidden: 2, Scroll: 3 },
      FlexDirection: { Row: 0, Column: 1, RowReverse: 2, ColumnReverse: 3 },
      FlexWrap: { NoWrap: 0, Wrap: 1, WrapReverse: 2, Balance: 3, BalanceReverse: 4 },
      AlignItems: {
        Normal: 0,
        Start: 1,
        End: 2,
        FlexStart: 3,
        FlexEnd: 4,
        SelfStart: 5,
        SelfEnd: 6,
        Center: 7,
        Baseline: 8,
        Stretch: 9,
      },
      AlignContent: {
        Normal: 0,
        Start: 1,
        End: 2,
        FlexStart: 3,
        FlexEnd: 4,
        Center: 5,
        Stretch: 6,
        SpaceBetween: 7,
        SpaceEvenly: 8,
        SpaceAround: 9,
      },
      JustifyContent: {
        Normal: 0,
        Start: 1,
        End: 2,
        FlexStart: 3,
        FlexEnd: 4,
        Center: 5,
        Stretch: 6,
        SpaceBetween: 7,
        SpaceEvenly: 8,
        SpaceAround: 9,
      },
      GridAutoFlow: { Row: 0, Column: 1, RowDense: 2, ColumnDense: 3 },
      Dimension: {
        length: (v: number) => makeDim('length', v),
        percent: (v: number) => makeDim('percent', v),
        auto: () => makeDim('auto'),
        ZERO: makeDim('length', 0),
        AUTO: makeDim('auto'),
      },
      LengthPercentage: {
        length: (v: number) => makeLP('length', v),
        percent: (v: number) => makeLP('percent', v),
        ZERO: makeLP('length', 0),
      },
      LengthPercentageAuto: {
        length: (v: number) => makeLPA('length', v),
        percent: (v: number) => makeLPA('percent', v),
        auto: () => makeLPA('auto'),
        ZERO: makeLPA('length', 0),
        AUTO: makeLPA('auto'),
      },
      TrackSizing: {
        AutoFill: -1,
        AutoFit: -2,
        length: (v: number) => makeTrack('length', v),
        percent: (v: number) => makeTrack('percent', v),
        fr: (v: number) => makeTrack('fr', v),
        auto: () => makeTrack('auto'),
        minContent: () => makeTrack('minContent'),
        maxContent: () => makeTrack('maxContent'),
        fitContentLength: (v: number) => makeTrack('fitContentLength', v),
        fitContentPercent: (v: number) => makeTrack('fitContentPercent', v),
        minmax: (min: Track, max: Track) =>
          Object.freeze({ __limTaffyKind: 'Track' as const, tag: 'minmax', min, max }),
        repeat: (count: number, tracks: readonly Track[]) =>
          Object.freeze({
            __limTaffyKind: 'Track' as const,
            tag: 'repeat',
            count,
            tracks: [...tracks],
          }),
      },
      GridPlacement: {
        auto: () => ({ kind: 'auto' }),
        line: (v: number) => ({ kind: 'line', value: v }),
        span: (v: number) => ({ kind: 'span', value: v }),
      },
      Style: {
        default: defaultTaffyStyle,
      },
    },

    skia: {
      Color4f(r: number, g: number, b: number, a: number): Color4fObject {
        return { r, g, b, a };
      },
      Matrix: {
        identity: () => [1, 0, 0, 0, 1, 0, 0, 0, 1],
        translate: (dx: number, dy: number) => [1, 0, dx, 0, 1, dy, 0, 0, 1],
        scale: (sx: number, sy: number) => [sx, 0, 0, 0, sy, 0, 0, 0, 1],
        rotate: (_degrees: number, _px?: number, _py?: number) => [1, 0, 0, 0, 1, 0, 0, 0, 1],
      },
      compileRuntimeShader(sksl: string): RuntimeEffectHandle {
        const id = nextEffectId++;
        const handle: RuntimeEffectHandle = Object.freeze({
          __limBrand: 'RuntimeEffectHandle' as const,
        });
        effects.set(handle, { id, kind: 'shader', sksl });
        trace.push(`compileRuntimeShader->E${id}`);
        return handle;
      },
      compileRuntimeBlender(sksl: string): RuntimeEffectHandle {
        const id = nextEffectId++;
        const handle: RuntimeEffectHandle = Object.freeze({
          __limBrand: 'RuntimeEffectHandle' as const,
        });
        effects.set(handle, { id, kind: 'blender', sksl });
        trace.push(`compileRuntimeBlender->E${id}`);
        return handle;
      },
      destroyRuntimeEffect(handle: RuntimeEffectHandle): void {
        const rec = effects.get(handle);
        if (!rec) throw new Error('SkiaError::InvalidRuntimeEffect');
        if (isEffectInUse(handle)) {
          throw new Error(`SkiaError::RuntimeEffectInUse(E${rec.id})`);
        }
        effects.delete(handle);
        trace.push(`destroyRuntimeEffect(E${rec.id})`);
      },
      bindShaderPaint(spec: ShaderPaintBindingSpec): ReactivePaintHandle {
        if (onBindShaderPaintHook) {
          onBindShaderPaintHook(spec);
        }
        if (!effects.has(spec.effect)) {
          throw new Error('SkiaError::InvalidRuntimeEffect');
        }
        const boundSlots = new Set<SlotHandle>();
        const boundEffects = new Set<RuntimeEffectHandle>([spec.effect]);
        if (spec.uniforms) {
          for (const val of Object.values(spec.uniforms)) {
            if (isSlotHandle(val)) {
              if (!slots.has(val)) throw new Error('EngineError::InvalidSlot');
              boundSlots.add(val);
            }
          }
        }
        if (spec.children) {
          for (const val of Object.values(spec.children)) {
            if (isSlotHandle(val)) {
              if (!slots.has(val)) throw new Error('EngineError::InvalidSlot');
              boundSlots.add(val);
            } else if (isRuntimeEffectHandle(val)) {
              boundEffects.add(val);
            }
          }
        }

        const id = nextReactiveId++;
        const handle: ReactivePaintHandle = Object.freeze({
          __limBrand: 'ReactivePaintHandle' as const,
        });
        reactives.set(handle, {
          id,
          kind: 'paint',
          handle,
          effects: boundEffects,
          slots: boundSlots,
        });
        trace.push(`bindShaderPaint->RP${id}`);
        return handle;
      },
      bindBackdropFilter(spec: BackdropFilterBindingSpec): ReactiveImageFilterHandle {
        const boundSlots = new Set<SlotHandle>();
        const boundEffects = new Set<RuntimeEffectHandle>();
        collectFromFilterSpec(spec, boundEffects, boundSlots);
        for (const eff of boundEffects) {
          if (!effects.has(eff)) throw new Error('SkiaError::InvalidRuntimeEffect');
        }
        for (const s of boundSlots) {
          if (!slots.has(s)) throw new Error('EngineError::InvalidSlot');
        }
        const id = nextReactiveId++;
        const handle: ReactiveImageFilterHandle = Object.freeze({
          __limBrand: 'ReactiveImageFilterHandle' as const,
        });
        reactives.set(handle, {
          id,
          kind: 'filter',
          handle,
          effects: boundEffects,
          slots: boundSlots,
        });
        trace.push(`bindBackdropFilter->RF${id}`);
        return handle;
      },
      destroyReactive(handle: ReactivePaintHandle | ReactiveImageFilterHandle): void {
        if (onDestroyReactiveHook) {
          onDestroyReactiveHook(handle);
        }
        const rec = reactives.get(handle);
        if (!rec) throw new Error('SkiaError::InvalidReactive');
        if (isReactiveInUse(handle)) {
          throw new Error(`SkiaError::ReactiveInUse(R${rec.id})`);
        }
        reactives.delete(handle);
        trace.push(`destroyReactive(R${rec.id})`);
      },
      recordPicture(commands: readonly NativePictureCmd[]): PictureHandle {
        if (onRecordPictureHook) {
          onRecordPictureHook(commands);
        }
        const id = nextPictureId++;
        const handle: PictureHandle = Object.freeze({ __limBrand: 'PictureHandle' as const });
        pictures.set(handle, { id, commands: [...commands] });
        trace.push(`recordPicture->P${id}`);
        return handle;
      },
      destroyPicture(handle: AnyPictureHandle): void {
        if (onDestroyPictureHook) {
          onDestroyPictureHook(handle);
        }
        const rec = pictures.get(handle as PictureHandle);
        if (!rec) throw new Error('SkiaError::InvalidPicture');
        if (isPictureInUse(handle as PictureHandle)) {
          throw new Error(`SkiaError::PictureInUse(P${rec.id})`);
        }
        pictures.delete(handle as PictureHandle);
        trace.push(`destroyPicture(P${rec.id})`);
      },
    },
  };

  return {
    core,
    trace,
    insertBeforeCalls,
    setVisualCalls,
    setStyleCalls,
    liveNodeCount: () => nodes.size,
    liveEffectCount: () => effects.size,
    liveReactiveCount: () => reactives.size,
    livePictureCount: () => pictures.size,
    getNodeVisual: (h) => nodes.get(h)?.visual,
    getNodeStyle: (h) => nodes.get(h)?.style,
    getNodeId: (h) => requireNode(h, 'getNodeId').id,
    setOnSetVisualHook: (hook) => {
      onSetVisualHook = hook;
    },
    setOnSetSlotHook: (hook) => {
      onSetSlotHook = hook;
    },
    setOnBindShaderPaintHook: (hook) => {
      onBindShaderPaintHook = hook;
    },
    setOnRecordPictureHook: (hook) => {
      onRecordPictureHook = hook;
    },
    setOnDestroyPictureHook: (hook) => {
      onDestroyPictureHook = hook;
    },
    setOnDestroyReactiveHook: (hook) => {
      onDestroyReactiveHook = hook;
    },
  };
}
