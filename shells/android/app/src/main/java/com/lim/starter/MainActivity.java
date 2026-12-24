package com.lim.starter;

import android.app.Activity;
import android.graphics.Insets;
import android.opengl.GLSurfaceView;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.view.MotionEvent;
import android.view.WindowInsets;
import javax.microedition.khronos.egl.EGLConfig;
import javax.microedition.khronos.opengles.GL10;

public final class MainActivity extends Activity implements GLSurfaceView.Renderer {
    static { System.loadLibrary("starter"); }
    private static native int resize(int width, int height, float dpr, boolean reduced);
    private static native int setInsets(
            float padTop, float padRight, float padBottom, float padLeft, float imeBottom);
    private static native int draw(float dt);
    private static native int asyncTick(long nowNs);
    private static native long nextWakeupMs();
    private static native int ownsBack();
    private static native int backRequested();
    private static native int pointer(int phase, int kind, int id, double x, double y, double ms);
    private static native int reset(boolean close);

    private GLSurfaceView view;
    private Handler mainHandler;
    private long last;
    private boolean ready;
    private volatile boolean appOwnsBack;

    private final Runnable wakeupTick = () -> {
        if (view != null && ready) {
            view.queueEvent(() -> {
                if (!ready) return;
                boolean redraw = check(asyncTick(System.nanoTime())) != 0;
                refreshBackOwnership();
                if (redraw) {
                    view.requestRender();
                } else {
                    scheduleNextWakeup();
                }
            });
        }
    };

    private static int check(int status) {
        if (status < 0) throw new IllegalStateException("LIM native callback failed");
        return status;
    }

    private static int toolKind(MotionEvent event, int index) {
        switch (event.getToolType(index)) {
            case MotionEvent.TOOL_TYPE_MOUSE: return 1;
            case MotionEvent.TOOL_TYPE_STYLUS:
            case MotionEvent.TOOL_TYPE_ERASER: return 2;
            default: return 0;
        }
    }

    private void refreshBackOwnership() {
        appOwnsBack = ownsBack() != 0;
    }

    private void scheduleNextWakeup() {
        long delayMs = nextWakeupMs();
        mainHandler.removeCallbacks(wakeupTick);
        if (delayMs >= 0) {
            mainHandler.postDelayed(wakeupTick, delayMs);
        }
    }

    @Override public void onCreate(Bundle state) {
        super.onCreate(state);
        mainHandler = new Handler(Looper.getMainLooper());
        view = new GLSurfaceView(this);
        view.setEGLContextClientVersion(3);
        view.setEGLConfigChooser(8, 8, 8, 8, 0, 8);
        view.setRenderer(this);
        view.setRenderMode(GLSurfaceView.RENDERMODE_WHEN_DIRTY);
        view.setOnApplyWindowInsetsListener((v, insets) -> {
            float dpr = getResources().getDisplayMetrics().density;
            if (dpr <= 0f) dpr = 1f;
            float top = 0f, right = 0f, bottom = 0f, left = 0f, ime = 0f;
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
                Insets bars = insets.getInsets(
                        WindowInsets.Type.systemBars() | WindowInsets.Type.displayCutout());
                Insets imeInsets = insets.getInsets(WindowInsets.Type.ime());
                top = bars.top / dpr;
                right = bars.right / dpr;
                bottom = bars.bottom / dpr;
                left = bars.left / dpr;
                ime = imeInsets.bottom / dpr;
            }
            final float ft = top, fr = right, fb = bottom, fl = left, fi = ime;
            view.queueEvent(() -> {
                if (ready) {
                    check(setInsets(ft, fr, fb, fl, fi));
                    view.requestRender();
                }
            });
            return insets;
        });
        view.setOnTouchListener((v, event) -> {
            int action = event.getActionMasked();
            switch (action) {
                case MotionEvent.ACTION_DOWN:
                case MotionEvent.ACTION_POINTER_DOWN:
                    send(event, event.getActionIndex(), 0);
                    break;
                case MotionEvent.ACTION_UP:
                case MotionEvent.ACTION_POINTER_UP: {
                    boolean cancelled = Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU
                            && (event.getFlags() & MotionEvent.FLAG_CANCELED) != 0;
                    send(event, event.getActionIndex(), cancelled ? 3 : 1);
                    break;
                }
                case MotionEvent.ACTION_MOVE:
                case MotionEvent.ACTION_CANCEL:
                    for (int i = 0; i < event.getPointerCount(); i++)
                        send(event, i, action == MotionEvent.ACTION_MOVE ? 2 : 3);
                    break;
                default: return false;
            }
            return true;
        });
        setContentView(view);
        view.requestApplyInsets();
    }

    @SuppressWarnings("deprecation")
    @Override public void onBackPressed() {
        if (appOwnsBack && ready) {
            view.queueEvent(() -> {
                if (!ready) return;
                check(backRequested());
                refreshBackOwnership();
                view.requestRender();
            });
            return;
        }
        super.onBackPressed();
    }

    private void send(MotionEvent event, int index, int phase) {
        int kind = toolKind(event, index);
        int id = event.getPointerId(index);
        double x = event.getX(index), y = event.getY(index), ms = event.getEventTime();
        view.queueEvent(() -> {
            if (ready) {
                check(pointer(phase, kind, id, x, y, ms));
                refreshBackOwnership();
                view.requestRender();
            }
        });
    }

    @Override public void onSurfaceCreated(GL10 gl, EGLConfig config) {
        ready = false;
        check(reset(false));
        last = 0;
    }

    @Override public void onSurfaceChanged(GL10 gl, int w, int h) {
        check(resize(w, h, getResources().getDisplayMetrics().density,
                !android.animation.ValueAnimator.areAnimatorsEnabled()));
        ready = true;
        refreshBackOwnership();
        scheduleNextWakeup();
    }

    @Override public void onDrawFrame(GL10 gl) {
        long now = System.nanoTime();
        boolean active = check(draw(last == 0 ? 0 : (now - last) * 1e-9f)) != 0;
        last = active ? now : 0;
        refreshBackOwnership();
        if (active) {
            view.requestRender();
        } else {
            scheduleNextWakeup();
        }
    }

    @Override protected void onPause() {
        mainHandler.removeCallbacks(wakeupTick);
        view.onPause();
        super.onPause();
    }

    @Override protected void onResume() {
        super.onResume();
        view.onResume();
    }

    @Override protected void onDestroy() {
        mainHandler.removeCallbacks(wakeupTick);
        view.queueEvent(() -> check(reset(true)));
        super.onDestroy();
    }
}
