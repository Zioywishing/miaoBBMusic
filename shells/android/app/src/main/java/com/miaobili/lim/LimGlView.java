package com.miaobili.lim;

import android.content.Context;
import android.opengl.GLSurfaceView;
import android.os.Build;
import android.os.SystemClock;
import android.util.Log;
import android.util.SparseArray;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.PointerIcon;
import android.view.Surface;
import android.view.ViewConfiguration;

import java.util.concurrent.CountDownLatch;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

/**
 * Standard single GLSurfaceView (default Z = -2, PixelFormat.OPAQUE, RENDERMODE_WHEN_DIRTY).
 * All Rust/Skia/QuickJS JNI calls execute strictly on this view's GLThread via Renderer callbacks
 * or queueEvent(), with zero synchronous reverse calls back to the UI thread.
 */
final class LimGlView extends GLSurfaceView implements GLSurfaceView.Renderer {
    static {
        System.loadLibrary("miaobili_lim");
    }

    // 1. 生命周期与表面
    static native void nativeInit(String dataDir, boolean fixtures, boolean traceFrames,
                                  String packageName, String versionName, long versionCode,
                                  boolean debuggable, LimHostBridge bridge);
    static native void nativeSurfaceCreated();
    static native void nativeResize(int w, int h, float dpr, boolean dark, boolean reduced,
                                    float padTop, float padRight, float padBottom, float padLeft, float imeBottom,
                                    float gestTop, float gestRight, float gestBottom, float gestLeft);
    static native void nativeSetInsets(float padTop, float padRight, float padBottom, float padLeft, float imeBottom,
                                       float gestTop, float gestRight, float gestBottom, float gestLeft);
    static native void nativeSetSettings(boolean dark, boolean reduced);
    static native void nativeOnPause();
    static native void nativeReset(boolean close);

    // 2. 帧绘制与异步唤醒
    static native long nativeDraw(long vsyncNs, int videoTexId, int videoW, int videoH, int videoGen,
                                  boolean videoUpdated, boolean glStateDirty, boolean tracing);
    static native long nativeAsyncTick(long nowNs);

    // 3. 输入与返回键
    static native long nativePointer(int phase, int kind, int id, double x, double y, double timeMs);
    static native long nativeWheel(float delta, double x, double y, double timeMs);
    static native long nativeKey(int keyCode, int action, int modifiers, int unicodeChar);
    static native long nativeBackRequested();
    static native long nativeFocused(boolean focused);
    static native long nativeSetFullscreen(boolean fullscreen);

    // 4. IME（LimEditText 异步快照与焦点）
    static native long nativeImeSnapshot(long id, long revision, String text, int base, int extent, int compStart, int compEnd);
    static native long nativeEditorFocus(long id, boolean focused);

    // 5. Media3 / MBX 3 / SAF / 内存压力异步推送
    static native long nativeMediaSnapshot(long epoch, long basePosMs, long baseElapsedMs, long durationMs,
                                           float speed, int flags, int errorCode, int videoW, int videoH, String streamInfoJson);
    static native long nativeMediaCommand(String command, long positionMs);
    static native long nativeVideoColorMatrix(float[] matrix20OrNull);
    static native long nativeExtensionsState(String json);
    static native long nativeExtensionReply(long seq, String method, String json, String error);
    static native long nativeDocumentResult(long requestId, String pathOrNull, String errorOrNull);
    static native long nativeInstallApkResult(long requestId, int status, String messageOrNull);
    static native void nativeImageMemory(int pressure);
    static native long nativeNetworkChanged(boolean available, boolean unmetered, boolean initial);

    // 6. Fixtures 专用只读检查（仅 --features fixtures 编译；在 GL 线程调用）
    static native String nativeFixtureSnapshot();

    // Status bitmask layout (INTERFACE_CONTRACT.md §2.2).
    private static final long STATUS_NEEDS_REDRAW = 1L << 0;
    private static final long STATUS_APP_OWNS_BACK = 1L << 1;
    private static final long STATUS_WANTS_TEXT = 1L << 2;
    private static final long STATUS_FULLSCREEN = 1L << 3;
    private static final long STATUS_PLAYING = 1L << 4;

    interface HostCallbacks {
        void onFlushEditor();
        void onRequestHighRefresh();
        void onScheduleWakeup(long delayMs);
        void onVideoSurfaceReady(Surface surface, int surfaceGen);
        void onNativeFailure(IllegalStateException failure);
    }

    private final String dataDir;
    private final boolean fixtures;
    private final boolean traceFrames;
    private final String packageName;
    private final String versionName;
    private final long versionCode;
    private final boolean debuggable;
    private final LimHostBridge bridge;
    private final VsyncClock vsyncClock;
    private final HostCallbacks callbacks;
    private final VideoGlImporter videoImporter;
    private final VideoGlImporter.FrameState frameState = new VideoGlImporter.FrameState();

    // Lock-free UI-readable flags updated on the GL thread after each status-returning JNI call.
    private volatile boolean appOwnsBack;
    private volatile boolean wantsText;
    private volatile boolean fullscreen;
    private volatile boolean playing;
    private volatile boolean running;
    private volatile boolean closed;

    // Shared display/inset metrics read by GL thread on onSurfaceChanged, updated on UI thread.
    private final Object metricsLock = new Object();
    private final AtomicBoolean pendingInsetFlush = new AtomicBoolean(false);
    private float cachedDpr = 1f;
    private boolean cachedDark;
    private boolean cachedReduced;
    private float cachedPadTop, cachedPadRight, cachedPadBottom, cachedPadLeft, cachedImeBottom;
    private float cachedGestTop, cachedGestRight, cachedGestBottom, cachedGestLeft;

    // GL-thread-only state.
    private volatile Thread glThread;
    private boolean nativeInitialized;
    private boolean surfaceReady;
    private volatile long traceUntilNanos;
    private volatile boolean awaitSwap;

    // UI-thread-only touch/input state.
    private static final int DOWN = 0, UP = 1, MOVE = 2, CANCEL = 3;

    private static final class Contact {
        int kind;
        float x, y;
    }
    private final SparseArray<Contact> contacts = new SparseArray<>(2);
    private float tapSlopSquared;
    private float wheelStep;
    private float downX, downY;
    private boolean tapCandidate;
    private boolean handCursor;

    LimGlView(Context context, String dataDir, boolean fixtures, boolean traceFrames,
              String packageName, String versionName, long versionCode, boolean debuggable,
              LimHostBridge bridge, VsyncClock vsyncClock, HostCallbacks callbacks) {
        super(context);
        this.dataDir = dataDir;
        this.fixtures = fixtures;
        this.traceFrames = traceFrames;
        this.packageName = packageName;
        this.versionName = versionName;
        this.versionCode = versionCode;
        this.debuggable = debuggable;
        this.bridge = bridge;
        this.vsyncClock = vsyncClock;
        this.callbacks = callbacks;
        this.videoImporter = new VideoGlImporter(
                callbacks::onVideoSurfaceReady,
                this::onVideoFrameAvailable);

        refreshInputMetrics();
        setFocusable(true);
        setFocusableInTouchMode(true);

        // Standard single GLSurfaceView configuration: default Z = -2, PixelFormat.OPAQUE.
        // Never call setZOrderOnTop or setZOrderMediaOverlay.
        setEGLContextClientVersion(3);
        setEGLConfigChooser(8, 8, 8, 8, 0, 8);
        setRenderer(this);
        setRenderMode(RENDERMODE_WHEN_DIRTY);

        // Ensure nativeInit executes once on GLThread as early as possible.
        queueEvent(this::ensureNativeInitializedOnGl);
    }

    private void onVideoFrameAvailable() {
        if (closed || !running) return;
        vsyncClock.requestVideoFrame();
    }

    void refreshInputMetrics() {
        float dpr = getResources().getDisplayMetrics().density;
        if (dpr <= 0f || !Float.isFinite(dpr)) dpr = 1f;
        synchronized (metricsLock) {
            cachedDpr = dpr;
        }
        ViewConfiguration input = ViewConfiguration.get(getContext());
        float slop = input.getScaledTouchSlop();
        tapSlopSquared = slop * slop;
        wheelStep = input.getScaledVerticalScrollFactor();
    }

    boolean appOwnsBack() { return appOwnsBack; }
    boolean wantsText() { return wantsText; }
    boolean isFullscreen() { return fullscreen; }
    boolean isPlaying() { return playing; }
    boolean isClosed() { return closed; }

    void setPointerHand(boolean hand) {
        if (handCursor != hand) {
            handCursor = hand;
            setPointerIcon(hand ? PointerIcon.getSystemIcon(getContext(), PointerIcon.TYPE_HAND) : null);
        }
    }

    void setVideoSize(int width, int height) {
        if (width <= 0 || height <= 0) return;
        videoImporter.updateDefaultBufferSize(width, height);
        if (closed) return;
        queueEvent(() -> videoImporter.setTargetSizeOnGlThread(width, height));
    }

    void clearVideoFrame() {
        if (closed) return;
        queueEvent(videoImporter::clearFrameOnGlThread);
    }

    void updateInsets(float padTop, float padRight, float padBottom, float padLeft, float imeBottom,
                      float gestTop, float gestRight, float gestBottom, float gestLeft) {
        synchronized (metricsLock) {
            if (cachedPadTop == padTop && cachedPadRight == padRight
                    && cachedPadBottom == padBottom && cachedPadLeft == padLeft
                    && cachedImeBottom == imeBottom
                    && cachedGestTop == gestTop && cachedGestRight == gestRight
                    && cachedGestBottom == gestBottom && cachedGestLeft == gestLeft) {
                return;
            }
            cachedPadTop = padTop;
            cachedPadRight = padRight;
            cachedPadBottom = padBottom;
            cachedPadLeft = padLeft;
            cachedImeBottom = imeBottom;
            cachedGestTop = gestTop;
            cachedGestRight = gestRight;
            cachedGestBottom = gestBottom;
            cachedGestLeft = gestLeft;
        }
        scheduleInsetFlush(false);
    }

    void updateSafeArea(float padTop, float padRight, float padBottom, float padLeft,
                        float gestTop, float gestRight, float gestBottom, float gestLeft) {
        synchronized (metricsLock) {
            if (cachedPadTop == padTop && cachedPadRight == padRight
                    && cachedPadBottom == padBottom && cachedPadLeft == padLeft
                    && cachedGestTop == gestTop && cachedGestRight == gestRight
                    && cachedGestBottom == gestBottom && cachedGestLeft == gestLeft) {
                return;
            }
            cachedPadTop = padTop;
            cachedPadRight = padRight;
            cachedPadBottom = padBottom;
            cachedPadLeft = padLeft;
            cachedGestTop = gestTop;
            cachedGestRight = gestRight;
            cachedGestBottom = gestBottom;
            cachedGestLeft = gestLeft;
        }
        scheduleInsetFlush(false);
    }

    void updateImeInset(float imeBottom) {
        synchronized (metricsLock) {
            if (Math.abs(cachedImeBottom - imeBottom) < 0.25f) {
                return;
            }
            cachedImeBottom = imeBottom;
        }
        scheduleInsetFlush(true);
    }

    private void scheduleInsetFlush(boolean animateFrame) {
        if (closed) return;
        if (!pendingInsetFlush.compareAndSet(false, true)) return;
        queueEvent(() -> {
            pendingInsetFlush.set(false);
            if (closed || !nativeInitialized || !surfaceReady) return;
            float padTop, padRight, padBottom, padLeft, imeBottom;
            float gestTop, gestRight, gestBottom, gestLeft;
            synchronized (metricsLock) {
                padTop = cachedPadTop;
                padRight = cachedPadRight;
                padBottom = cachedPadBottom;
                padLeft = cachedPadLeft;
                imeBottom = cachedImeBottom;
                gestTop = cachedGestTop;
                gestRight = cachedGestRight;
                gestBottom = cachedGestBottom;
                gestLeft = cachedGestLeft;
            }
            try {
                nativeSetInsets(padTop, padRight, padBottom, padLeft, imeBottom,
                        gestTop, gestRight, gestBottom, gestLeft);
                if (running) {
                    if (animateFrame) {
                        vsyncClock.requestAnimationFrame();
                    } else {
                        requestRender();
                    }
                }
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void updateSettings(boolean dark, boolean reduced) {
        boolean changed;
        synchronized (metricsLock) {
            changed = (cachedDark != dark || cachedReduced != reduced);
            cachedDark = dark;
            cachedReduced = reduced;
        }
        if (!changed || closed) return;
        queueEvent(() -> {
            if (closed || !nativeInitialized || !surfaceReady) return;
            try {
                nativeSetSettings(dark, reduced);
                if (running) requestRender();
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void enqueueAsyncTick() {
        if (closed) return;
        queueEvent(() -> {
            if (closed) return;
            ensureNativeInitializedOnGl();
            if (!nativeInitialized) return;
            try {
                long status = nativeAsyncTick(System.nanoTime());
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendBackRequested() {
        if (closed) return;
        queueEvent(() -> {
            if (closed || !nativeInitialized) return;
            try {
                long status = nativeBackRequested();
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendWindowFocusChanged(boolean focused) {
        if (!focused) {
            cancelPointerOnUi();
        }
        if (closed) return;
        queueEvent(() -> {
            if (closed || !nativeInitialized) return;
            try {
                long status = nativeFocused(focused);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendAutoFullscreen(boolean fullscreen) {
        if (closed) return;
        queueEvent(() -> {
            if (closed || !nativeInitialized) return;
            try {
                long status = nativeSetFullscreen(fullscreen);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendKey(int keyCode, int action, int modifiers, int unicodeChar) {
        if (closed) return;
        callbacks.onFlushEditor();
        queueEvent(() -> {
            if (closed || !nativeInitialized) return;
            try {
                long status = nativeKey(keyCode, action, modifiers, unicodeChar);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendImeSnapshot(long id, long revision, String text, int base, int extent, int compStart, int compEnd) {
        if (closed) return;
        String safeText = text == null ? "" : text;
        queueEvent(() -> {
            if (closed || !nativeInitialized) return;
            try {
                long status = nativeImeSnapshot(id, revision, safeText, base, extent, compStart, compEnd);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendEditorFocus(long id, boolean focused) {
        if (closed) return;
        queueEvent(() -> {
            if (closed || !nativeInitialized) return;
            try {
                long status = nativeEditorFocus(id, focused);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendMediaSnapshot(long epoch, long basePosMs, long baseElapsedMs, long durationMs,
                           float speed, int flags, int errorCode, int videoW, int videoH,
                           String streamInfoJson) {
        if (closed) return;
        queueEvent(() -> {
            if (closed) return;
            ensureNativeInitializedOnGl();
            if (!nativeInitialized) return;
            try {
                long status = nativeMediaSnapshot(epoch, basePosMs, baseElapsedMs, durationMs,
                        speed, flags, errorCode, videoW, videoH, streamInfoJson);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendMediaCommand(String command, long positionMs) {
        if (closed || command == null) return;
        queueEvent(() -> {
            if (closed) return;
            ensureNativeInitializedOnGl();
            if (!nativeInitialized) return;
            try {
                long status = nativeMediaCommand(command, positionMs);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendVideoColorMatrix(float[] matrix20OrNull) {
        if (closed) return;
        float[] copy = matrix20OrNull == null ? null : matrix20OrNull.clone();
        queueEvent(() -> {
            if (closed) return;
            ensureNativeInitializedOnGl();
            if (!nativeInitialized) return;
            try {
                long status = nativeVideoColorMatrix(copy);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendExtensionsState(String json) {
        if (closed || json == null) return;
        queueEvent(() -> {
            if (closed) return;
            ensureNativeInitializedOnGl();
            if (!nativeInitialized) return;
            try {
                long status = nativeExtensionsState(json);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendExtensionReply(long seq, String method, String json, String error) {
        if (closed) return;
        queueEvent(() -> {
            if (closed) return;
            ensureNativeInitializedOnGl();
            if (!nativeInitialized) return;
            try {
                long status = nativeExtensionReply(seq, method, json, error);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    boolean sendDocumentResult(long requestId, String pathOrNull, String errorOrNull) {
        if (closed) return false;
        queueEvent(() -> {
            if (closed) return;
            ensureNativeInitializedOnGl();
            if (!nativeInitialized) return;
            try {
                long status = nativeDocumentResult(requestId, pathOrNull, errorOrNull);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
        return true;
    }

    void sendInstallApkResult(long requestId, int statusCode, String messageOrNull) {
        if (closed) return;
        queueEvent(() -> {
            if (closed) return;
            ensureNativeInitializedOnGl();
            if (!nativeInitialized) return;
            try {
                long status = nativeInstallApkResult(requestId, statusCode, messageOrNull);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendImageMemory(int pressure) {
        if (closed) return;
        queueEvent(() -> {
            if (closed || !nativeInitialized) return;
            try {
                nativeImageMemory(pressure);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    void sendNetworkChanged(boolean available, boolean unmetered, boolean initial) {
        if (closed) return;
        queueEvent(() -> {
            if (closed) return;
            ensureNativeInitializedOnGl();
            if (!nativeInitialized) return;
            try {
                long status = nativeNetworkChanged(available, unmetered, initial);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    /**
     * Fixtures-only read-only tree dump. Unidirectional Binder/UI -> GL with bounded 2s timeout;
     * GL thread never waits on dump(), guaranteeing deadlock freedom.
     */
    String captureFixtureSnapshot() {
        if (closed) return "{}";
        CountDownLatch latch = new CountDownLatch(1);
        AtomicReference<String> snapshot = new AtomicReference<>("{}");
        queueEvent(() -> {
            try {
                if (!closed && nativeInitialized) {
                    String json = nativeFixtureSnapshot();
                    if (json != null) snapshot.set(json);
                }
            } catch (RuntimeException | UnsatisfiedLinkError ignored) {
                // Non-fixture build or shutting down.
            } finally {
                latch.countDown();
            }
        });
        try {
            if (!latch.await(2, TimeUnit.SECONDS)) {
                Log.w("MiaoBiliLIM", "Fixture snapshot timed out");
            }
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
        }
        return snapshot.get();
    }

    @Override
    public void onResume() {
        if (closed) return;
        running = true;
        super.onResume();
        if (surfaceReady) {
            requestRender();
        }
    }

    /**
     * Releases GL-thread video textures/FBO and notifies Rust BEFORE super.onPause() tears down EGL.
     * AOSP GLThread drains mEventQueue prior to entering paused state.
     */
    @Override
    public void onPause() {
        running = false;
        cancelPointerOnUi();
        if (!closed) {
            queueEvent(() -> {
                surfaceReady = false;
                videoImporter.releaseOnGlThread();
                if (nativeInitialized) {
                    try {
                        nativeOnPause();
                    } catch (RuntimeException failure) {
                        reportFailure(failure);
                    }
                }
            });
        }
        super.onPause();
    }

    void close() {
        if (closed) return;
        closed = true;
        running = false;
        CountDownLatch latch = new CountDownLatch(1);
        Runnable cleanup = () -> {
            try {
                boolean hadSurface = surfaceReady;
                surfaceReady = false;
                if (hadSurface) {
                    videoImporter.releaseOnGlThread();
                } else {
                    videoImporter.abandonOnContextLost();
                }
                if (nativeInitialized) {
                    nativeInitialized = false;
                    try {
                        nativeReset(true);
                    } catch (RuntimeException ignored) {
                        // Shutting down.
                    }
                }
            } finally {
                latch.countDown();
            }
        };
        if (Thread.currentThread() == glThread) {
            cleanup.run();
        } else if (isAttachedToWindow() || glThread != null) {
            queueEvent(cleanup);
            try {
                if (!latch.await(500L, TimeUnit.MILLISECONDS)) {
                    Log.w("MiaoBiliLIM", "Timed out waiting for GL thread nativeReset(true)");
                }
            } catch (InterruptedException interrupted) {
                Thread.currentThread().interrupt();
            }
        } else {
            videoImporter.abandonOnContextLost();
        }
        videoImporter.close();
    }

    // --- GLSurfaceView.Renderer (GLThread) ---

    @Override
    public void onSurfaceCreated(GL10 gl, EGLConfig config) {
        glThread = Thread.currentThread();
        surfaceReady = false;
        if (closed) return;
        ensureNativeInitializedOnGl();
        if (!nativeInitialized) return;
        try {
            nativeSurfaceCreated();
            videoImporter.createOnGlThread();
        } catch (RuntimeException failure) {
            reportFailure(failure);
        }
    }

    @Override
    public void onSurfaceChanged(GL10 gl, int width, int height) {
        if (closed || width <= 0 || height <= 0) return;
        ensureNativeInitializedOnGl();
        if (!nativeInitialized) return;
        float dpr, padTop, padRight, padBottom, padLeft, imeBottom;
        float gestTop, gestRight, gestBottom, gestLeft;
        boolean dark, reduced;
        synchronized (metricsLock) {
            dpr = cachedDpr;
            dark = cachedDark;
            reduced = cachedReduced;
            padTop = cachedPadTop;
            padRight = cachedPadRight;
            padBottom = cachedPadBottom;
            padLeft = cachedPadLeft;
            imeBottom = cachedImeBottom;
            gestTop = cachedGestTop;
            gestRight = cachedGestRight;
            gestBottom = cachedGestBottom;
            gestLeft = cachedGestLeft;
        }
        try {
            nativeResize(width, height, dpr, dark, reduced,
                    padTop, padRight, padBottom, padLeft, imeBottom,
                    gestTop, gestRight, gestBottom, gestLeft);
            surfaceReady = true;
        } catch (RuntimeException failure) {
            reportFailure(failure);
        }
    }

    @Override
    public void onDrawFrame(GL10 gl) {
        if (closed || !nativeInitialized || !surfaceReady) return;
        long startNs = traceFrames ? System.nanoTime() : 0L;
        boolean tracing = traceFrames && startNs < traceUntilNanos;
        long vsyncNs = vsyncClock.consumeVsyncNanos();
        if (vsyncNs <= 0L) {
            vsyncNs = System.nanoTime();
        }
        try {
            videoImporter.updateBeforeDraw(frameState);
            long nativeStart = tracing ? System.nanoTime() : 0L;
            long status = nativeDraw(
                    vsyncNs,
                    frameState.texId,
                    frameState.width,
                    frameState.height,
                    frameState.generation,
                    frameState.updated,
                    frameState.glDirty,
                    tracing);
            long nativeNs = tracing ? System.nanoTime() - nativeStart : 0L;
            videoImporter.markFrameConsumedAfterDraw(frameState.updated);
            applyStatus(status, true);
            if (tracing) {
                long done = System.nanoTime();
                long totalNs = done - startNs;
                if (awaitSwap) {
                    awaitSwap = false;
                    Log.i("MiaoBiliLIM", "first_swap_ns=" + done);
                }
                Log.i("MiaoBiliLIM", "frameTimeNs=" + vsyncNs + " start_ns=" + startNs
                        + " native_ns=" + nativeNs + " total_ns=" + totalNs + " painted=1");
            }
        } catch (RuntimeException failure) {
            reportFailure(failure);
        }
    }

    private void ensureNativeInitializedOnGl() {
        glThread = Thread.currentThread();
        if (nativeInitialized || closed) return;
        try {
            nativeInit(dataDir, fixtures, traceFrames, packageName, versionName, versionCode, debuggable, bridge);
            nativeInitialized = true;
        } catch (RuntimeException failure) {
            reportFailure(failure);
        }
    }

    private void applyStatus(long status, boolean fromDraw) {
        if (status < 0L || closed) return;
        boolean needsRedraw = (status & STATUS_NEEDS_REDRAW) != 0L;
        appOwnsBack = (status & STATUS_APP_OWNS_BACK) != 0L;
        wantsText = (status & STATUS_WANTS_TEXT) != 0L;
        fullscreen = (status & STATUS_FULLSCREEN) != 0L;
        playing = (status & STATUS_PLAYING) != 0L;

        long wakeupEncoded = status >>> 16;
        long wakeupDelayMs = wakeupEncoded == 0L ? -1L : (wakeupEncoded - 1L);

        if (needsRedraw && running && surfaceReady) {
            if (fromDraw) {
                vsyncClock.requestAnimationFrame();
                callbacks.onRequestHighRefresh();
            } else {
                requestRender();
            }
        }
        callbacks.onScheduleWakeup(wakeupDelayMs);
    }

    private void reportFailure(RuntimeException failure) {
        if (closed) return;
        closed = true;
        running = false;
        surfaceReady = false;
        IllegalStateException wrapped = failure instanceof IllegalStateException
                ? (IllegalStateException) failure
                : new IllegalStateException("LIM native failure", failure);
        callbacks.onNativeFailure(wrapped);
    }

    // --- Input handling (UI Thread) ---

    @Override
    protected void onSizeChanged(int w, int h, int oldw, int oldh) {
        super.onSizeChanged(w, h, oldw, oldh);
        cancelPointerOnUi();
        refreshInputMetrics();
    }

    private void cancelPointerOnUi() {
        tapCandidate = false;
        if (contacts.size() == 0) return;
        long now = SystemClock.uptimeMillis();
        for (int i = 0; i < contacts.size(); i++) {
            Contact p = contacts.valueAt(i);
            dispatchPointer(CANCEL, p.kind, contacts.keyAt(i), p.x, p.y, now);
        }
        contacts.clear();
    }

    // Some streams resume with fewer contacts and no intervening POINTER_UP.
    // Release the missing finger at its last position before moving the others.
    private void reconcileContacts(MotionEvent event) {
        for (int i = contacts.size() - 1; i >= 0; i--) {
            int id = contacts.keyAt(i);
            if (event.findPointerIndex(id) >= 0) continue;
            Contact p = contacts.valueAt(i);
            dispatchPointer(UP, p.kind, id, p.x, p.y, event.getEventTime());
            contacts.removeAt(i);
            tapCandidate = false;
        }
    }

    private static int toolKind(MotionEvent event, int index) {
        switch (event.getToolType(index)) {
            case MotionEvent.TOOL_TYPE_MOUSE:
                return 1;
            case MotionEvent.TOOL_TYPE_STYLUS:
            case MotionEvent.TOOL_TYPE_ERASER:
                return 2;
            default:
                return 0;
        }
    }

    static int extractModifiers(KeyEvent event) {
        int mods = 0;
        if (event.isShiftPressed()) mods |= 1;
        if (event.isCtrlPressed()) mods |= 2;
        if (event.isAltPressed()) mods |= 4;
        if (event.isMetaPressed()) mods |= 8;
        return mods;
    }

    private void dispatchPointerSample(MotionEvent event, int index, int phase) {
        int kind = toolKind(event, index);
        int id = event.getPointerId(index);
        float x = event.getX(index);
        float y = event.getY(index);
        if (phase == DOWN || phase == MOVE) {
            Contact p = contacts.get(id);
            if (p == null) {
                p = new Contact();
                contacts.put(id, p);
            }
            p.kind = kind;
            p.x = x;
            p.y = y;
        }
        dispatchPointer(phase, kind, id, x, y, event.getEventTime());
    }

    private void dispatchPointer(int phase, int kind, int id, float x, float y, long timeMs) {
        if (closed) return;
        queueEvent(() -> {
            if (closed || !nativeInitialized) return;
            try {
                long status = nativePointer(phase, kind, id, x, y, timeMs);
                applyStatus(status, false);
            } catch (RuntimeException failure) {
                reportFailure(failure);
            }
        });
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        if (!running || closed) return false;
        int action = event.getActionMasked();
        if (traceFrames && action == MotionEvent.ACTION_UP) {
            awaitSwap = true;
            traceUntilNanos = System.nanoTime() + 850_000_000L;
            Log.i("MiaoBiliLIM", "input_ns=" + event.getEventTime() * 1_000_000L);
        }

        // Flush active LimEditText BEFORE queuing pointer events to preserve FIFO causal order.
        callbacks.onFlushEditor();

        if (action == MotionEvent.ACTION_DOWN || action == MotionEvent.ACTION_CANCEL) {
            cancelPointerOnUi();
            if (action == MotionEvent.ACTION_CANCEL) return true;
        } else if (contacts.size() > 1) {
            reconcileContacts(event);
        }

        switch (action) {
            case MotionEvent.ACTION_DOWN: {
                callbacks.onRequestHighRefresh();
                downX = event.getX(0);
                downY = event.getY(0);
                tapCandidate = true;
                dispatchPointerSample(event, 0, DOWN);
                return true;
            }
            case MotionEvent.ACTION_POINTER_DOWN: {
                tapCandidate = false;
                dispatchPointerSample(event, event.getActionIndex(), DOWN);
                return true;
            }
            case MotionEvent.ACTION_MOVE: {
                int count = event.getPointerCount();
                if (count > 1) tapCandidate = false;
                for (int i = 0; i < count; i++) {
                    if (tapCandidate) {
                        float dx = event.getX(i) - downX;
                        float dy = event.getY(i) - downY;
                        if (dx * dx + dy * dy > tapSlopSquared) {
                            tapCandidate = false;
                        }
                    }
                    dispatchPointerSample(event, i, MOVE);
                }
                return true;
            }
            case MotionEvent.ACTION_POINTER_UP:
            case MotionEvent.ACTION_UP: {
                boolean cancelled = Build.VERSION.SDK_INT >= 33
                        && (event.getFlags() & MotionEvent.FLAG_CANCELED) != 0;
                int index = event.getActionIndex();
                dispatchPointerSample(event, index, cancelled ? CANCEL : UP);
                if (action == MotionEvent.ACTION_UP && tapCandidate && !cancelled) {
                    performClick();
                }
                contacts.remove(event.getPointerId(index));
                tapCandidate = false;
                return true;
            }
            default:
                return false;
        }
    }

    @Override
    public boolean performClick() {
        boolean handled = super.performClick();
        if (contacts.size() > 0 || handled) return true;
        // Keyboard or accessibility activation triggers the focused control.
        sendKey(KeyEvent.KEYCODE_ENTER, 0, 0, 0);
        return true;
    }

    @Override
    public boolean onHoverEvent(MotionEvent event) {
        if (!running || closed || contacts.size() > 0) return false;
        int action = event.getActionMasked();
        if (action == MotionEvent.ACTION_HOVER_ENTER || action == MotionEvent.ACTION_HOVER_MOVE) {
            dispatchPointerSample(event, 0, 4);
            return true;
        }
        if (action == MotionEvent.ACTION_HOVER_EXIT) {
            dispatchPointerSample(event, 0, 5);
            return true;
        }
        return false;
    }

    @Override
    public boolean onGenericMotionEvent(MotionEvent event) {
        if (running && !closed && event.getActionMasked() == MotionEvent.ACTION_SCROLL) {
            float dpr;
            synchronized (metricsLock) {
                dpr = cachedDpr;
            }
            float delta = -event.getAxisValue(MotionEvent.AXIS_VSCROLL) * wheelStep / dpr;
            double x = event.getX();
            double y = event.getY();
            double timeMs = event.getEventTime();
            callbacks.onFlushEditor();
            queueEvent(() -> {
                if (closed || !nativeInitialized) return;
                try {
                    long status = nativeWheel(delta, x, y, timeMs);
                    applyStatus(status, false);
                } catch (RuntimeException failure) {
                    reportFailure(failure);
                }
            });
            return true;
        }
        return super.onGenericMotionEvent(event);
    }
}
