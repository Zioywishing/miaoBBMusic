package com.miaobili.lim;

import android.graphics.Bitmap;
import android.graphics.ColorSpace;
import android.graphics.ImageDecoder;
import android.os.Build;
import android.util.Log;

import java.nio.ByteBuffer;
import java.nio.ByteOrder;

/**
 * Platform-native AVIF decoder backed by Android 12+ (API 31+) ImageDecoder.
 *
 * Called exclusively from Rust background blocking decoder threads via JNI:
 * zero UI-thread interaction, zero application locks, zero extra APK binary size.
 */
final class LimImageDecoder {
    private static final String TAG = "LimImageDecoder";
    private static final int MAX_DIM = 8192;
    private static final long MAX_PIXELS = 4096L * 2160L;

    private LimImageDecoder() {}

    static boolean supportsAvif() {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.S;
    }

    /**
     * Decodes an encoded AVIF image into a packed byte buffer:
     * `[width: u32 BE][height: u32 BE][premultiplied sRGB RGBA_8888 pixels...]`.
     * Returns `null` on unsupported API levels, malformed streams, or OOM.
     */
    static byte[] decodeAvif(byte[] encoded, int maxEdge) {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.S
                || encoded == null
                || encoded.length < 12) {
            return null;
        }
        Bitmap bitmap = null;
        try {
            ImageDecoder.Source source = ImageDecoder.createSource(ByteBuffer.wrap(encoded));
            final int clampedEdge = Math.max(1, Math.min(maxEdge, MAX_DIM));
            bitmap = ImageDecoder.decodeBitmap(source, (decoder, info, src) -> {
                int width = info.getSize().getWidth();
                int height = info.getSize().getHeight();
                if (width <= 0
                        || height <= 0
                        || width > MAX_DIM
                        || height > MAX_DIM
                        || (long) width * (long) height > MAX_PIXELS) {
                    throw new IllegalArgumentException(
                            "unsupported AVIF dimensions " + width + "x" + height);
                }
                decoder.setAllocator(ImageDecoder.ALLOCATOR_SOFTWARE);
                decoder.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB));
                int edge = Math.max(width, height);
                if (edge > clampedEdge) {
                    float scale = (float) clampedEdge / (float) edge;
                    int targetW = Math.max(1, Math.round(width * scale));
                    int targetH = Math.max(1, Math.round(height * scale));
                    decoder.setTargetSize(targetW, targetH);
                }
            });
            if (bitmap == null) {
                return null;
            }
            if (bitmap.getConfig() != Bitmap.Config.ARGB_8888) {
                Bitmap converted = bitmap.copy(Bitmap.Config.ARGB_8888, false);
                bitmap.recycle();
                bitmap = converted;
                if (bitmap == null) {
                    return null;
                }
            }
            if (!bitmap.isPremultiplied()) {
                bitmap.setPremultiplied(true);
            }
            int width = bitmap.getWidth();
            int height = bitmap.getHeight();
            long pixelBytesLong = (long) width * (long) height * 4L;
            if (width <= 0 || height <= 0 || pixelBytesLong > 40L * 1024L * 1024L) {
                return null;
            }
            int pixelBytes = (int) pixelBytesLong;
            byte[] out = new byte[8 + pixelBytes];
            ByteBuffer buf = ByteBuffer.wrap(out);
            buf.order(ByteOrder.BIG_ENDIAN);
            buf.putInt(width);
            buf.putInt(height);
            bitmap.copyPixelsToBuffer(buf);
            return out;
        } catch (Throwable error) {
            Log.w(TAG, "AVIF decode failed: " + error.getMessage());
            return null;
        } finally {
            if (bitmap != null && !bitmap.isRecycled()) {
                bitmap.recycle();
            }
        }
    }
}
