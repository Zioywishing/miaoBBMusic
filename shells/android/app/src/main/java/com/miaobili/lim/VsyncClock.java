package com.miaobili.lim;

import android.os.Handler;
import android.os.HandlerThread;
import android.view.Choreographer;

import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicLong;

/**
 * Dedicated background Choreographer pacer for animations and incoming video frames.
 * Completely idle (0 wakeups) when neither continuous animations nor new video frames are pending.
 */
final class VsyncClock {
    private final Runnable onVsync;
    private final HandlerThread thread;
    private final Handler handler;
    private final AtomicBoolean frameRequested = new AtomicBoolean(false);
    private final AtomicLong pendingVsyncNanos = new AtomicLong(0L);
    private volatile boolean active;
    private volatile boolean closed;

    // Accessed strictly on the lim-vsync thread.
    private Choreographer choreographer;
    private boolean callbackPosted;

    private final Choreographer.FrameCallback frameCallback = new Choreographer.FrameCallback() {
        @Override
        public void doFrame(long frameTimeNanos) {
            callbackPosted = false;
            frameRequested.set(false);
            if (closed || !active) return;
            pendingVsyncNanos.set(frameTimeNanos);
            onVsync.run();
        }
    };

    private final Runnable scheduleOnThread = () -> {
        if (closed || !active) {
            frameRequested.set(false);
            return;
        }
        if (choreographer == null) {
            choreographer = Choreographer.getInstance();
        }
        if (!callbackPosted) {
            callbackPosted = true;
            choreographer.postFrameCallback(frameCallback);
        }
    };

    VsyncClock(Runnable onVsync) {
        this.onVsync = onVsync;
        this.thread = new HandlerThread("lim-vsync");
        this.thread.start();
        this.handler = new Handler(thread.getLooper());
        this.handler.post(() -> {
            if (!closed && choreographer == null) {
                choreographer = Choreographer.getInstance();
            }
        });
    }

    void start() {
        if (closed) return;
        active = true;
    }

    void stop() {
        active = false;
        pendingVsyncNanos.set(0L);
        frameRequested.set(false);
        if (closed) return;
        handler.post(() -> {
            if (!active && callbackPosted && choreographer != null) {
                choreographer.removeFrameCallback(frameCallback);
                callbackPosted = false;
            }
        });
    }

    void requestAnimationFrame() {
        requestFrame();
    }

    void requestVideoFrame() {
        requestFrame();
    }

    private void requestFrame() {
        if (closed || !active) return;
        if (frameRequested.compareAndSet(false, true)) {
            handler.post(scheduleOnThread);
        }
    }

    /** Consumes the most recent Vsync timestamp (CLOCK_MONOTONIC nanos), or 0 if not Vsync-triggered. */
    long consumeVsyncNanos() {
        return pendingVsyncNanos.getAndSet(0L);
    }

    void close() {
        if (closed) return;
        closed = true;
        active = false;
        pendingVsyncNanos.set(0L);
        frameRequested.set(false);
        handler.post(() -> {
            if (callbackPosted && choreographer != null) {
                choreographer.removeFrameCallback(frameCallback);
                callbackPosted = false;
            }
            choreographer = null;
            thread.quitSafely();
        });
    }
}
