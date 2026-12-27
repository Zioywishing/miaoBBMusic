package com.miaobili.lim;

import android.animation.ValueAnimator;
import android.app.ActivityManager;
import android.content.ComponentCallbacks2;
import android.content.pm.ApplicationInfo;
import android.content.res.Configuration;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.drawable.BitmapDrawable;
import android.text.Editable;
import android.text.Spanned;
import android.text.style.ImageSpan;
import android.graphics.Canvas;
import android.graphics.Rect;
import android.graphics.SurfaceTexture;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.text.InputFilter;
import android.text.InputType;
import android.util.TypedValue;
import android.view.Gravity;
import android.util.Log;
import android.view.Choreographer;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.PointerIcon;
import android.view.TextureView;
import android.view.View;
import android.view.ViewConfiguration;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import dev.lim.input.LimEditText;
import android.widget.FrameLayout;

import java.io.File;

/** LIM, Media3 and all JNI entry points share the Activity looper. */
final class LimView extends FrameLayout implements Choreographer.FrameCallback,
        TextureView.SurfaceTextureListener {
    static {
        System.loadLibrary("miaobili_lim");
    }

    private native void nativeCreate(MainActivity activity);
    private static native void nativeDestroy();
    private static final int IMAGE_NORMAL = 0, IMAGE_REDUCED = 1,
            IMAGE_BACKGROUND = 2, IMAGE_CRITICAL = 3;
    private static native int nativeImageMemory(int pressure);
    private static native void nativeResize(float width, float height, float density, float ime,
                                            boolean dark, boolean reducedMotion,
                                            float top, float right, float bottom, float left);
    // nativeFrame packs the next tick (milliseconds) above a pixels-changed bit.
    private native long nativeFrame(Bitmap target, boolean newTarget, boolean tracing, long lateNs);
    private native int nativeMedia(String command, long positionMs);
    private static native boolean nativeArtwork(Bitmap target);
    private static native void nativePointer(int action, float x, float y, long timeNs, int device,
                                             int contact, int tool, int buttons, float pressure);
    private static native void nativeWheel(float delta);
    private static native void nativeExtensionsChanged();
    private static native boolean nativeKey(int code, int modifiers);
    private native void nativeReplaceText(long id, String value, int anchor, int caret, int start, int end);
    private static native void nativeEditorFocus(long id, boolean focused);

    private final MainActivity activity;
    private final boolean traceFrames;
    private long traceUntilNanos;
    private boolean awaitSwap;
    private final Choreographer clock = Choreographer.getInstance();
    private final Rect safe = new Rect();
    private int keyboardInset;
    private boolean commentGrid;
    private final Rect editorClip = new Rect();
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Runnable backgroundTick = () -> syncMedia(null, 0);
    private String artworkKey = "";
    private Bitmap artwork;
    private boolean hasArtwork;
    private final InputMethodManager keyboard;
    private LimEditText editor;
    private int editorInk, editorMuted;
    private boolean flushingForFrame;
    private boolean hand;
    private static final int NONE = 0, NEXT_VSYNC = 1, DELAYED = 2;
    private int scheduled;
    private boolean running, newTarget, configurationPending, closed;
    private TextureView texture;
    private LimGpu gpu;
    private long waitingSince;
    private Bitmap bitmap;
    private float density;
    private long frameIntervalNanos = 16_666_667;
    private int pointer = MotionEvent.INVALID_POINTER_ID;
    private float downX, downY, tapSlopSquared, wheelStep;
    private boolean tap;

    LimView(MainActivity activity) {
        super(activity);
        this.activity = activity;
        setFocusableInTouchMode(true);
        keyboard = activity.getSystemService(InputMethodManager.class);
        boolean debug = (activity.getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0;
        traceFrames = debug && new File(activity.getFilesDir(), "trace-frames").isFile();
        if (debug && new File(activity.getFilesDir(), "force-raster").isFile()) {
            useRaster("force-raster");
        } else {
            texture = new TextureView(activity);
            texture.setOpaque(false);
            texture.setImportantForAccessibility(IMPORTANT_FOR_ACCESSIBILITY_NO);
            texture.setSurfaceTextureListener(this);
            addView(texture, LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT);
        }
    }

    void start() {
        try {
            nativeCreate(activity);
        } catch (IllegalStateException failure) {
            close();
            activity.showFailure(failure);
        }
    }

    void viewportInsets(int left, int top, int right, int bottom, int ime) {
        if (safe.left == left && safe.top == top && safe.right == right && safe.bottom == bottom
                && keyboardInset == ime) return;
        safe.set(left, top, right, bottom);
        keyboardInset = ime;
        configure();
    }

    void configure() {
        if (closed || !hasViewport()) return;
        density = getResources().getDisplayMetrics().density;
        ViewConfiguration input = ViewConfiguration.get(activity);
        float slop = input.getScaledTouchSlop();
        tapSlopSquared = slop * slop;
        wheelStep = input.getScaledVerticalScrollFactor();
        // Size, density and inset changes can arrive together during rotation.
        configurationPending = true;
        requestFrame();
    }

    private void applyConfiguration() {
        configurationPending = false;
        Configuration config = getResources().getConfiguration();
        if (getDisplay() != null) {
            float hz = getDisplay().getRefreshRate();
            if (hz > 0) frameIntervalNanos = Math.round(1_000_000_000d / hz);
        }
        boolean dark = (config.uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        // LIM positions a comment editor over the IME without shrinking the stage.
        nativeResize(getWidth() / density, getHeight() / density, density, keyboardInset / density,
                dark, !ValueAnimator.areAnimatorsEnabled(),
                safe.top / density, safe.right / density, safe.bottom / density, safe.left / density);
    }

    @Override
    protected void onSizeChanged(int width, int height, int oldWidth, int oldHeight) {
        super.onSizeChanged(width, height, oldWidth, oldHeight);
        cancelPointer();
        bitmap = null;
        if (gpu != null && !gpu.matches(width, height)) releaseGpu();
        configure();
    }

    private boolean hasViewport() {
        return getWidth() > 0 && getHeight() > 0;
    }

    @Override public void onSurfaceTextureAvailable(SurfaceTexture surface, int w, int h) {
        waitingSince = 0;
        requestFrame();
    }

    @Override public void onSurfaceTextureSizeChanged(SurfaceTexture surface, int w, int h) {
        if (gpu != null && !gpu.matches(w, h)) releaseGpu();
        requestFrame();
    }

    @Override public boolean onSurfaceTextureDestroyed(SurfaceTexture surface) {
        releaseGpu();
        return true;
    }

    @Override public void onSurfaceTextureUpdated(SurfaceTexture surface) {
        // A buffer was consumed. Only App.next_tick or input can request another.
    }

    private void releaseGpu() {
        waitingSince = 0;
        if (gpu == null) return;
        LimGpu previous = gpu;
        gpu = null;
        try {
            previous.close();
        } catch (RuntimeException | LinkageError failure) {
            Log.w("MiaoBiliLIM", "GPU cleanup failed");
        }
    }

    private void useRaster(String reason) {
        Log.i("MiaoBiliLIM", "gpu=raster reason=" + reason);
        releaseGpu();
        if (texture != null) {
            texture.setSurfaceTextureListener(null);
            removeView(texture);
            texture = null;
        }
        setWillNotDraw(false);
    }

    private void prepareTarget() {
        if (gpu != null || bitmap != null) return;
        if (texture != null) {
            if (!isHardwareAccelerated()) {
                useRaster("software-window");
            } else if (!texture.isAvailable()) {
                // TextureView gets its surface during the first traversal.
                long now = SystemClock.uptimeMillis();
                if (waitingSince == 0) waitingSince = now;
                if (now - waitingSince < 250) return;
                useRaster("surface-timeout");
            } else {
                try {
                    gpu = new LimGpu();
                    gpu.open(texture.getSurfaceTexture(), getWidth(), getHeight());
                } catch (RuntimeException | LinkageError failure) {
                    useRaster("init-" + failure.getClass().getSimpleName());
                }
            }
        }
        if (texture == null) {
            bitmap = Bitmap.createBitmap(getWidth(), getHeight(), Bitmap.Config.ARGB_8888);
        }
        newTarget = true;
    }

    private final Runnable recheckMemory = () -> {
        if (running && !closed) imageMemory(0);
    };

    // No binder calls in draw or touch processing. A pressure event lowers
    // the allowance synchronously, then a quiet interval permits recovery.
    void imageMemory(int trim) {
        if (closed) return;
        main.removeCallbacks(recheckMemory);
        ActivityManager manager = activity.getSystemService(ActivityManager.class);
        if (manager == null) return;
        ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
        manager.getMemoryInfo(info);
        int pressure;
        if (info.lowMemory || info.availMem <= info.threshold
                || trim >= ComponentCallbacks2.TRIM_MEMORY_MODERATE
                || (trim >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL
                    && trim < ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN)) {
            pressure = IMAGE_CRITICAL;
        } else if (trim >= ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) {
            pressure = IMAGE_BACKGROUND;
        } else if (manager.isLowRamDevice() || trim > 0) {
            // A healthy low-RAM foreground app can recover from a stronger trim.
            if (trim == 0) nativeImageMemory(IMAGE_NORMAL);
            pressure = IMAGE_REDUCED;
        } else {
            pressure = IMAGE_NORMAL;
        }
        int budget = nativeImageMemory(pressure);
        if (traceFrames) {
            Log.i("MiaoBiliLIM", "image_budget_mib=" + budget + " trim=" + trim
                    + " total_mib=" + (info.totalMem >> 20) + " available_mib=" + (info.availMem >> 20)
                    + " threshold_mib=" + (info.threshold >> 20));
        }
        if (running && (trim > 0 || pressure == IMAGE_CRITICAL)) {
            main.postDelayed(recheckMemory, 60_000);
        }
    }

    void resume() {
        if (closed) return;
        main.removeCallbacks(backgroundTick);
        LimPlaybackService.onAppResumed();
        running = true;
        imageMemory(0);
        configure();
    }

    void pause() {
        if (editor != null) editor.flush();
        running = false;
        clearRefresh.run();
        main.removeCallbacks(recheckMemory);
        clock.removeFrameCallback(this);
        scheduled = NONE;
        cancelPointer();
        releaseGpu();
        main.removeCallbacks(backgroundTick);
        if (!closed) {
            syncMedia(null, 0);
            // Even when Rust coalesced the last steady-state update, publish
            // the newest frame's session before losing foreground privileges.
            flushSession();
        }
    }

    void close() {
        if (closed) return;
        closed = true;
        main.removeCallbacks(workerFrame);
        main.removeCallbacks(extensionUpdate);
        pause();
        discardSession();
        LimPlaybackService.detach(this);
        bitmap = artwork = null;
        if (editor != null) editor.unbind();
        nativeDestroy();
    }

    // Background audio still needs Rust's queue, sleep timer, failover and
    // history updates. Do not schedule screen frames or run page refreshes.
    private void syncMedia(String command, long positionMs) {
        if (closed || (running && command == null)) return;
        if (!running && command != null) main.removeCallbacks(backgroundTick);
        int delay = nativeMedia(command, positionMs);
        if (!running && delay > 0) main.postDelayed(backgroundTick, delay);
    }

    private void mediaStopped() {
        discardSession();
        LimPlaybackService.detach(this);
        artworkKey = "";
        artwork = null;
        hasArtwork = false;
    }

    void mediaCommand(String command, long positionMs) {
        syncMedia(command, positionMs);
        requestFrame();
    }

    // Android service startup, notification IPC and a cover resize can all
    // block. Never put them between a Ganesh flush and the window swap. Only
    // the UI looper touches the pending state, the Rust image or the service.
    private Runnable pendingSession;
    private final Runnable publishSession = this::flushSession;

    private void discardSession() {
        pendingSession = null;
        main.removeCallbacks(publishSession);
    }

    private void flushSession() {
        Runnable sync = pendingSession;
        if (sync == null) return;
        discardSession();
        if (!closed) sync.run();
    }

    private void mediaState(String title, String artist, String cover, long position, long duration,
                            float speed, boolean playing, boolean loading, boolean live,
                            boolean previous, boolean next) {
        if (closed) return;
        boolean enqueue = pendingSession == null;
        long sampled = android.os.SystemClock.elapsedRealtime();
        pendingSession = () -> {
            if (!artworkKey.equals(cover)) {
                artworkKey = cover;
                artwork = cover.isEmpty() ? null : Bitmap.createBitmap(256, 256, Bitmap.Config.ARGB_8888);
                hasArtwork = false;
            }
            if (!hasArtwork && artwork != null) hasArtwork = nativeArtwork(artwork);
            long elapsed = android.os.SystemClock.elapsedRealtime() - sampled;
            long clockPosition = playing && !loading ? position + Math.round(elapsed * speed) : position;
            if (duration > 0) clockPosition = Math.min(clockPosition, duration);
            LimPlaybackService.sync(this, new LimPlaybackService.State(title, artist, clockPosition,
                    duration, speed, playing, loading, live, previous, next, hasArtwork ? artwork : null));
        };
        if (!running) flushSession();
        else if (enqueue) main.post(publishSession);
    }

    // Wake the App for input without forcing a raster pass. It may be a
    // no-op hover, a scroll at the boundary or a move below touch slop.
    // Never re-enter a Rust borrow from a synchronous command. Coalesce
    // connection, task, and discovery notifications on the Activity looper.
    private final Runnable extensionUpdate = () -> {
        if (closed) return;
        nativeExtensionsChanged();
        requestFrame();
    };

    void extensionsChanged() {
        main.removeCallbacks(extensionUpdate);
        main.post(extensionUpdate);
    }

    // LIM coalesces completions until tick drains them. An input vsync can
    // run before the posted message, in which case its work is already done.
    private volatile boolean workerPending;
    private final Runnable workerFrame = () -> {
        if (workerPending) requestFrame();
    };

    private void wakeFromWorker() {
        workerPending = true;
        main.post(workerFrame);
    }

    // A window-local hint, never a display-mode override. Debounce release so
    // a fling, the next drag and the following transition share one request.
    private boolean highRefresh;
    private long lastMotion;
    private final Runnable clearRefresh = new Runnable() {
        @Override public void run() {
            main.removeCallbacks(this);
            if (!highRefresh) return;
            long left = lastMotion + 750 - android.os.SystemClock.uptimeMillis();
            if (running && left > 0) {
                main.postDelayed(this, left);
                return;
            }
            highRefresh = false;
            setRefreshHint(0f, 0);
        }
    };
    private void setRefreshHint(float hz, int modeId) {
        android.view.Window window = activity.getWindow();
        android.view.WindowManager.LayoutParams p = window.getAttributes();
        if (p.preferredRefreshRate != hz || p.preferredDisplayModeId != modeId) {
            p.preferredDisplayModeId = modeId;
            p.preferredRefreshRate = hz;
            window.setAttributes(p);
        }
    }
    private void preferHighRefresh() {
        lastMotion = android.os.SystemClock.uptimeMillis();
        if (highRefresh || getDisplay() == null) return;
        android.view.Display display = getDisplay();
        android.view.Display.Mode current = display.getMode();
        float hz = current.getRefreshRate();
        int modeId = current.getModeId();
        for (android.view.Display.Mode m : display.getSupportedModes()) {
            if (m.getPhysicalWidth() == current.getPhysicalWidth()
                    && m.getPhysicalHeight() == current.getPhysicalHeight()) {
                if (m.getRefreshRate() > hz) {
                    hz = m.getRefreshRate();
                    modeId = m.getModeId();
                }
            }
        }
        highRefresh = true;
        if (hz > 60.5f) {
            // Only request a specific mode when Android explicitly advertises
            // a seamless switch. The display policy still decides the rate.
            boolean seamless = current.getModeId() == modeId;
            if (android.os.Build.VERSION.SDK_INT >= 31) {
                for (float alternate : current.getAlternativeRefreshRates()) {
                    if (Math.abs(alternate - hz) < .1f) seamless = true;
                }
            }
            setRefreshHint(hz, seamless ? modeId : 0);
        }
        main.postDelayed(clearRefresh, 750);
    }

    private void requestFrame() {
        if (!running || !hasViewport() || scheduled == NEXT_VSYNC) return;
        if (scheduled == DELAYED) clock.removeFrameCallback(this);
        scheduled = NEXT_VSYNC;
        clock.postFrameCallback(this);
    }

    @Override
    public void doFrame(long frameTimeNanos) {
        scheduled = NONE;
        if (!running || !hasViewport()) return;
        long start = traceFrames ? System.nanoTime() : 0;
        boolean tracing = traceFrames && start < traceUntilNanos;
        long result;
        try {
            if (editor != null) {
                flushingForFrame = true;
                try { editor.flush(); }
                finally { flushingForFrame = false; }
            }
            if (configurationPending) applyConfiguration();
            prepareTarget();
            boolean initialize = newTarget;
            newTarget = false;
            // Clear before (never after) nativeFrame: signals during tick
            // or draw must still advance the next callback.
            workerPending = false;
            long nativeStart = tracing ? System.nanoTime() : 0;
            result = nativeFrame(bitmap, initialize, tracing, System.nanoTime() - frameTimeNanos);
            long nativeNs = tracing ? System.nanoTime() - nativeStart : 0;
            if ((result & 1) != 0) {
                if (gpu != null) {
                    gpu.present();
                    // Ask HWUI to traverse on this vsync. Relying solely on the
                    // asynchronous SurfaceTexture callback may skip every other
                    // traversal when the EGL producer submits on the UI looper.
                    texture.invalidate();
                } else invalidate();
            }
            if (tracing) {
                long done = System.nanoTime();
                long totalNs = done - start;
                if (awaitSwap && gpu != null && (result & 1) != 0) {
                    awaitSwap = false;
                    Log.i("MiaoBiliLIM", "first_swap_ns=" + done);
                }
                Log.i("MiaoBiliLIM", "frameTimeNs=" + frameTimeNanos + " start_ns=" + start
                        + " native_ns=" + nativeNs + " total_ns=" + totalNs + " painted=" + (result & 1));
            }
        } catch (IllegalStateException failure) {
            if (gpu != null) {
                useRaster("render");
                requestFrame();
                return;
            }
            close();
            activity.showFailure(failure);
            return;
        }
        if (scheduled != NONE || !running || !hasViewport()) return;
        if ((result >>> 1) == 0) {
            preferHighRefresh();
            requestFrame();
            return;
        }
        // Polls and deadlines may wake the app without forcing a paint.
        // Pick the target vsync before subtracting draw time. Otherwise an
        // 8 ms draw on a 120 Hz panel can turn a 16 ms tick into an 8 ms tick.
        if (getDisplay() != null) {
            float hz = getDisplay().getRefreshRate();
            if (hz > 0) frameIntervalNanos = Math.round(1_000_000_000d / hz);
        }
        long interval = (result >>> 1) * 1_000_000L;
        long slots = (interval + frameIntervalNanos - 1) / frameIntervalNanos;
        long elapsed = System.nanoTime() - frameTimeNanos;
        // Queue the request between the preceding vsync and the target.
        long wait = slots * frameIntervalNanos - frameIntervalNanos / 2 - elapsed;
        if (slots == 1 || wait < 1_000_000L) {
            requestFrame();
        } else {
            scheduled = DELAYED;
            clock.postFrameCallbackDelayed(this, wait / 1_000_000L);
        }
    }

    // Only native view state changes cross JNI here, independently of paints.
    private void present(float x, float y, float width, float height,
                         boolean canBack, boolean active, boolean fullscreen) {
        activity.playerFullscreen(fullscreen);
        activity.positionVideo(Math.round(x * density), Math.round(y * density),
                Math.round(width * density), Math.round(height * density));
        activity.setCanBack(canBack);
        if (hand != active) {
            hand = active;
            setPointerIcon(hand ? PointerIcon.getSystemIcon(activity, PointerIcon.TYPE_HAND) : null);
        }
    }

    @Override
    protected void onDraw(Canvas canvas) {
        if (bitmap != null) canvas.drawBitmap(bitmap, 0, 0, null);
    }

    private void cancelPointer() {
        if (pointer != MotionEvent.INVALID_POINTER_ID) {
            pointer = MotionEvent.INVALID_POINTER_ID;
            nativePointer(MotionEvent.ACTION_CANCEL, 0, 0, SystemClock.uptimeMillis() * 1_000_000L, 0, 0, 0, 0, 0);
            requestFrame();
        }
    }

    @Override
    public boolean onTouchEvent(MotionEvent event) {
        if (!running || !hasViewport()) return false;
        int action = event.getActionMasked();
        if (traceFrames && action == MotionEvent.ACTION_UP) {
            awaitSwap = true;
            traceUntilNanos = System.nanoTime() + 850_000_000L;
            Log.i("MiaoBiliLIM", "input_ns=" + event.getEventTime() * 1_000_000L);
        }
        if (action == MotionEvent.ACTION_DOWN) {
            cancelPointer();
            preferHighRefresh();
            pointer = event.getPointerId(0);
            downX = event.getX();
            downY = event.getY();
            tap = true;
        } else if (action == MotionEvent.ACTION_POINTER_DOWN) {
            tap = false;
            return true;
        } else if (action == MotionEvent.ACTION_POINTER_UP) {
            if (event.getPointerId(event.getActionIndex()) != pointer) return true;
            action = MotionEvent.ACTION_UP;
        }
        if (pointer == MotionEvent.INVALID_POINTER_ID) return true;
        int index = event.findPointerIndex(pointer);
        if (index < 0 || action == MotionEvent.ACTION_CANCEL) {
            cancelPointer();
            return true;
        }
        float x = event.getX(index), y = event.getY(index);
        if (tap && action != MotionEvent.ACTION_DOWN) {
            float dx = x - downX, dy = y - downY;
            if (dx * dx + dy * dy > tapSlopSquared) tap = false;
        }
        if (editor != null) editor.flush();
        nativePointer(action, x, y, event.getEventTime() * 1_000_000L, event.getDeviceId(),
                pointer, event.getToolType(index), event.getButtonState(), event.getPressure(index));
        if (action == MotionEvent.ACTION_UP) {
            if (tap) {
                performClick();
            }
            pointer = MotionEvent.INVALID_POINTER_ID;
        }
        requestFrame();
        return true;
    }

    @Override
    public boolean performClick() {
        boolean handled = super.performClick();
        // Touch already activated the hit target in pointer_up. A keyboard
        // or accessibility click instead activates LIM's focused control.
        return pointer != MotionEvent.INVALID_POINTER_ID || handled || key(KeyEvent.KEYCODE_ENTER, 0);
    }

    @Override
    public boolean onHoverEvent(MotionEvent event) {
        if (!running || !hasViewport() || pointer != MotionEvent.INVALID_POINTER_ID) return false;
        nativePointer(event.getActionMasked(), event.getX(), event.getY(), event.getEventTime() * 1_000_000L,
                event.getDeviceId(), event.getPointerId(0), event.getToolType(0), event.getButtonState(), event.getPressure());
        requestFrame();
        return true;
    }

    @Override
    public boolean onGenericMotionEvent(MotionEvent event) {
        if (running && hasViewport() && event.getActionMasked() == MotionEvent.ACTION_SCROLL) {
            nativePointer(MotionEvent.ACTION_HOVER_MOVE, event.getX(), event.getY(), event.getEventTime() * 1_000_000L,
                    event.getDeviceId(), event.getPointerId(0), event.getToolType(0), event.getButtonState(), event.getPressure());
            nativeWheel(-event.getAxisValue(MotionEvent.AXIS_VSCROLL) * wheelStep / density);
            requestFrame();
            return true;
        }
        return super.onGenericMotionEvent(event);
    }

    boolean key(int code, int modifiers) {
        if (editor != null) editor.flush();
        if (!running || !nativeKey(code, modifiers)) return false;
        requestFrame();
        return true;
    }

    private void correctEditor(long id, String value, int base, int extent, int start, int end) {
        if (editor != null && id == editor.connection)
            editor.correct(value, base, extent, start, end);
    }

    private final LimEditText.Sink edits = new LimEditText.Sink() {
        @Override public void changed(long id, String value, int base, int extent, int start, int end) {
            if (closed || editor == null || id != editor.connection) return;
            nativeReplaceText(id, value, base, extent, start, end);
            if (!flushingForFrame) requestFrame();
        }
        @Override public void focus(long id, boolean focused) {
            if (closed || editor == null || id != editor.connection) return;
            if (commentGrid) return;
            nativeEditorFocus(id, focused);
            requestFrame();
        }
    };

    void onKeyboardHidden() {
        if (commentGrid) return;
        // Dismiss the IME without submitting a query or throwing away a dialog draft.
        if (running && editor != null && editor.hasFocus() && hasWindowFocus()) {
            editor.flush();
            requestFocus();
        }
    }

    private LimEditText createEditor(long id, String initial, String hint, boolean search, boolean multiline) {
        LimEditText field = new LimEditText(activity, id);
        field.setBackground(null);
        field.setPadding(0, 0, 0, 0);
        field.setIncludeFontPadding(false);
        field.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        field.setInputType(InputType.TYPE_CLASS_TEXT | (multiline ? InputType.TYPE_TEXT_FLAG_MULTI_LINE : 0));
        field.setSingleLine(!multiline);
        field.setFilters(new InputFilter[]{new InputFilter.LengthFilter(65536)});
        field.setImeOptions((search ? EditorInfo.IME_ACTION_SEARCH :
                multiline ? EditorInfo.IME_ACTION_NONE : EditorInfo.IME_ACTION_DONE)
                | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN);
        field.setHint(hint);
        field.setOnEditorActionListener((view, action, event) -> {
            if (multiline && (event != null || action == EditorInfo.IME_ACTION_NONE)) return false;
            if (editor == field && (event == null || (event.getAction() == KeyEvent.ACTION_DOWN
                    && event.getRepeatCount() == 0))) {
                field.flush();
                key(KeyEvent.KEYCODE_ENTER, 0);
            }
            return true;
        });
        field.bind(initial, edits);
        return field;
    }

    // Leave the literal server tokens in the Editable. IME selection, copying
    // and restoring drafts keep the same UTF-16 offsets when the image arrives.
    private void decorateComment(String token, byte[] png) {
        if (editor == null || token.isEmpty()) return;
        Bitmap bitmap = BitmapFactory.decodeByteArray(png, 0, png.length);
        if (bitmap == null) return;
        Editable text = editor.getText();
        int side = Math.round(editor.getTextSize() * 1.25f);
        String value = text.toString();
        for (int i = value.indexOf(token); i >= 0; i = value.indexOf(token, i + token.length())) {
            int end = i + token.length();
            for (ImageSpan old : text.getSpans(i, end, ImageSpan.class)) text.removeSpan(old);
            BitmapDrawable icon = new BitmapDrawable(getResources(), bitmap);
            icon.setBounds(0, 0, side, side);
            text.setSpan(new ImageSpan(icon, ImageSpan.ALIGN_BOTTOM), i, end,
                    Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
    }

    // Only a new LIM connection seeds the Editable. Repainting the view,
    // moving a dialog or reflowing around the keyboard must not reset an IME.
    private void positionEditor(long id, String initial, String hint, float x, float y, float w, float h,
                                float textSize, float clipTop, float alpha, int ink, int muted,
                                boolean active, boolean search, boolean multiline,
                                boolean comment, boolean grid, boolean sending, int caret) {
        boolean wasGrid = commentGrid;
        commentGrid = grid;
        if (editor != null && id != editor.connection) {
            LimEditText old = editor;
            old.unbind();
            editor = null;
            if (!active) {
                keyboard.hideSoftInputFromWindow(getWindowToken(), 0);
                requestFocus();
            }
            removeView(old);
        }
        if (id == 0) return;
        int width = Math.max(1, Math.round(w * density)), height = Math.max(1, Math.round(h * density));
        boolean created = editor == null;
        if (created) {
            editor = createEditor(id, initial, hint, search, multiline);
            if (comment) {
                editor.setGravity(Gravity.START | Gravity.TOP);
                editor.setSelection(Math.min(caret, editor.length()));
                editor.setOnTouchListener((v, event) -> {
                    if (commentGrid && event.getActionMasked() == MotionEvent.ACTION_DOWN) {
                        nativeEditorFocus(id, true);
                        requestFrame();
                    }
                    return false;
                });
            }
            addView(editor, new LayoutParams(width, height));
        }
        LimEditText field = editor;
        field.setShowSoftInputOnFocus(!grid);
        if (comment) {
            field.setCursorVisible(!sending);
            if (grid && (!wasGrid || keyboardInset > 0))
                keyboard.hideSoftInputFromWindow(getWindowToken(), 0);
        }
        LayoutParams layout = (LayoutParams) field.getLayoutParams();
        if (layout.width != width || layout.height != height) {
            layout.width = width;
            layout.height = height;
            field.setLayoutParams(layout);
        }
        field.setAlpha(alpha);
        field.setTranslationX(x * density);
        field.setTranslationY(y * density);
        int top = Math.min(height, Math.max(0, Math.round((clipTop - y) * density)));
        if (top != 0) editorClip.set(0, top, width, height);
        field.setClipBounds(top == 0 ? null : editorClip);
        float pixels = textSize * density;
        if (field.getTextSize() != pixels) field.setTextSize(TypedValue.COMPLEX_UNIT_PX, pixels);
        if (created || editorInk != ink || editorMuted != muted) {
            editorInk = ink;
            editorMuted = muted;
            field.setTextColor(ink);
            field.setHintTextColor(muted);
            field.setHighlightColor((ink & 0x00ffffff) | 0x38000000);
        }
        if (active && (!field.hasFocus() || (wasGrid && !grid))) {
            field.requestFocus();
            if (grid) return;
            field.post(() -> {
                if (editor == field && !commentGrid && field.hasFocus() && running)
                    keyboard.showSoftInput(field, InputMethodManager.SHOW_IMPLICIT);
            });
        } else if (!active && field.hasFocus()) {
            requestFocus();
        }
    }
}
