package com.miaobili.lim;

import android.graphics.SurfaceTexture;
import android.opengl.EGL14;
import android.opengl.EGLContext;
import android.opengl.GLES11Ext;
import android.opengl.GLES30;
import android.os.Handler;
import android.os.HandlerThread;
import android.util.Log;
import android.view.Surface;

import java.util.concurrent.atomic.AtomicInteger;

/**
 * GL-thread Route B video importer: imports GL_TEXTURE_EXTERNAL_OES frames from Media3 / MbxFramePipe
 * into a 3-slot GL_TEXTURE_2D (GL_RGBA8) ring with glFenceSync GPU synchronization.
 *
 * Output rows follow standard OpenGL bottom-up order (matching Rust Skia SurfaceOrigin::BottomLeft).
 * OnFrameAvailable notifications run on a dedicated background HandlerThread, never on the UI MainLooper.
 */
final class VideoGlImporter {
    private static final String TAG = "MiaoBiliVideoGL";
    private static final int RING_SIZE = 3;
    private static final int MAX_DRAIN_FRAMES = 16;
    private static final long FENCE_WAIT_NS = 50_000_000L;

    // Oversized fullscreen triangle: p=(0,0) at bottom-left (-1,-1), p=(1,1) at top-right (+1,+1).
    // SurfaceTexture.getTransformMatrix maps traditional bottom-up OpenGL UV (s,t) into producer texels,
    // so writing to the FBO produces standard OpenGL bottom-up rows for Skia SurfaceOrigin::BottomLeft.
    private static final String VERTEX_SHADER =
            "#version 300 es\n"
            + "uniform mat4 uTexMatrix;\n"
            + "out highp vec2 vUv;\n"
            + "void main() {\n"
            + "    vec2 p = vec2((gl_VertexID << 1) & 2, gl_VertexID & 2);\n"
            + "    vUv = (uTexMatrix * vec4(p, 0.0, 1.0)).xy;\n"
            + "    gl_Position = vec4(2.0 * p - 1.0, 0.0, 1.0);\n"
            + "}\n";

    private static final String FRAGMENT_SHADER =
            "#version 300 es\n"
            + "#extension GL_OES_EGL_image_external_essl3 : require\n"
            + "precision highp float;\n"
            + "uniform samplerExternalOES uTex;\n"
            + "in highp vec2 vUv;\n"
            + "out vec4 fragColor;\n"
            + "void main() {\n"
            + "    fragColor = vec4(texture(uTex, vUv).rgb, 1.0);\n"
            + "}\n";

    interface SurfaceListener {
        void onVideoSurfaceCreated(Surface surface, int surfaceGen);
    }

    static final class FrameState {
        int texId;
        int width;
        int height;
        int generation;
        boolean updated;
        boolean glDirty;

        void set(int texId, int width, int height, int generation, boolean updated, boolean glDirty) {
            this.texId = texId;
            this.width = width;
            this.height = height;
            this.generation = generation;
            this.updated = updated;
            this.glDirty = glDirty;
        }
    }

    private static final class Slot {
        int texId;
        long fence;
    }

    private final SurfaceListener surfaceListener;
    private final Runnable onFrameAvailable;
    private final HandlerThread notifyThread;
    private final Handler notifyHandler;

    // Leaf lock guarding only SurfaceTexture defaultBufferSize updates and surface ref lifecycle.
    private final Object surfaceLock = new Object();
    private volatile SurfaceTexture surfaceTexture;
    private Surface surface;

    private final AtomicInteger pendingFrames = new AtomicInteger(0);
    private volatile int targetWidth;
    private volatile int targetHeight;
    private volatile boolean closed;

    // GL-thread-only fields.
    private final Slot[] ring = { new Slot(), new Slot(), new Slot() };
    private final float[] stMatrix = new float[16];
    private final int[] tmp = new int[1];
    private EGLContext ownerContext = EGL14.EGL_NO_CONTEXT;
    private boolean pendingGlReset;
    private boolean hasAcquiredFrame;
    private boolean awaitingNewFrameAfterClear;
    private long clearedFrameTimestamp;
    private int surfaceGeneration;
    private int maxTextureSize = 4096;
    private int program;
    private int uMatrixLoc = -1;
    private int uTexLoc = -1;
    private int fbo;
    private int vao;
    private int oesTexId;
    private int ringW;
    private int ringH;
    private int writeIndex = RING_SIZE - 1;
    private int currentSlotIndex = -1;
    private int currentTexId;
    private int currentW;
    private int currentH;

    VideoGlImporter(SurfaceListener surfaceListener, Runnable onFrameAvailable) {
        this.surfaceListener = surfaceListener;
        this.onFrameAvailable = onFrameAvailable;
        this.notifyThread = new HandlerThread("lim-video-notify");
        this.notifyThread.start();
        this.notifyHandler = new Handler(notifyThread.getLooper());
    }

    /** Called on the GL thread from LimGlView.onSurfaceCreated(). */
    void createOnGlThread() {
        // onSurfaceCreated runs on a newly created EGLContext (including after EGL_CONTEXT_LOST).
        // Never issue GLES delete/fence calls against handles or GLsync pointers from the old context.
        abandonOnContextLost();
        if (closed) return;

        EGLContext current = EGL14.eglGetCurrentContext();
        if (current == null || current.equals(EGL14.EGL_NO_CONTEXT)) {
            Log.w(TAG, "createOnGlThread called without a current EGLContext");
            return;
        }

        int gen = ++surfaceGeneration;
        GLES30.glGetIntegerv(GLES30.GL_MAX_TEXTURE_SIZE, tmp, 0);
        if (tmp[0] > 0) {
            maxTextureSize = tmp[0];
        }

        program = buildProgram();
        if (program == 0) {
            Log.e(TAG, "Failed to compile/link OES video importer shader");
            return;
        }
        ownerContext = current;
        uMatrixLoc = GLES30.glGetUniformLocation(program, "uTexMatrix");
        uTexLoc = GLES30.glGetUniformLocation(program, "uTex");

        GLES30.glGenFramebuffers(1, tmp, 0);
        fbo = tmp[0];

        GLES30.glGenVertexArrays(1, tmp, 0);
        vao = tmp[0];

        GLES30.glGenTextures(1, tmp, 0);
        oesTexId = tmp[0];
        GLES30.glActiveTexture(GLES30.GL_TEXTURE0);
        GLES30.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, oesTexId);
        GLES30.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_LINEAR);
        GLES30.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_LINEAR);
        GLES30.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_CLAMP_TO_EDGE);
        GLES30.glTexParameteri(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_CLAMP_TO_EDGE);
        GLES30.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, 0);
        pendingGlReset = true;

        SurfaceTexture st = new SurfaceTexture(oesTexId);
        int initW = targetWidth > 0 ? targetWidth : 1280;
        int initH = targetHeight > 0 ? targetHeight : 720;
        st.setDefaultBufferSize(initW, initH);
        st.setOnFrameAvailableListener(tex -> {
            if (closed || tex != surfaceTexture) return;
            pendingFrames.incrementAndGet();
            onFrameAvailable.run();
        }, notifyHandler);

        Surface surf = new Surface(st);
        synchronized (surfaceLock) {
            surfaceTexture = st;
            surface = surf;
        }

        pendingFrames.set(0);
        hasAcquiredFrame = false;
        awaitingNewFrameAfterClear = false;
        clearedFrameTimestamp = 0L;
        currentSlotIndex = -1;
        currentTexId = 0;
        currentW = 0;
        currentH = 0;

        surfaceListener.onVideoSurfaceCreated(surf, gen);
    }

    /**
     * Immediately updates SurfaceTexture defaultBufferSize (safe from UI thread via leaf lock)
     * so EGL producers such as MbxFramePipe query exact video dimensions without waiting.
     */
    void updateDefaultBufferSize(int width, int height) {
        if (width <= 0 || height <= 0) return;
        synchronized (surfaceLock) {
            if (surfaceTexture != null) {
                surfaceTexture.setDefaultBufferSize(width, height);
            }
        }
    }

    /**
     * Updates target import dimensions on the GL thread (FIFO-ordered after clearFrameOnGlThread).
     */
    void setTargetSizeOnGlThread(int width, int height) {
        if (width <= 0 || height <= 0) return;
        targetWidth = width;
        targetHeight = height;
        // If frame 0 arrived before onVideoSizeChanged delivered dimensions, trigger import now.
        if (pendingFrames.get() > 0 && !closed) {
            onFrameAvailable.run();
        }
    }

    /** Called on the GL thread when playback stops, switches media, or enters audio-only mode. */
    void clearFrameOnGlThread() {
        targetWidth = 0;
        targetHeight = 0;
        currentSlotIndex = -1;
        currentTexId = 0;
        currentW = 0;
        currentH = 0;
        int pending = pendingFrames.getAndSet(0);
        SurfaceTexture st = surfaceTexture;
        if (st != null && isOwnerContextCurrent()) {
            // Drain any unconsumed buffer(s) already sitting in SurfaceTexture's BufferQueue.
            // Clearing pendingFrames without calling updateTexImage() leaves mQueue non-empty,
            // causing subsequent MediaCodec queueBuffer() calls on this SurfaceTexture to
            // overwrite the queued slot (onFrameReplaced instead of onFrameAvailable), which
            // Android's JNISurfaceTextureContext ignores — permanently starving frame delivery.
            pendingGlReset = true;
            try {
                GLES30.glActiveTexture(GLES30.GL_TEXTURE0);
                drainSurfaceTexture(st, pending, true);
                if (hasAcquiredFrame) {
                    awaitingNewFrameAfterClear = true;
                    clearedFrameTimestamp = st.getTimestamp();
                }
            } catch (RuntimeException failure) {
                Log.w(TAG, "Video frame drain skipped", failure);
            } finally {
                GLES30.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, 0);
            }
        }
    }

    /**
     * Called on the GL thread immediately before nativeDraw().
     * Only executes OES -> GL_TEXTURE_2D blit when a new video frame has actually arrived.
     */
    void updateBeforeDraw(FrameState out) {
        boolean touchedGlState = pendingGlReset;
        pendingGlReset = false;

        SurfaceTexture st = surfaceTexture;
        if (st == null || program == 0 || fbo == 0) {
            out.set(0, 0, 0, surfaceGeneration, false, touchedGlState);
            return;
        }

        int tw = targetWidth;
        int th = targetHeight;
        boolean updated = false;

        // Short-circuit: if dimensions are not known yet, keep pendingFrames > 0 until setVideoSize().
        if (tw > 0 && th > 0 && tw <= maxTextureSize && th <= maxTextureSize
                && pendingFrames.get() > 0) {
            int pending = pendingFrames.getAndSet(0);
            touchedGlState = true;
            try {
                GLES30.glActiveTexture(GLES30.GL_TEXTURE0);
                drainSurfaceTexture(st, pending, false);
                if (awaitingNewFrameAfterClear) {
                    if (st.getTimestamp() == clearedFrameTimestamp) {
                        // Delayed onFrameAvailable from the outgoing track whose buffer was
                        // already drained by clearFrameOnGlThread(): do not blit its stale OES frame.
                        GLES30.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, 0);
                        out.set(currentTexId, currentW, currentH, surfaceGeneration, false, touchedGlState);
                        return;
                    }
                    awaitingNewFrameAfterClear = false;
                }
                st.getTransformMatrix(stMatrix);
                if (ensureRing(tw, th)) {
                    int nextIdx = (writeIndex + 1) % RING_SIZE;
                    Slot slot = ring[nextIdx];
                    waitAndDeleteFence(slot);
                    if (blitOesToSlot(slot, tw, th)) {
                        writeIndex = nextIdx;
                        currentSlotIndex = nextIdx;
                        currentTexId = slot.texId;
                        currentW = tw;
                        currentH = th;
                        updated = true;
                    }
                } else {
                    resetGlBindings();
                }
            } catch (RuntimeException failure) {
                Log.w(TAG, "Video frame import skipped", failure);
                resetGlBindings();
            }
        }

        out.set(currentTexId, currentW, currentH, surfaceGeneration, updated, touchedGlState);
    }

    /**
     * Called on the GL thread immediately after nativeDraw().
     * Only inserts a glFenceSync when this frame actually blitted and consumed a new video slot,
     * avoiding redundant fence allocations on paused or static-video UI frames.
     */
    void markFrameConsumedAfterDraw(boolean frameUpdated) {
        if (!frameUpdated) return;
        int idx = currentSlotIndex;
        if (idx < 0 || idx >= RING_SIZE) return;
        Slot slot = ring[idx];
        if (slot.texId == 0) return;
        if (!isOwnerContextCurrent()) {
            return;
        }
        if (slot.fence != 0L) {
            GLES30.glDeleteSync(slot.fence);
            slot.fence = 0L;
        }
        slot.fence = GLES30.glFenceSync(GLES30.GL_SYNC_GPU_COMMANDS_COMPLETE, 0);
    }

    /**
     * Discards all GL handles/fences WITHOUT issuing any GLES calls (safe when EGLContext is lost,
     * detached, or replaced by a new context) and releases Java Surface/SurfaceTexture objects.
     */
    void abandonOnContextLost() {
        pendingFrames.set(0);
        pendingGlReset = false;
        hasAcquiredFrame = false;
        awaitingNewFrameAfterClear = false;
        clearedFrameTimestamp = 0L;
        currentSlotIndex = -1;
        currentTexId = 0;
        currentW = 0;
        currentH = 0;
        for (int i = 0; i < RING_SIZE; i++) {
            ring[i].texId = 0;
            ring[i].fence = 0L;
        }
        ringW = 0;
        ringH = 0;
        writeIndex = RING_SIZE - 1;
        oesTexId = 0;
        fbo = 0;
        vao = 0;
        program = 0;
        uMatrixLoc = -1;
        uTexLoc = -1;
        ownerContext = EGL14.EGL_NO_CONTEXT;
        releaseJavaSurfaceObjects();
    }

    /** Called on the GL thread prior to EGL teardown (e.g. onPause while EGLContext is still current). */
    void releaseOnGlThread() {
        if (!isOwnerContextCurrent()) {
            abandonOnContextLost();
            return;
        }

        pendingFrames.set(0);
        pendingGlReset = false;
        hasAcquiredFrame = false;
        awaitingNewFrameAfterClear = false;
        clearedFrameTimestamp = 0L;
        currentSlotIndex = -1;
        currentTexId = 0;
        currentW = 0;
        currentH = 0;

        destroyRing();

        if (oesTexId != 0) {
            tmp[0] = oesTexId;
            GLES30.glDeleteTextures(1, tmp, 0);
            oesTexId = 0;
        }
        if (fbo != 0) {
            tmp[0] = fbo;
            GLES30.glDeleteFramebuffers(1, tmp, 0);
            fbo = 0;
        }
        if (vao != 0) {
            tmp[0] = vao;
            GLES30.glDeleteVertexArrays(1, tmp, 0);
            vao = 0;
        }
        if (program != 0) {
            GLES30.glDeleteProgram(program);
            program = 0;
            uMatrixLoc = -1;
            uTexLoc = -1;
        }
        ownerContext = EGL14.EGL_NO_CONTEXT;
        releaseJavaSurfaceObjects();
    }

    private boolean isOwnerContextCurrent() {
        EGLContext current = EGL14.eglGetCurrentContext();
        return current != null
                && !current.equals(EGL14.EGL_NO_CONTEXT)
                && ownerContext != null
                && !ownerContext.equals(EGL14.EGL_NO_CONTEXT)
                && current.equals(ownerContext);
    }

    /**
     * Advances SurfaceTexture through queued buffers on GLThread with GL_TEXTURE0 active.
     * When drainUntilIdle is true (clear path), keeps calling updateTexImage() until the
     * timestamp stops changing so BufferQueue's mQueue is guaranteed empty even if an
     * onFrameAvailable callback is still in flight on notifyHandler.
     */
    private void drainSurfaceTexture(SurfaceTexture st, int expectedCount, boolean drainUntilIdle) {
        int minCalls = Math.min(Math.max(1, expectedCount), MAX_DRAIN_FRAMES);
        int maxCalls = drainUntilIdle ? MAX_DRAIN_FRAMES : minCalls;
        long prevTs = st.getTimestamp();
        for (int i = 0; i < maxCalls; i++) {
            st.updateTexImage();
            long ts = st.getTimestamp();
            if (ts != prevTs) {
                hasAcquiredFrame = true;
                prevTs = ts;
            } else if (i + 1 >= minCalls) {
                break;
            }
        }
    }

    private void releaseJavaSurfaceObjects() {
        Surface oldSurface;
        SurfaceTexture oldSt;
        synchronized (surfaceLock) {
            oldSurface = surface;
            oldSt = surfaceTexture;
            surface = null;
            surfaceTexture = null;
        }
        if (oldSurface != null) {
            oldSurface.release();
        }
        if (oldSt != null) {
            oldSt.setOnFrameAvailableListener(null);
            oldSt.release();
        }
    }

    /** Stops the background notification thread on Activity destroy. */
    void close() {
        if (closed) return;
        closed = true;
        notifyThread.quitSafely();
    }

    private boolean ensureRing(int w, int h) {
        if (ringW == w && ringH == h && ring[0].texId != 0) {
            return true;
        }
        destroyRing();
        int[] ids = new int[RING_SIZE];
        GLES30.glGenTextures(RING_SIZE, ids, 0);
        for (int i = 0; i < RING_SIZE; i++) {
            if (ids[i] == 0) {
                GLES30.glDeleteTextures(RING_SIZE, ids, 0);
                return false;
            }
            GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, ids[i]);
            GLES30.glTexStorage2D(GLES30.GL_TEXTURE_2D, 1, GLES30.GL_RGBA8, w, h);
            GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MIN_FILTER, GLES30.GL_LINEAR);
            GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_MAG_FILTER, GLES30.GL_LINEAR);
            GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_S, GLES30.GL_CLAMP_TO_EDGE);
            GLES30.glTexParameteri(GLES30.GL_TEXTURE_2D, GLES30.GL_TEXTURE_WRAP_T, GLES30.GL_CLAMP_TO_EDGE);
            ring[i].texId = ids[i];
            ring[i].fence = 0L;
        }
        GLES30.glBindTexture(GLES30.GL_TEXTURE_2D, 0);
        ringW = w;
        ringH = h;
        writeIndex = RING_SIZE - 1;
        currentSlotIndex = -1;
        currentTexId = 0;
        currentW = 0;
        currentH = 0;
        return true;
    }

    private void destroyRing() {
        int[] ids = new int[RING_SIZE];
        int count = 0;
        for (int i = 0; i < RING_SIZE; i++) {
            Slot slot = ring[i];
            waitAndDeleteFence(slot);
            if (slot.texId != 0) {
                ids[count++] = slot.texId;
                slot.texId = 0;
            }
        }
        if (count > 0) {
            GLES30.glDeleteTextures(count, ids, 0);
        }
        ringW = 0;
        ringH = 0;
        writeIndex = RING_SIZE - 1;
    }

    private void waitAndDeleteFence(Slot slot) {
        if (slot.fence == 0L) return;
        GLES30.glClientWaitSync(slot.fence, GLES30.GL_SYNC_FLUSH_COMMANDS_BIT, FENCE_WAIT_NS);
        GLES30.glDeleteSync(slot.fence);
        slot.fence = 0L;
    }

    private boolean blitOesToSlot(Slot slot, int w, int h) {
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, fbo);
        GLES30.glFramebufferTexture2D(
                GLES30.GL_FRAMEBUFFER, GLES30.GL_COLOR_ATTACHMENT0,
                GLES30.GL_TEXTURE_2D, slot.texId, 0);
        if (GLES30.glCheckFramebufferStatus(GLES30.GL_FRAMEBUFFER) != GLES30.GL_FRAMEBUFFER_COMPLETE) {
            Log.w(TAG, "Video importer FBO incomplete");
            resetGlBindings();
            return false;
        }

        // Explicitly reset GL pipeline state to avoid interference from prior Skia Ganesh draws.
        GLES30.glDisable(GLES30.GL_SCISSOR_TEST);
        GLES30.glDisable(GLES30.GL_STENCIL_TEST);
        GLES30.glDisable(GLES30.GL_BLEND);
        GLES30.glDisable(GLES30.GL_DEPTH_TEST);
        GLES30.glDisable(GLES30.GL_CULL_FACE);
        GLES30.glColorMask(true, true, true, true);
        GLES30.glViewport(0, 0, w, h);

        GLES30.glBindVertexArray(vao);
        GLES30.glActiveTexture(GLES30.GL_TEXTURE0);
        GLES30.glBindSampler(0, 0);
        GLES30.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, oesTexId);

        GLES30.glUseProgram(program);
        if (uTexLoc >= 0) GLES30.glUniform1i(uTexLoc, 0);
        if (uMatrixLoc >= 0) GLES30.glUniformMatrix4fv(uMatrixLoc, 1, false, stMatrix, 0);

        GLES30.glDrawArrays(GLES30.GL_TRIANGLES, 0, 3);

        resetGlBindings();
        return true;
    }

    private void resetGlBindings() {
        GLES30.glBindTexture(GLES11Ext.GL_TEXTURE_EXTERNAL_OES, 0);
        GLES30.glUseProgram(0);
        GLES30.glBindVertexArray(0);
        if (fbo != 0) {
            GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, fbo);
            GLES30.glFramebufferTexture2D(
                    GLES30.GL_FRAMEBUFFER, GLES30.GL_COLOR_ATTACHMENT0,
                    GLES30.GL_TEXTURE_2D, 0, 0);
        }
        GLES30.glBindFramebuffer(GLES30.GL_FRAMEBUFFER, 0);
    }

    private int buildProgram() {
        int vs = compileShader(GLES30.GL_VERTEX_SHADER, VERTEX_SHADER);
        if (vs == 0) return 0;
        int fs = compileShader(GLES30.GL_FRAGMENT_SHADER, FRAGMENT_SHADER);
        if (fs == 0) {
            GLES30.glDeleteShader(vs);
            return 0;
        }
        int prog = GLES30.glCreateProgram();
        if (prog == 0) {
            GLES30.glDeleteShader(vs);
            GLES30.glDeleteShader(fs);
            return 0;
        }
        GLES30.glAttachShader(prog, vs);
        GLES30.glAttachShader(prog, fs);
        GLES30.glLinkProgram(prog);
        GLES30.glDeleteShader(vs);
        GLES30.glDeleteShader(fs);
        GLES30.glGetProgramiv(prog, GLES30.GL_LINK_STATUS, tmp, 0);
        if (tmp[0] == 0) {
            Log.e(TAG, "Program link error: " + GLES30.glGetProgramInfoLog(prog));
            GLES30.glDeleteProgram(prog);
            return 0;
        }
        return prog;
    }

    private int compileShader(int type, String source) {
        int shader = GLES30.glCreateShader(type);
        if (shader == 0) return 0;
        GLES30.glShaderSource(shader, source);
        GLES30.glCompileShader(shader);
        GLES30.glGetShaderiv(shader, GLES30.GL_COMPILE_STATUS, tmp, 0);
        if (tmp[0] == 0) {
            Log.e(TAG, "Shader compile error: " + GLES30.glGetShaderInfoLog(shader));
            GLES30.glDeleteShader(shader);
            return 0;
        }
        return shader;
    }
}
