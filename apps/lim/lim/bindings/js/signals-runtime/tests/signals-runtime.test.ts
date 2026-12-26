import { afterEach, beforeEach, describe, expect, test } from 'bun:test';
import {
  BoundsPolicyKind,
  DrawOpKind,
  FilterNodeKind,
  HitMode,
  LimHandleBrand,
  PictureCmdOp,
  SlotKind,
  engine,
  hexColor4f,
  skia,
  taffy,
} from '@lim/ui-core';
import type {
  DrawOp,
  ImageHandle,
  NativePictureCmd,
  NodeHandle,
  PictureHandle,
  ReactivePaintHandle,
  SlotHandle,
  UniformBinding,
  VisualSpec,
} from '@lim/ui-core';
import {
  For,
  Fragment,
  LimNode,
  LimPortal,
  Match,
  NativeResourcePhase,
  Show,
  Switch,
  batch,
  computed,
  createBackdropFilter,
  createDerivedSlot,
  createPicture,
  createPictureGroup,
  createRuntimeBlender,
  createRuntimeShader,
  createScope,
  createShaderPaint,
  createSlot,
  deferDisposePicture,
  effect,
  fixed,
  flushAll,
  flushDeferredDisposals,
  flushPendingVisuals,
  mountLimApp,
  pendingFailedDisposalCount,
  reactiveAttach,
  readProp,
  readPropOr,
  scopedEffect,
  shallowArrayEqual,
  signal,
  untrack,
  useSharedSlot,
  watch,
} from '../src/index';
import type {
  Accessor,
  LimNodeProps,
  NodeAttachment,
  Prop,
  Scope,
  Signal,
  Static,
} from '../src/index';
import { createStrictMockLimCore } from './mockLimCore';
import type { MockLimCoreHarness } from './mockLimCore';

// Pure type-level assertion helpers (zero `any`, zero TS suppression directives!)
type IsAssignable<From, To> = [From] extends [To] ? true : false;
type Not<B extends boolean> = B extends true ? false : true;
type Assert<T extends true> = T;

enum TestBranchMode {
  A = 'a',
  B = 'b',
  None = 'none',
}

enum TestVariant {
  Surface = 'surface',
  Accent = 'accent',
}

// Compile-time type contract proofs:
type _BareValueRejectedByProp = Assert<Not<IsAssignable<string, Prop<string>>>>;
type _BareVisualRejectedByLimNode = Assert<Not<IsAssignable<VisualSpec, LimNodeProps['visual']>>>;
type _AccessorAcceptedByProp = Assert<IsAssignable<Accessor<string>, Prop<string>>>;
type _SignalAcceptedByProp = Assert<IsAssignable<Signal<string>, Prop<string>>>;
type _StaticAcceptedByProp = Assert<IsAssignable<Static<string>, Prop<string>>>;
type _BareSlotKindRejected = Assert<Not<IsAssignable<'vec4', SlotKind>>>;
type _EnumSlotKindAccepted = Assert<IsAssignable<SlotKind.Vec4, SlotKind>>;
type _EnumSlotHandleAssignableToUniform = Assert<
  IsAssignable<SlotHandle<SlotKind.Vec4>, UniformBinding>
>;
type _EnumSlotHandleAssignableToWire = Assert<
  IsAssignable<SlotHandle<SlotKind.Scalar>, SlotHandle<'scalar'>>
>;

void (0 as unknown as _BareValueRejectedByProp);
void (0 as unknown as _BareVisualRejectedByLimNode);
void (0 as unknown as _AccessorAcceptedByProp);
void (0 as unknown as _SignalAcceptedByProp);
void (0 as unknown as _StaticAcceptedByProp);
void (0 as unknown as _BareSlotKindRejected);
void (0 as unknown as _EnumSlotKindAccepted);
void (0 as unknown as _EnumSlotHandleAssignableToUniform);
void (0 as unknown as _EnumSlotHandleAssignableToWire);

function lastIndexWhere<T>(list: readonly T[], pred: (item: T) => boolean): number {
  for (let i = list.length - 1; i >= 0; i--) {
    const item = list[i];
    if (item !== undefined && pred(item)) {
      return i;
    }
  }
  return -1;
}

let harness: MockLimCoreHarness;
let rootHandle: NodeHandle;

beforeEach(() => {
  harness = createStrictMockLimCore();
  globalThis.__lim_core = harness.core;
  rootHandle = engine().createViewport(0, { width: 1280, height: 800 }, 2);
});

afterEach(() => {
  globalThis.__lim_core = undefined;
});

describe('@lim/signals-runtime v2 reactivity kernel (diamond glitch-freedom, explicit Scope, watch, Prop<T>)', () => {
  test('diamond dependency graph is 100% glitch-free', () => {
    const a = signal(1);
    const b = computed(() => a() * 2);
    const c = computed(() => a() * 10);
    const d = computed(() => b() + c());

    const observed: number[] = [];
    const { scope } = createScope((s) => {
      effect(s, () => {
        observed.push(d());
      });
    });

    expect(observed).toEqual([12]);

    a(2);
    expect(observed).toEqual([12, 24]);

    a(5);
    expect(observed).toEqual([12, 24, 60]);

    scope.dispose();
    a(10);
    expect(observed).toEqual([12, 24, 60]);
  });

  test('batch coalesces multiple signal mutations into one effect evaluation', () => {
    const first = signal('Ada');
    const last = signal('Lovelace');
    const full = computed(() => `${first()} ${last()}`);
    const seen: string[] = [];

    const { scope } = createScope((s) => {
      effect(s, () => {
        seen.push(full());
      });
    });

    expect(seen).toEqual(['Ada Lovelace']);

    batch(() => {
      first('Grace');
      last('Hopper');
    });

    expect(seen).toEqual(['Ada Lovelace', 'Grace Hopper']);
    scope.dispose();
  });

  test('effect body holds a batch frame so inner multi-signal writes never get preempted mid-body by sibling effects', () => {
    const trigger = signal(0);
    const a = signal(1);
    const b = signal(2);
    const trace: string[] = [];

    const { scope } = createScope((s) => {
      effect(s, () => {
        const t = trigger();
        if (t === 0) return;
        trace.push('E1:start');
        a(t * 10);
        trace.push('E1:mid');
        b(t * 100);
        trace.push('E1:end');
      });

      effect(s, () => {
        const t = trigger();
        if (t === 0) return;
        trace.push(`E2:t=${t},a=${a()},b=${b()}`);
      });
    });

    batch(() => {
      trigger(1);
    });

    expect(trace).toEqual(['E1:start', 'E1:mid', 'E1:end', 'E2:t=1,a=10,b=100']);
    scope.dispose();
  });

  test('untrack reads signals without subscribing', () => {
    const tracked = signal(1);
    const ignored = signal(100);
    const seen: number[] = [];

    const { scope } = createScope((s) => {
      effect(s, () => {
        seen.push(tracked() + untrack(() => ignored()));
      });
    });

    expect(seen).toEqual([101]);
    ignored(200);
    expect(seen).toEqual([101]);
    tracked(2);
    expect(seen).toEqual([101, 202]);
    scope.dispose();
  });

  test('watch observes source with untracked callback/equals/cleanup, preserves cleanup on equals hit, and stops before cleanup', () => {
    const count = signal(1);
    const unrelated = signal(10);
    const tick = signal(0);
    const log: string[] = [];

    const { scope } = createScope((s) => {
      const stop = watch(
        s,
        () => [count(), Math.min(0, tick())] as const,
        (next, prev) => {
          log.push(`run:${String(prev?.[0])}->${next[0]}:${unrelated()}`);
          return () => {
            // Reading unrelated inside cleanup MUST NOT subscribe!
            log.push(`cleanup:${next[0]}:${unrelated()}`);
          };
        },
        {
          immediate: true,
          equals: (a, b) => {
            void unrelated();
            return shallowArrayEqual(a, b);
          },
        },
      );
      expect(typeof stop).toBe('function');
    });

    expect(log).toEqual(['run:undefined->1:10']);
    unrelated(20);
    expect(log).toEqual(['run:undefined->1:10']);

    // `tick` changes -> source emits new tuple `[1, 0]` -> equals hit -> MUST NOT clear cleanup!
    tick(1);
    expect(log).toEqual(['run:undefined->1:10']);

    count(2);
    expect(log).toEqual(['run:undefined->1:10', 'cleanup:1:20', 'run:1->2:20']);

    scope.dispose();
    expect(log).toEqual(['run:undefined->1:10', 'cleanup:1:20', 'run:1->2:20', 'cleanup:2:20']);
  });

  test('Prop<T>, fixed(), readProp(), and readPropOr() handle static, reactive, undefined, null, false, 0, and empty string', () => {
    const numSig = signal<number | undefined>(undefined);
    const strProp: Prop<string> = fixed('hello');
    const optNumProp: Prop<number | undefined> | undefined = numSig;
    const nullProp: Prop<string | null | undefined> = fixed(null);
    const zeroProp: Prop<number | undefined> = fixed(0);
    const falseProp: Prop<boolean | undefined> = fixed(false);
    const emptyProp: Prop<string | undefined> = fixed('');
    const variantProp: Prop<TestVariant | undefined> | undefined = fixed(TestVariant.Accent);

    expect(readProp(strProp)).toBe('hello');
    expect(readProp(undefined)).toBeUndefined();
    expect(readProp(optNumProp)).toBeUndefined();
    expect(readPropOr(optNumProp, 40)).toBe(40);
    numSig(12);
    expect(readPropOr(optNumProp, 40)).toBe(12);

    // Fallback triggers ONLY on undefined (preserving null, 0, false, "")
    expect(readPropOr(nullProp, 'fallback')).toBeNull();
    expect(readPropOr(zeroProp, 99)).toBe(0);
    expect(readPropOr(falseProp, true)).toBe(false);
    expect(readPropOr(emptyProp, 'non-empty')).toBe('');

    const resolvedVariant: TestVariant = readPropOr(variantProp, TestVariant.Surface);
    expect(resolvedVariant).toBe(TestVariant.Accent);
  });
});

describe('@lim/signals-runtime v2 P0 lightweight effect isolation, cleanup phasing & first-run throw', () => {
  test('outer effect rerun NEVER stops an inner effect owned by an independent Scope', () => {
    const outerTrigger = signal(0);
    const innerTrigger = signal(10);
    const sharedScope = createScope();
    const outerScope = createScope();
    const innerLog: number[] = [];
    let installed = false;

    effect(outerScope, () => {
      void outerTrigger();
      if (!installed) {
        installed = true;
        effect(sharedScope, () => {
          innerLog.push(innerTrigger());
        });
      }
    });

    expect(innerLog).toEqual([10]);

    // Rerun outer effect: MUST NOT unlink/stop inner effect owned by `sharedScope`!
    outerTrigger(1);
    outerTrigger(2);

    innerTrigger(20);
    expect(innerLog).toEqual([10, 20]);

    // Disposing outerScope MUST NOT stop inner effect owned by `sharedScope`!
    outerScope.dispose();
    innerTrigger(30);
    expect(innerLog).toEqual([10, 20, 30]);

    sharedScope.dispose();
    innerTrigger(40);
    expect(innerLog).toEqual([10, 20, 30]);
  });

  test('returned cleanup runs strictly in Phase 1a (AFTER Phase 0 stops sibling effects) and never re-enters', () => {
    const s = signal(1);
    const log: string[] = [];
    const { scope } = createScope((root) => {
      effect(root, () => {
        const v = s();
        log.push(`e1:${v}`);
        return () => {
          log.push('e1:cleanup');
          // Writing `s` during Phase 1a MUST NOT trigger sibling e2 (already stopped in Phase 0)!
          s(999);
        };
      });
      effect(root, () => {
        log.push(`e2:${s()}`);
      });
    });

    log.length = 0;
    scope.dispose();
    expect(log).toEqual(['e1:cleanup']);
    expect(s()).toBe(999);
  });

  test('first-run throw in effect() and scopedEffect() leaves ZERO orphan subscriptions and cleans partial resources', () => {
    const a = signal(1);
    const scope = createScope();
    let effectRuns = 0;

    expect(() =>
      effect(scope, () => {
        effectRuns++;
        void a();
        throw new Error('InitEffectBoom');
      }),
    ).toThrow('InitEffectBoom');

    expect(effectRuns).toBe(1);
    // Subsequent writes to `a` MUST NOT re-trigger the failed effect!
    a(2);
    a(3);
    expect(effectRuns).toBe(1);

    let scopedRuns = 0;
    expect(() =>
      scopedEffect(scope, (runScope) => {
        scopedRuns++;
        void a();
        createSlot(runScope, SlotKind.Scalar, 1);
        throw new Error('InitScopedEffectBoom');
      }),
    ).toThrow('InitScopedEffectBoom');

    expect(scopedRuns).toBe(1);
    expect(engine().slotCount()).toBe(0);
    a(4);
    expect(scopedRuns).toBe(1);

    scope.dispose();
  });

  test('first-run signal write inside effect flushes visual effects immediately', () => {
    const target = signal(1);
    let nodeHandle: NodeHandle | null = null;

    const app = mountLimApp((_s) => {
      const node = LimNode({
        visual: () => ({ zIndex: target() }),
        onMountNode: (h) => {
          nodeHandle = h;
        },
      });
      return node;
    }, 0);

    expect(harness.getNodeVisual(nodeHandle!)?.zIndex).toBe(1);

    const sideScope = createScope();
    effect(sideScope, () => {
      target(77);
    });
    expect(harness.getNodeVisual(nodeHandle!)?.zIndex).toBe(77);

    sideScope.dispose();
    app.unmount();
  });

  test('P0: watch manual stop() stops subscription BEFORE running userCleanup (writes inside cleanup do not re-trigger)', () => {
    const count = signal(1);
    const log: string[] = [];
    const scope = createScope();

    const stop = watch(
      scope,
      () => count(),
      (next) => {
        log.push(`run:${next}`);
        return () => {
          log.push(`cleanup:${next}`);
          count(99); // MUST NOT re-trigger watch because subscription was stopped first!
        };
      },
      { immediate: true },
    );

    expect(log).toEqual(['run:1']);
    stop();
    expect(log).toEqual(['run:1', 'cleanup:1']);
    expect(count()).toBe(99);
    count(100);
    expect(log).toEqual(['run:1', 'cleanup:1']);
    scope.dispose();
  });

  test('P0: lightweight effect & createDerivedSlot perform 500 reruns with zero child scope accumulation', () => {
    const x = signal(0);
    const scope = createScope();
    const slot = createDerivedSlot(scope, SlotKind.Scalar, () => x() * 2);
    let runs = 0;
    effect(scope, () => {
      void x();
      runs++;
    });

    for (let i = 1; i <= 500; i++) {
      x(i);
    }

    expect(runs).toBe(501);
    expect(slot.get()).toBe(1000);
    // Only the single owned slot exists on `scope` (zero accumulated child runScopes!).
    expect(scope.pendingCount).toBe(1);
    scope.dispose();
    expect(scope.pendingCount).toBe(0);
    expect(engine().slotCount()).toBe(0);
  });
});

describe('@lim/signals-runtime v2 nested Scope deterministic LIFO & failure recovery', () => {
  test('disposes nested scopes and onCleanup callbacks in strict interleaved LIFO order', () => {
    const log: string[] = [];

    const { scope: root } = createScope((s) => {
      s.onCleanup(() => log.push('root-1'));

      createScope(s, (c1) => {
        expect(c1.parent).toBe(s);
        c1.onCleanup(() => log.push('childA-1'));
        createScope(c1, (g) => {
          g.onCleanup(() => log.push('grandchild-1'));
          g.onCleanup(() => log.push('grandchild-2'));
        });
        c1.onCleanup(() => log.push('childA-2'));
      });

      s.onCleanup(() => log.push('root-2'));

      createScope(s, (c2) => {
        c2.onCleanup(() => log.push('childB-1'));
      });

      s.onCleanup(() => log.push('root-3'));
    });

    root.dispose();
    expect(root.disposed).toBe(true);

    expect(log).toEqual([
      'root-3',
      'childB-1',
      'root-2',
      'childA-2',
      'grandchild-2',
      'grandchild-1',
      'childA-1',
      'root-1',
    ]);
  });

  test('disposes partially constructed scope cleanly when setup throws', () => {
    const log: string[] = [];
    expect(() =>
      createScope((s) => {
        const slot = createSlot(s, SlotKind.Scalar, 1);
        s.onCleanup(() => log.push('cleaned'));
        expect(slot.get()).toBe(1);
        throw new Error('boom');
      }),
    ).toThrow('boom');

    expect(log).toEqual(['cleaned']);
    expect(engine().slotCount()).toBe(0);
  });

  test('P0: child scope SlotInUse failure keeps root scope undisposed until root.dispose() retry succeeds', () => {
    const externalNode = engine().createNode(0);
    engine().appendChild(rootHandle, externalNode);

    const root = createScope();
    // Root itself has ZERO native resources; only child owns the slot!
    const child = createScope(root);
    const slot = createSlot(child, SlotKind.Scalar, 0.5);
    engine().setVisual(externalNode, { layer: { opacity: slot.handle } });

    expect(() => root.dispose()).toThrow('SlotInUse');
    expect(root.closing).toBe(true);
    expect(root.disposed).toBe(false);
    expect(root.pendingCount).toBe(1);
    expect(child.disposed).toBe(false);
    expect(engine().slotCount()).toBe(1);

    // Detach external holder and retry via ROOT scope.dispose()!
    engine().removeNode(externalNode);
    root.dispose();
    expect(root.disposed).toBe(true);
    expect(root.pendingCount).toBe(0);
    expect(child.disposed).toBe(true);
    expect(slot.disposed).toBe(true);
    expect(engine().slotCount()).toBe(0);
  });

  test('P0: failed replaced managed handle stays owned by Scope, does not poison flushAll(), and retries cleanly via flushDeferredDisposals() or scope.dispose()', () => {
    const v = signal(1);
    const scope = createScope();
    const shader = createRuntimeShader(scope, 'half4 main(float2 p) { return half4(1); }');
    const paint = createShaderPaint(scope, () => ({
      effect: shader.handle,
      uniforms: { u_v: v() },
    }));

    const firstHandle = paint()!;
    let failFirstDestroy = true;
    harness.setOnDestroyReactiveHook((h) => {
      if (failFirstDestroy && h === firstHandle) {
        throw new Error('InjectedDestroyReactiveFail');
      }
    });

    expect(() => v(2)).toThrow('InjectedDestroyReactiveFail');
    // 2 live resources on `scope` (shader + current paint) + 1 failed retired handle = 3
    expect(scope.pendingCount).toBe(3);
    expect(pendingFailedDisposalCount()).toBe(1);
    expect(harness.liveReactiveCount()).toBe(2);

    // Normal subsequent update + flushAll() MUST NOT be poisoned by historical failure!
    v(3);
    expect(harness.liveReactiveCount()).toBe(2); // handle 2 retired cleanly, handle 1 still pending, handle 3 live!

    // Clear fault and recover explicitly via flushDeferredDisposals()!
    failFirstDestroy = false;
    harness.setOnDestroyReactiveHook(null);
    flushDeferredDisposals();

    expect(scope.pendingCount).toBe(2); // Only the 2 live resources remain on `scope`
    expect(pendingFailedDisposalCount()).toBe(0);
    expect(harness.liveReactiveCount()).toBe(1);

    scope.dispose();
    expect(scope.pendingCount).toBe(0);
    expect(harness.liveReactiveCount()).toBe(0);
    expect(harness.liveEffectCount()).toBe(0);
  });

  test('P0: failed external deferDisposePicture is observable via pendingFailedDisposalCount() and recovers via flushDeferredDisposals()', () => {
    const pic = skia().recordPicture([
      { op: PictureCmdOp.DrawRect, rect: [0, 0, 10, 10], paint: { color: [1, 1, 1, 1] } },
    ]);
    let shouldFail = true;
    harness.setOnDestroyPictureHook(() => {
      if (shouldFail) throw new Error('InjectedExternalPicFail');
    });

    deferDisposePicture(pic);
    expect(() => flushAll()).toThrow('InjectedExternalPicFail');
    expect(pendingFailedDisposalCount()).toBe(1);
    expect(harness.livePictureCount()).toBe(1);

    // Subsequent normal flushAll() does NOT re-throw historical failure
    flushAll();
    expect(pendingFailedDisposalCount()).toBe(1);

    // Explicit recovery via flushDeferredDisposals()
    shouldFail = false;
    harness.setOnDestroyPictureHook(null);
    flushDeferredDisposals();
    expect(pendingFailedDisposalCount()).toBe(0);
    expect(harness.livePictureCount()).toBe(0);
  });
});

describe('@lim/signals-runtime v2 deterministic ordered native resource disposal (ZERO SlotInUse)', () => {
  test('strictly executes removeNode BEFORE destroyReactive/destroyPicture BEFORE destroyRuntimeEffect BEFORE destroySlot across 100 Show cycles', () => {
    const show = signal(true);

    function GlassCard(s: Scope) {
      const scrollSlot = createSlot(s, SlotKind.Vec2, [0, 0]);
      const opacitySlot = createSlot(s, SlotKind.Scalar, 1);
      const uniformSlot = createSlot(s, SlotKind.Vec4, [1, 0.5, 0.2, 1]);
      const shader = createRuntimeShader(s, 'half4 main(float2 p) { return half4(1); }');
      const blender = createRuntimeBlender(s, 'half4 main(half4 s, half4 d) { return s; }');
      const shaderPaint = createShaderPaint(s, {
        effect: shader.handle,
        uniforms: { u_tint: uniformSlot.handle },
      });
      const backdrop = createBackdropFilter(s, {
        kind: FilterNodeKind.Blend,
        blender: blender.handle,
        background: {
          kind: FilterNodeKind.RuntimeShader,
          effect: shader.handle,
          sampleRadius: 12,
          childShaderName: 'u_raw',
          uniforms: { u_params: uniformSlot.handle },
        },
      });
      const picture = createPicture(s, [
        { op: PictureCmdOp.DrawRect, rect: [0, 0, 50, 50], paint: { color: [1, 1, 1, 1] } },
      ]);

      const visualA: VisualSpec = {
        scroll: scrollSlot.handle,
        layer: { opacity: opacitySlot.handle },
        underlay: [
          {
            op: DrawOpKind.Backdrop,
            filter: backdrop.handle,
            bounds: { kind: BoundsPolicyKind.Envelope, rect: [0, 0, 100, 100] },
          },
        ],
        content: [{ op: DrawOpKind.Shape, paint: shaderPaint.handle }],
      };
      const visualB: VisualSpec = {
        scroll: scrollSlot.handle,
        content: [{ op: DrawOpKind.Picture, handle: picture.handle }],
      };

      return Fragment(LimNode({ visual: fixed(visualA) }), LimNode({ visual: fixed(visualB) }));
    }

    const app = mountLimApp(
      () =>
        LimNode(
          {},
          Show({
            when: () => show(),
            children: (s) => GlassCard(s),
          }),
        ),
      0,
    );

    expect(engine().slotCount()).toBe(3);
    expect(harness.liveEffectCount()).toBe(2);
    expect(harness.liveReactiveCount()).toBe(2);
    expect(harness.livePictureCount()).toBe(1);

    harness.trace.length = 0;
    show(false);

    const lastRemoveIdx = lastIndexWhere(harness.trace, (e) => e.startsWith('removeNode('));
    const firstReactiveOrPicIdx = harness.trace.findIndex(
      (e) => e.startsWith('destroyReactive(') || e.startsWith('destroyPicture('),
    );
    const lastReactiveOrPicIdx = lastIndexWhere(
      harness.trace,
      (e) => e.startsWith('destroyReactive(') || e.startsWith('destroyPicture('),
    );
    const firstEffectIdx = harness.trace.findIndex((e) => e.startsWith('destroyRuntimeEffect('));
    const lastEffectIdx = lastIndexWhere(harness.trace, (e) =>
      e.startsWith('destroyRuntimeEffect('),
    );
    const firstSlotIdx = harness.trace.findIndex((e) => e.startsWith('destroySlot('));

    expect(lastRemoveIdx).toBeGreaterThanOrEqual(0);
    expect(firstReactiveOrPicIdx).toBeGreaterThan(lastRemoveIdx);
    expect(firstEffectIdx).toBeGreaterThan(lastReactiveOrPicIdx);
    expect(firstSlotIdx).toBeGreaterThan(lastEffectIdx);

    expect(engine().slotCount()).toBe(0);
    expect(harness.liveEffectCount()).toBe(0);
    expect(harness.liveReactiveCount()).toBe(0);
    expect(harness.livePictureCount()).toBe(0);

    for (let cycle = 0; cycle < 100; cycle++) {
      show(true);
      expect(engine().slotCount()).toBe(3);
      expect(harness.liveEffectCount()).toBe(2);
      expect(harness.liveReactiveCount()).toBe(2);
      expect(harness.livePictureCount()).toBe(1);

      show(false);
      expect(engine().slotCount()).toBe(0);
      expect(harness.liveEffectCount()).toBe(0);
      expect(harness.liveReactiveCount()).toBe(0);
      expect(harness.livePictureCount()).toBe(0);
    }

    app.unmount();
    expect(engine().slotCount()).toBe(0);
    expect(harness.liveNodeCount()).toBe(1);
  });

  test('reactive ShaderPaint recreated inside scopedEffect safely defers old disposal until AFTER setVisual rebinds', () => {
    const variant = signal(1);
    let nodeHandle: NodeHandle | null = null;

    const app = mountLimApp((s) => {
      const shader = createRuntimeShader(s, 'half4 main(float2 p) { return half4(1); }');
      const paintHandle = signal<ReactivePaintHandle | null>(null);

      scopedEffect(s, (runScope) => {
        const v = variant();
        const p = createShaderPaint(runScope, {
          effect: shader.handle,
          uniforms: { u_v: v },
        });
        paintHandle(p.handle);
      });

      return LimNode({
        visual: () => {
          const p = paintHandle();
          return p ? { content: [{ op: DrawOpKind.Shape, paint: p }] } : {};
        },
        onMountNode: (h) => {
          nodeHandle = h;
        },
      });
    }, 0);

    expect(nodeHandle).not.toBeNull();
    expect(harness.liveReactiveCount()).toBe(1);

    batch(() => {
      variant(2);
    });
    expect(harness.liveReactiveCount()).toBe(1);

    variant(3);
    flushPendingVisuals();
    flushDeferredDisposals();
    expect(harness.liveReactiveCount()).toBe(1);

    app.unmount();
    expect(harness.liveReactiveCount()).toBe(0);
    expect(harness.liveEffectCount()).toBe(0);
    expect(engine().slotCount()).toBe(0);
  });

  test('shared slot survives borrower unmount and explicitly throws SlotInUse if owner disposes early', () => {
    const showHero = signal(true);
    const showTarget = signal(true);

    const frame1 = Object.freeze({
      __limBrand: LimHandleBrand.Image,
      frameId: 1,
    }) as unknown as ImageHandle;
    const frame2 = Object.freeze({
      __limBrand: LimHandleBrand.Image,
      frameId: 2,
    }) as unknown as ImageHandle;
    const mediaScope = createScope();
    const sharedVideoSlot = createSlot(mediaScope, SlotKind.Image, frame1);

    function Borrower() {
      const borrowed = useSharedSlot(sharedVideoSlot);
      expect(borrowed.owned).toBe(false);
      return LimNode({
        visual: fixed({ content: [{ op: DrawOpKind.Image, source: borrowed.handle }] }),
      });
    }

    const app = mountLimApp(
      () =>
        LimNode(
          {},
          Show({ when: () => showHero(), children: () => Borrower() }),
          Show({ when: () => showTarget(), children: () => Borrower() }),
        ),
      0,
    );

    expect(engine().slotCount()).toBe(1);
    showHero(false);
    expect(engine().slotCount()).toBe(1);
    expect(sharedVideoSlot.disposed).toBe(false);
    sharedVideoSlot.set(frame2);
    expect(sharedVideoSlot.get()).toEqual(frame2);

    expect(() => mediaScope.dispose()).toThrow('SlotInUse');
    expect(engine().slotCount()).toBe(1);

    showTarget(false);
    mediaScope.dispose();
    expect(mediaScope.disposed).toBe(true);
    expect(engine().slotCount()).toBe(0);
    app.unmount();
  });

  test('createDerivedSlot syncs signal into native Slot with tuple deduplication & zero hot-path overhead', () => {
    const r = signal(0.5);
    const g = signal(0.25);
    let capturedSlot: ReturnType<typeof createDerivedSlot<SlotKind.Vec4>> | null = null;
    let nodeHandle: NodeHandle | null = null;

    const app = mountLimApp((s) => {
      const colorSlot = createDerivedSlot(s, SlotKind.Vec4, () => [r(), g(), 0.1, 1.0] as const);
      capturedSlot = colorSlot;
      const shader = createRuntimeShader(s, 'half4 main(float2 p) { return half4(1); }');
      const paint = createShaderPaint(s, {
        effect: shader.handle,
        uniforms: { u_color: colorSlot.handle },
      });
      return LimNode({
        visual: fixed({ content: [{ op: DrawOpKind.Shape, paint: paint.handle }] }),
        onMountNode: (h) => {
          nodeHandle = h;
        },
      });
    }, 0);

    expect(capturedSlot!.get()).toEqual([0.5, 0.25, 0.1, 1.0]);
    expect(harness.setVisualCalls.get(nodeHandle!)?.length).toBe(1);

    harness.trace.length = 0;
    batch(() => {
      r(0.8);
      g(0.4);
    });
    expect(capturedSlot!.get()).toEqual([0.8, 0.4, 0.1, 1.0]);
    expect(harness.trace.filter((t) => t.startsWith('setSlot(')).length).toBe(1);
    expect(harness.setVisualCalls.get(nodeHandle!)?.length).toBe(1);

    for (let i = 0; i < 1000; i++) {
      capturedSlot!.set([i / 1000, 0.4, 0.1, 1.0]);
    }
    expect(harness.setVisualCalls.get(nodeHandle!)?.length).toBe(1);

    app.unmount();
    expect(engine().slotCount()).toBe(0);
  });
});

describe('@lim/signals-runtime v2 UI layer (LimNode, LimPortal, Show, keyed For, Switch/Match)', () => {
  test('coalesces multiple reactive visual prop updates in batch() into ONE setVisual() call', () => {
    const zIndex = signal(1);
    const hitMode = signal<HitMode>(HitMode.Auto);
    const portalTarget = signal<NodeHandle | null>(rootHandle);
    let nodeHandle: NodeHandle | null = null;

    const app = mountLimApp(
      () =>
        LimPortal({
          visual: () => ({ hit: hitMode() }),
          zIndex: () => zIndex(),
          target: () => portalTarget(),
          onMountNode: (nh) => {
            nodeHandle = nh;
          },
        }),
      0,
    );

    expect(harness.setVisualCalls.get(nodeHandle!)?.length).toBe(1);
    expect(harness.getNodeVisual(nodeHandle!)).toEqual({
      hit: HitMode.Auto,
      zIndex: 1,
      portal: { target: rootHandle, anchor: null },
    });

    batch(() => {
      zIndex(42);
      hitMode(HitMode.PassThroughSelf);
      portalTarget(null);
    });

    expect(harness.setVisualCalls.get(nodeHandle!)?.length).toBe(2);
    expect(harness.getNodeVisual(nodeHandle!)).toEqual({
      hit: HitMode.PassThroughSelf,
      zIndex: 42,
      portal: null,
    });

    app.unmount();
  });

  test('P1: non-keyed Show and Match update value accessor in-place and treat 0 and empty string as truthy', () => {
    const selected = signal<number | false | null>(0);
    const observedShow: number[] = [];
    let showMounts = 0;

    const matched = signal<string | false | null>('');
    const observedMatch: string[] = [];
    let matchMounts = 0;

    const app = mountLimApp(
      () =>
        LimNode(
          {},
          Show({
            when: selected,
            children: (s, val) => {
              showMounts++;
              effect(s, () => {
                observedShow.push(val());
              });
              return LimNode({});
            },
          }),
          Switch({
            children: [
              Match({
                when: matched,
                children: (s, val) => {
                  matchMounts++;
                  effect(s, () => {
                    observedMatch.push(val());
                  });
                  return LimNode({});
                },
              }),
            ],
          }),
        ),
      0,
    );

    expect(showMounts).toBe(1);
    expect(observedShow).toEqual([0]);
    expect(matchMounts).toBe(1);
    expect(observedMatch).toEqual(['']);

    // Same non-keyed branch updates accessor in place without remounting!
    selected(42);
    matched('hello');
    expect(showMounts).toBe(1);
    expect(observedShow).toEqual([0, 42]);
    expect(matchMounts).toBe(1);
    expect(observedMatch).toEqual(['', 'hello']);

    selected(false);
    matched(null);
    selected(7);
    expect(showMounts).toBe(2);
    expect(observedShow).toEqual([0, 42, 7]);

    app.unmount();
  });

  test('keyed For + Show allocate ZERO anchor nodes and preserve exact node identity across reorder & updates', () => {
    const showHeader = signal(true);
    const items = signal<readonly { id: string; label: string }[]>([
      { id: 'A', label: 'alpha' },
      { id: 'B', label: 'beta' },
      { id: 'C', label: 'gamma' },
      { id: 'D', label: 'delta' },
    ]);

    let containerHandle: NodeHandle | null = null;
    const handlesByKey = new Map<string, NodeHandle>();
    const mountCountByKey = new Map<string, number>();
    const latestLabels = new Map<string, string>();

    const app = mountLimApp(
      () =>
        LimNode(
          {
            style: fixed(taffy().Style.default()),
            onMountNode: (nh) => {
              containerHandle = nh;
            },
          },
          Show({
            when: () => showHeader(),
            children: () =>
              LimNode({
                onMountNode: (nh) => handlesByKey.set('header', nh),
              }),
          }),
          For({
            each: () => items(),
            key: (item) => item.id,
            children: (s, item, idx) => {
              const id = untrack(() => item().id);
              mountCountByKey.set(id, (mountCountByKey.get(id) ?? 0) + 1);
              effect(s, () => {
                latestLabels.set(id, `${idx()}:${item().label}`);
              });
              return LimNode({
                visual: fixed({
                  content: [{ op: DrawOpKind.Shape, paint: { color: hexColor4f('#223344') } }],
                }),
                onMountNode: (nh) => handlesByKey.set(id, nh),
              });
            },
          }),
          LimNode({
            onMountNode: (nh) => handlesByKey.set('footer', nh),
          }),
        ),
      0,
    );

    expect(harness.liveNodeCount()).toBe(8);
    expect(engine().children(containerHandle!)).toEqual([
      handlesByKey.get('header')!,
      handlesByKey.get('A')!,
      handlesByKey.get('B')!,
      handlesByKey.get('C')!,
      handlesByKey.get('D')!,
      handlesByKey.get('footer')!,
    ]);

    showHeader(false);
    expect(harness.liveNodeCount()).toBe(7);

    harness.insertBeforeCalls.length = 0;
    items([
      { id: 'D', label: 'delta-2' },
      { id: 'B', label: 'beta-2' },
      { id: 'A', label: 'alpha-2' },
      { id: 'C', label: 'gamma-2' },
    ]);

    expect(harness.liveNodeCount()).toBe(7);
    expect(engine().children(containerHandle!)).toEqual([
      handlesByKey.get('D')!,
      handlesByKey.get('B')!,
      handlesByKey.get('A')!,
      handlesByKey.get('C')!,
      handlesByKey.get('footer')!,
    ]);
    expect(mountCountByKey.get('A')).toBe(1);
    expect(mountCountByKey.get('B')).toBe(1);
    expect(mountCountByKey.get('C')).toBe(1);
    expect(mountCountByKey.get('D')).toBe(1);
    expect(latestLabels.get('D')).toBe('0:delta-2');
    expect(latestLabels.get('C')).toBe('3:gamma-2');

    harness.insertBeforeCalls.length = 0;
    items([
      { id: 'D', label: 'delta-3' },
      { id: 'B', label: 'beta-3' },
      { id: 'A', label: 'alpha-3' },
      { id: 'C', label: 'gamma-3' },
    ]);
    expect(harness.insertBeforeCalls.length).toBe(0);
    expect(latestLabels.get('B')).toBe('1:beta-3');

    showHeader(true);
    expect(harness.liveNodeCount()).toBe(8);
    expect(engine().children(containerHandle!)).toEqual([
      handlesByKey.get('header')!,
      handlesByKey.get('D')!,
      handlesByKey.get('B')!,
      handlesByKey.get('A')!,
      handlesByKey.get('C')!,
      handlesByKey.get('footer')!,
    ]);

    app.unmount();
    expect(harness.liveNodeCount()).toBe(1);
  });

  test('Switch / Match mounts exclusively matched branch and disposes previous branch slots cleanly', () => {
    const mode = signal<TestBranchMode>(TestBranchMode.A);
    const mounted: string[] = [];

    const app = mountLimApp(
      () =>
        LimNode(
          {},
          Switch({
            fallback: (s) => {
              s.onCleanup(() => mounted.push('fallback:unmount'));
              mounted.push('fallback:mount');
              return LimNode({});
            },
            children: [
              Match({
                when: () => (mode() === TestBranchMode.A ? 'branch-A' : false),
                children: (s, label) => {
                  const slot = createSlot(s, SlotKind.Scalar, 1);
                  const lbl = untrack(label);
                  s.onCleanup(() => mounted.push(`${lbl}:unmount`));
                  mounted.push(`${lbl}:mount`);
                  return LimNode({ visual: fixed({ layer: { opacity: slot.handle } }) });
                },
              }),
              Match({
                when: () => (mode() === TestBranchMode.B ? 'branch-B' : false),
                children: (s, label) => {
                  const slot = createSlot(s, SlotKind.Scalar, 2);
                  const lbl = untrack(label);
                  s.onCleanup(() => mounted.push(`${lbl}:unmount`));
                  mounted.push(`${lbl}:mount`);
                  return LimNode({ visual: fixed({ layer: { opacity: slot.handle } }) });
                },
              }),
            ],
          }),
        ),
      0,
    );

    expect(mounted).toEqual(['branch-A:mount']);
    expect(engine().slotCount()).toBe(1);

    mode(TestBranchMode.B);
    expect(mounted).toEqual(['branch-A:mount', 'branch-A:unmount', 'branch-B:mount']);
    expect(engine().slotCount()).toBe(1);

    mode(TestBranchMode.None);
    expect(mounted).toEqual([
      'branch-A:mount',
      'branch-A:unmount',
      'branch-B:mount',
      'branch-B:unmount',
      'fallback:mount',
    ]);
    expect(engine().slotCount()).toBe(0);

    app.unmount();
    expect(mounted).toEqual([
      'branch-A:mount',
      'branch-A:unmount',
      'branch-B:mount',
      'branch-B:unmount',
      'fallback:mount',
      'fallback:unmount',
    ]);
    expect(harness.liveNodeCount()).toBe(1);
  });

  test('explicitly throws on duplicate For keys and propagates SlotInUse on leaked external slot', () => {
    const dupItems = signal<readonly { id: string }[]>([{ id: 'x' }, { id: 'x' }]);
    expect(() =>
      mountLimApp(
        () =>
          LimNode(
            {},
            For({
              each: () => dupItems(),
              key: (i) => i.id,
              children: () => LimNode({}),
            }),
          ),
        0,
      ),
    ).toThrow('Duplicate key "x"');

    const externalNode = engine().createNode(0);
    engine().appendChild(rootHandle, externalNode);
    const showLeaker = signal(true);
    let leakedSlot: ReturnType<typeof createSlot<SlotKind.Scalar>> | null = null;

    const app = mountLimApp(
      () =>
        LimNode(
          {},
          Show({
            when: () => showLeaker(),
            children: (s) => {
              const owned = createSlot(s, SlotKind.Scalar, 1);
              leakedSlot = owned;
              engine().setVisual(externalNode, { layer: { opacity: owned.handle } });
              return LimNode({});
            },
          }),
        ),
      0,
    );

    expect(() => showLeaker(false)).toThrow('SlotInUse');
    expect(leakedSlot!.disposed).toBe(false);
    expect(engine().slotCount()).toBe(1);

    engine().removeNode(externalNode);
    flushDeferredDisposals();
    expect(leakedSlot!.disposed).toBe(true);
    app.unmount();
    expect(engine().slotCount()).toBe(0);
  });
});

describe('@lim/signals-runtime v2 P0/P1 invariants (updateDepth, failure-safe commit, keyed resources, PictureGroup retry, attach)', () => {
  test('LIM-owned updateDepth defers Show branch slot retirement until sibling surviving node unbinds visual', () => {
    const active = signal(true);
    const exposedSlot = signal<SlotHandle<SlotKind.Scalar> | null>(null);

    const app = mountLimApp(() => {
      return LimNode(
        {
          visual: () => {
            const sl = active() ? exposedSlot() : null;
            return sl ? { layer: { opacity: sl } } : {};
          },
        },
        Show({
          when: () => active(),
          children: (s) => {
            const childSlot = createSlot(s, SlotKind.Scalar, 1);
            exposedSlot(childSlot.handle);
            s.onCleanup(() => exposedSlot(null));
            return LimNode({});
          },
        }),
      );
    }, 0);

    expect(engine().slotCount()).toBe(1);

    active(false);
    expect(engine().slotCount()).toBe(0);

    batch(() => {
      active(true);
    });
    expect(engine().slotCount()).toBe(1);

    batch(() => {
      active(false);
    });
    expect(engine().slotCount()).toBe(0);

    app.unmount();
  });

  test('deferred nested Scope retirement preserves strict child-first ordering (zero double-reversal)', () => {
    const order: string[] = [];
    const show = signal(true);

    const app = mountLimApp(
      () =>
        LimNode(
          {},
          Show({
            when: () => show(),
            children: (parentScope) => {
              parentScope.onResourceDispose(NativeResourcePhase.Reactive, () =>
                order.push('parent-reactive-1'),
              );
              parentScope.onResourceDispose(NativeResourcePhase.Reactive, () =>
                order.push('parent-reactive-2'),
              );
              parentScope.onResourceDispose(NativeResourcePhase.Slot, () =>
                order.push('parent-slot'),
              );

              createScope(parentScope, (childScope) => {
                childScope.onResourceDispose(NativeResourcePhase.Reactive, () =>
                  order.push('child-reactive-1'),
                );
                childScope.onResourceDispose(NativeResourcePhase.Reactive, () =>
                  order.push('child-reactive-2'),
                );
                childScope.onResourceDispose(NativeResourcePhase.Slot, () =>
                  order.push('child-slot'),
                );
              });

              return LimNode({});
            },
          }),
        ),
      0,
    );

    batch(() => {
      show(false);
    });

    expect(order).toEqual([
      'child-reactive-2',
      'child-reactive-1',
      'parent-reactive-2',
      'parent-reactive-1',
      'child-slot',
      'parent-slot',
    ]);

    app.unmount();
  });

  test('failure during 2nd of 3 setVisual updates retains remaining dirty nodes AND blocks dependent resource retirement', () => {
    const v = signal(1);
    const handles: NodeHandle[] = [];

    const app = mountLimApp((s) => {
      const shader = createRuntimeShader(s, 'half4 main(float2 p) { return half4(1); }');
      const paint = createShaderPaint(s, () => ({
        effect: shader.handle,
        uniforms: { u_v: v() },
      }));
      return LimNode(
        {},
        LimNode({
          visual: () => ({
            zIndex: v(),
            content: paint() ? [{ op: DrawOpKind.Shape, paint: paint()! }] : [],
          }),
          onMountNode: (h) => handles.push(h),
        }),
        LimNode({
          visual: () => ({ zIndex: v() + 10 }),
          onMountNode: (h) => handles.push(h),
        }),
        LimNode({
          visual: () => ({ zIndex: v() + 20 }),
          onMountNode: (h) => handles.push(h),
        }),
      );
    }, 0);

    expect(harness.liveReactiveCount()).toBe(1);

    let failSecond = true;
    harness.setOnSetVisualHook((h) => {
      if (failSecond && h === handles[1]) {
        throw new Error('InjectedSetVisualFailure');
      }
    });

    expect(() =>
      batch(() => {
        v(2);
      }),
    ).toThrow('InjectedSetVisualFailure');

    expect(harness.liveReactiveCount()).toBe(2);
    expect(harness.getNodeVisual(handles[0]!)?.zIndex).toBe(2);
    expect(harness.getNodeVisual(handles[1]!)?.zIndex).toBe(11);
    expect(harness.getNodeVisual(handles[2]!)?.zIndex).toBe(21);

    failSecond = false;
    harness.setOnSetVisualHook(null);
    flushAll();

    expect(harness.getNodeVisual(handles[1]!)?.zIndex).toBe(12);
    expect(harness.getNodeVisual(handles[2]!)?.zIndex).toBe(22);
    expect(harness.liveReactiveCount()).toBe(1);

    app.unmount();
    expect(harness.liveReactiveCount()).toBe(0);
    expect(harness.liveEffectCount()).toBe(0);
  });

  test('batch() preserves primary user error without masking', () => {
    const s = signal(1);
    expect(() =>
      batch(() => {
        s(2);
        throw new Error('PrimaryBusinessError');
      }),
    ).toThrow('PrimaryBusinessError');
    expect(s()).toBe(2);
  });

  test('createDerivedSlot clones tuple snapshots, retries after failed setSlot, and respects explicit shared scope', () => {
    const sharedScope = createScope();
    const showChild = signal(true);
    const mutableTuple: [number, number] = [1, 2];
    const tick = signal(0);
    let derivedSlot: ReturnType<typeof createDerivedSlot<SlotKind.Vec2>> | null = null;

    const app = mountLimApp(
      () =>
        LimNode(
          {},
          Show({
            when: () => showChild(),
            children: () => {
              derivedSlot = createDerivedSlot(sharedScope, SlotKind.Vec2, () => {
                void tick();
                return mutableTuple;
              });
              return LimNode({});
            },
          }),
        ),
      0,
    );

    expect(derivedSlot!.get()).toEqual([1, 2]);

    mutableTuple[0] = 99;
    tick(1);
    expect(derivedSlot!.get()).toEqual([99, 2]);

    showChild(false);
    expect(derivedSlot!.disposed).toBe(false);

    let shouldFail = true;
    harness.setOnSetSlotHook(() => {
      if (shouldFail) throw new Error('InjectedSetSlotError');
    });
    mutableTuple[1] = 77;
    expect(() => tick(2)).toThrow('InjectedSetSlotError');

    shouldFail = false;
    harness.setOnSetSlotHook(null);
    tick(3);
    expect(derivedSlot!.get()).toEqual([99, 77]);

    sharedScope.dispose();
    expect(derivedSlot!.disposed).toBe(true);
    expect(engine().slotCount()).toBe(0);
    app.unmount();
  });

  test('managed reactive & 2-arg keyed createShaderPaint / createBackdropFilter / createPicture / createPictureGroup preserve handles on error, support null, and retry PictureGroup partial destroy without double-free', () => {
    const active = signal(true);
    const variant = signal(1);
    const unrelated = signal(0);
    let filterBuilds = 0;

    let paintAccessor!: Accessor<ReactivePaintHandle | null>;
    let groupAccessor!: Accessor<Readonly<Partial<Record<'a' | 'b', PictureHandle>>> | null>;

    const app = mountLimApp((s) => {
      const shader = createRuntimeShader(s, 'half4 main(float2 p) { return half4(1); }');

      const paint = createShaderPaint(s, () => {
        if (!active()) return null;
        return { effect: shader.handle, uniforms: { u_v: variant() } };
      });
      paintAccessor = paint;

      // 2-arg explicit keyed builder: receives resolved `[isActive, v]` directly!
      const filter = createBackdropFilter(
        s,
        () => [active(), variant()] as const,
        ([isActive, v]) => {
          void unrelated();
          filterBuilds++;
          if (!isActive) return null;
          return {
            kind: FilterNodeKind.Blur,
            sigmaX: v * 2,
            sigmaY: v * 2,
          };
        },
      );

      const pic = createPicture(s, (): readonly NativePictureCmd[] | null =>
        active()
          ? [
              {
                op: PictureCmdOp.DrawRect,
                rect: [0, 0, variant() * 10, 10],
                paint: { color: [1, 1, 1, 1] },
              },
            ]
          : null,
      );

      // 2-arg keyed createPictureGroup infers both Key and member keys `'a' | 'b'` automatically!
      const group = createPictureGroup(
        s,
        () => [active(), variant()] as const,
        ([isActive, v]) =>
          isActive
            ? {
                a: [
                  {
                    op: PictureCmdOp.DrawRect,
                    rect: [0, 0, v, 10] as const,
                    paint: { color: [1, 0, 0, 1] as const },
                  },
                ],
                b: [
                  {
                    op: PictureCmdOp.DrawRect,
                    rect: [0, 0, v + 1, 10] as const,
                    paint: { color: [0, 1, 0, 1] as const },
                  },
                ],
              }
            : null,
      );
      groupAccessor = group;

      return LimNode({
        visual: (): VisualSpec => {
          const content: DrawOp[] = [];
          const p = paint();
          if (p) content.push({ op: DrawOpKind.Shape, paint: p });
          const singlePic = pic();
          if (singlePic) content.push({ op: DrawOpKind.Picture, handle: singlePic });
          const grp = group();
          if (grp?.a) content.push({ op: DrawOpKind.Picture, handle: grp.a });
          if (grp?.b) content.push({ op: DrawOpKind.Picture, handle: grp.b });
          return {
            underlay: filter()
              ? [
                  {
                    op: DrawOpKind.Backdrop,
                    filter: filter()!,
                    bounds: { kind: BoundsPolicyKind.Envelope, rect: [0, 0, 100, 100] },
                  },
                ]
              : [],
            content,
          };
        },
      });
    }, 0);

    expect(filterBuilds).toBe(1);
    expect(harness.liveReactiveCount()).toBe(2);
    expect(harness.livePictureCount()).toBe(3);

    // Unrelated signal MUST NOT rebuild key-gated filter!
    unrelated(99);
    expect(filterBuilds).toBe(1);

    // Creation throw preserves previous valid paint handle untouched!
    const prevPaint = paintAccessor();
    harness.setOnBindShaderPaintHook(() => {
      throw new Error('InjectedBindFailure');
    });
    expect(() => variant(2)).toThrow('InjectedBindFailure');
    expect(paintAccessor()).toBe(prevPaint);
    harness.setOnBindShaderPaintHook(null);

    // Atomic partial-group rollback: 2nd picture throws -> 1st picture rolled back, previous group kept!
    const prevGroup = groupAccessor();
    let recCalls = 0;
    harness.setOnRecordPictureHook(() => {
      recCalls++;
      if (recCalls === 3) {
        throw new Error('InjectedGroupSecondFailure');
      }
    });
    expect(() => variant(3)).toThrow('InjectedGroupSecondFailure');
    expect(groupAccessor()).toBe(prevGroup);
    harness.setOnRecordPictureHook(null);

    // Clean recovery & PictureGroup partial destroy retry (MUST NOT double-destroy `a`!)
    batch(() => {
      variant(4);
    });
    const groupV4 = groupAccessor()!;
    const handleB = groupV4.b!;
    let failDestroyB = true;
    const destroyedPics: PictureHandle[] = [];
    harness.setOnDestroyPictureHook((h) => {
      if (failDestroyB && h === handleB) {
        throw new Error('InjectedGroupBDestroyFail');
      }
      destroyedPics.push(h as PictureHandle);
    });

    expect(() =>
      batch(() => {
        active(false);
      }),
    ).toThrow('InjectedGroupBDestroyFail');
    expect(groupV4.a).toBeDefined(); // Exposed read-only map was NOT mutated!
    expect(groupV4.b).toBe(handleB);
    expect(harness.livePictureCount()).toBe(1); // Only `handleB` remains live!

    failDestroyB = false;
    harness.setOnDestroyPictureHook(null);
    flushDeferredDisposals();
    expect(harness.livePictureCount()).toBe(0);
    expect(harness.liveReactiveCount()).toBe(0);

    app.unmount();
    expect(harness.liveEffectCount()).toBe(0);
    expect(engine().slotCount()).toBe(0);
  });

  test('composable attach supports O(1) single-fn fast path, reactiveAttach diffing without churn, LIFO cleanup before removeNode, partial rollback, and duplicate rejection', () => {
    const log: string[] = [];
    const show = signal(true);
    const includeB = signal(true);
    const includeC = signal(false);

    const attachA: NodeAttachment = (h) => {
      expect(engine().containsNode(h)).toBe(true);
      log.push('mount:A');
      return () => {
        expect(engine().containsNode(h)).toBe(true);
        log.push('cleanup:A');
      };
    };
    const attachB: NodeAttachment = () => {
      log.push('mount:B');
      return () => log.push('cleanup:B');
    };
    const attachC: NodeAttachment = () => {
      log.push('mount:C');
      return () => log.push('cleanup:C');
    };

    const app = mountLimApp(
      () =>
        LimNode(
          { attach: attachA },
          Show({
            when: () => show(),
            children: () =>
              LimNode({
                attach: reactiveAttach(() => [
                  attachA,
                  includeB() && attachB,
                  includeC() && attachC,
                ]),
              }),
          }),
        ),
      0,
    );

    expect(log).toEqual(['mount:A', 'mount:A', 'mount:B']);

    log.length = 0;
    batch(() => {
      includeB(false);
      includeC(true);
    });
    expect(log).toEqual(['cleanup:B', 'mount:C']);

    log.length = 0;
    show(false);
    expect(log).toEqual(['cleanup:C', 'cleanup:A']);

    expect(() => mountLimApp(() => LimNode({ attach: [attachA, attachA] }), 0)).toThrow(
      'Duplicate attach callback',
    );

    const rollbackLog: string[] = [];
    const ok1: NodeAttachment = () => {
      rollbackLog.push('m1');
      return () => rollbackLog.push('c1');
    };
    const ok2: NodeAttachment = () => {
      rollbackLog.push('m2');
      return () => rollbackLog.push('c2');
    };
    const bad3: NodeAttachment = () => {
      rollbackLog.push('m3');
      throw new Error('AttachMountBoom');
    };
    expect(() => mountLimApp(() => LimNode({ attach: [ok1, ok2, bad3] }), 0)).toThrow(
      'AttachMountBoom',
    );
    expect(rollbackLog).toEqual(['m1', 'm2', 'm3', 'c2', 'c1']);

    app.unmount();
    expect(harness.liveNodeCount()).toBe(1);
  });
});
