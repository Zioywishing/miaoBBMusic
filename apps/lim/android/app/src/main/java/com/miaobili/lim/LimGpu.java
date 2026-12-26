package com.miaobili.lim;

import android.graphics.SurfaceTexture;
import android.opengl.EGLConfig;
import android.opengl.EGLContext;
import android.opengl.EGLDisplay;
import android.opengl.EGLSurface;
import android.opengl.GLES20;
import android.util.Log;
import android.view.Surface;

import static android.opengl.EGL14.*;

/** One Activity-looper EGL window for the transparent LIM layer. */
final class LimGpu implements AutoCloseable {
    private static native void nativeAttach(int width, int height, int samples, int stencil);
    private static native void nativeDetach(boolean current);

    private static final int EGL_OPENGL_ES3_BIT_KHR = 0x0040;
    private static boolean logged;
    private EGLDisplay display = EGL_NO_DISPLAY;
    private EGLContext context = EGL_NO_CONTEXT;
    private EGLSurface window = EGL_NO_SURFACE;
    private Surface surface;
    private boolean initialized, attached, lost;
    private int width, height;

    boolean matches(int w, int h) {
        return attached && width == w && height == h;
    }

    private void check(boolean ok, String stage) {
        if (ok) return;
        int error = eglGetError();
        lost |= error == EGL_CONTEXT_LOST;
        throw new IllegalStateException(stage + " EGL 0x" + Integer.toHexString(error));
    }

    private EGLConfig createContext(int version) {
        int[] attributes = {
                EGL_SURFACE_TYPE, EGL_WINDOW_BIT,
                EGL_RENDERABLE_TYPE, version == 3 ? EGL_OPENGL_ES3_BIT_KHR : EGL_OPENGL_ES2_BIT,
                EGL_RED_SIZE, 8, EGL_GREEN_SIZE, 8, EGL_BLUE_SIZE, 8, EGL_ALPHA_SIZE, 8,
                EGL_STENCIL_SIZE, 8, EGL_DEPTH_SIZE, 0, EGL_SAMPLE_BUFFERS, 0, EGL_NONE
        };
        EGLConfig[] choices = new EGLConfig[1];
        int[] count = new int[1];
        if (!eglChooseConfig(display, attributes, 0, choices, 0, 1, count, 0)
                || count[0] == 0) return null;
        context = eglCreateContext(display, choices[0], EGL_NO_CONTEXT,
                new int[]{EGL_CONTEXT_CLIENT_VERSION, version, EGL_NONE}, 0);
        return EGL_NO_CONTEXT.equals(context) ? null : choices[0];
    }

    void open(SurfaceTexture texture, int w, int h) {
        display = eglGetDisplay(EGL_DEFAULT_DISPLAY);
        check(!EGL_NO_DISPLAY.equals(display), "display");
        initialized = eglInitialize(display, null, 0, null, 0);
        check(initialized, "initialize");
        int version = 3;
        EGLConfig config = createContext(version);
        if (config == null) {
            eglGetError();
            version = 2;
            config = createContext(version);
        }
        check(config != null, "context");
        texture.setDefaultBufferSize(w, h);
        surface = new Surface(texture);
        window = eglCreateWindowSurface(display, config, surface, new int[]{EGL_NONE}, 0);
        check(!EGL_NO_SURFACE.equals(window), "window");
        check(eglMakeCurrent(display, window, window, context), "make current");
        // Choreographer paces submissions. Never wait for a second vsync here.
        eglSwapInterval(display, 0);
        int[] value = new int[1];
        check(eglQuerySurface(display, window, EGL_WIDTH, value, 0), "width");
        width = value[0];
        check(eglQuerySurface(display, window, EGL_HEIGHT, value, 0), "height");
        height = value[0];
        if (width != w || height != h) throw new IllegalStateException("EGL size mismatch");
        GLES20.glGetIntegerv(GLES20.GL_SAMPLES, value, 0);
        int samples = value[0];
        GLES20.glGetIntegerv(GLES20.GL_STENCIL_BITS, value, 0);
        int stencil = value[0];
        GLES20.glGetIntegerv(GLES20.GL_ALPHA_BITS, value, 0);
        if (value[0] != 8 || stencil < 8) throw new IllegalStateException("EGL framebuffer format");
        nativeAttach(width, height, samples, stencil);
        attached = true;
        if (!logged) {
            logged = true;
            Log.i("MiaoBiliLIM", "gpu=Ganesh GLES" + version
                    + " renderer=" + GLES20.glGetString(GLES20.GL_RENDERER)
                    + " RGBA8 stencil=" + stencil + " samples=" + samples);
        }
    }

    void present() {
        check(eglSwapBuffers(display, window), "swap");
    }

    @Override
    public void close() {
        try {
            if (attached) {
                attached = false;
                nativeDetach(!lost && eglMakeCurrent(display, window, window, context));
            }
        } finally {
            if (initialized) {
                if (!EGL_NO_CONTEXT.equals(context) && context.equals(eglGetCurrentContext())) {
                    eglMakeCurrent(display, EGL_NO_SURFACE, EGL_NO_SURFACE, EGL_NO_CONTEXT);
                }
                if (!EGL_NO_SURFACE.equals(window)) eglDestroySurface(display, window);
                if (!EGL_NO_CONTEXT.equals(context)) eglDestroyContext(display, context);
                eglTerminate(display);
                initialized = false;
            }
            if (surface != null) surface.release();
            surface = null;
        }
    }
}
