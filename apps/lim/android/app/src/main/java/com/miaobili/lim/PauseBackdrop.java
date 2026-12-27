package com.miaobili.lim;

import android.graphics.Bitmap;
import android.graphics.Canvas;
import android.graphics.Color;
import android.graphics.Paint;
import android.graphics.Rect;
import android.graphics.SurfaceTexture;
import android.os.Handler;
import android.os.Looper;
import android.view.PixelCopy;
import android.view.Surface;
import android.view.TextureView;

import java.nio.ByteBuffer;

/** Unrefracted video pixels, in presentation space, underneath the maximum
 * spring extent. Never resize this crop to match an animated lens. */
final class PauseBackdrop {
    private final Handler main = new Handler(Looper.getMainLooper());
    private final Paint sampling = new Paint(Paint.FILTER_BITMAP_FLAG);
    private SurfaceTexture source;
    private int side, width, height, videoWidth, videoHeight;
    private boolean flip, pending, fallback;
    private long timestamp = Long.MIN_VALUE;
    private int generation;
    private Bitmap pixels;
    private ByteBuffer rgba;
    private byte[] ready;

    void reset() {
        generation++;
        source = null;
        ready = null;
        rgba = null;
        pixels = null;
        pending = fallback = false;
        timestamp = Long.MIN_VALUE;
    }

    byte[] sample(TextureView view, int edge, int w, int h, int vw, int vh, boolean mirror) {
        SurfaceTexture current = view.getSurfaceTexture();
        if (current == null || edge <= 0 || w <= 0 || h <= 0) return null;
        if (source != current || side != edge || width != w || height != h
                || flip != mirror || videoWidth != vw || videoHeight != vh) {
            reset();
            source = current;
            side = edge;
            width = w;
            height = h;
            videoWidth = vw;
            videoHeight = vh;
            flip = mirror;
            pixels = Bitmap.createBitmap(edge, edge, Bitmap.Config.ARGB_8888);
            rgba = ByteBuffer.allocate(pixels.getByteCount());
        }
        long time = current.getTimestamp();
        byte[] result = ready;
        ready = null;
        if (pending || timestamp == time) return result;
        timestamp = time;
        if (fallback || vw <= 0 || vh <= 0) {
            // Some producers do not support PixelCopy. Sample the actual
            // decoded image, including letterboxing, without a thumbnail.
            Bitmap frame = view.getBitmap(vw > 0 ? vw : view.getWidth(), vh > 0 ? vh : view.getHeight());
            if (frame == null) { timestamp = Long.MIN_VALUE; return result; }
            try {
                return project(frame, 0, 0, frame.getWidth(), frame.getHeight());
            } finally { frame.recycle(); }
        }
        int halfX = (int) Math.ceil(.5 * edge * vw / w) + 2;
        int halfY = (int) Math.ceil(.5 * edge * vh / h) + 2;
        Rect crop = new Rect(Math.max(0, vw / 2 - halfX), Math.max(0, vh / 2 - halfY),
                Math.min(vw, (vw + 1) / 2 + halfX), Math.min(vh, (vh + 1) / 2 + halfY));
        Bitmap part = Bitmap.createBitmap(crop.width(), crop.height(), Bitmap.Config.ARGB_8888);
        int request = generation;
        Surface surface = new Surface(current);
        pending = true;
        try {
            PixelCopy.request(surface, crop, part, code -> {
                try {
                    if (request != generation) return;
                    pending = false;
                    if (code == PixelCopy.SUCCESS) {
                        ready = project(part, crop.left, crop.top, vw, vh);
                    } else {
                        fallback = true;
                        timestamp = Long.MIN_VALUE;
                    }
                } finally {
                    surface.release();
                    part.recycle();
                }
            }, main);
        } catch (IllegalArgumentException unavailable) {
            surface.release();
            part.recycle();
            pending = false;
            fallback = true;
            timestamp = Long.MIN_VALUE;
        }
        return result;
    }

    private byte[] project(Bitmap src, int left, int top, int vw, int vh) {
        Canvas canvas = new Canvas(pixels);
        canvas.drawColor(Color.BLACK);
        canvas.translate(side * .5f, side * .5f);
        canvas.scale((flip ? -width : width) / (float) vw, height / (float) vh);
        canvas.drawBitmap(src, left - vw * .5f, top - vh * .5f, sampling);
        rgba.rewind();
        pixels.copyPixelsToBuffer(rgba);
        return rgba.array();
    }
}
