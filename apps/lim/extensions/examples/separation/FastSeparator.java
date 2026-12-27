package dev.miaobili.separation;

import android.content.Context;
import android.content.res.AssetManager;
import android.os.Build;
import android.os.CancellationSignal;
import android.os.SystemClock;
import android.os.OperationCanceledException;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;

/**
 * Synchronous, thread-confined Fast FP32 engine. Use try-with-resources on a
 * background thread. No audio callback or client process owns a native handle.
 */
public final class FastSeparator implements AutoCloseable {
    // A rapid unbind/rebind can briefly leave a retiring Service in the same
    // process. Wait for its native destructor rather than doubling GPU memory.
    private static final Semaphore DEVICE = new Semaphore(1, true);
    private static final double RELATIVE_LIMIT = 1e-5;
    private final Thread owner = Thread.currentThread();
    private final AssetManager assets;
    private long handle;
    public final double prepareMs, readyMs;
    public final String cacheState;
    public final long cacheBytes;
    public final Check first;

    public static final class Check {
        public final double inferenceMs, relativeL2, maxAbs, poolMiB;
        private Check(double[] v) {
            inferenceMs = v[0];
            relativeL2 = v[1];
            maxAbs = v[2];
            poolMiB = v[3];
        }
    }

    public static final class Inaccurate extends IllegalStateException {
        public final Check check;
        private Inaccurate(Check value) {
            super("ACCURACY");
            check = value;
        }
    }

    public static final class Stems {
        public final int sampleRate;
        public final float[] vocals, instrumental;
        private Stems(int rate, int samples) {
            sampleRate = rate;
            vocals = new float[samples];
            instrumental = new float[samples];
        }
    }

    /** Includes a full comparison with the bundled reference before accepting PCM. */
    public FastSeparator(AssetManager assets, CancellationSignal cancel) {
        this(assets, null, cancel);
    }

    // Only the service can supply a cache location, never a Binder client.
    FastSeparator(Context context, CancellationSignal cancel) {
        this(context.getAssets(), context, cancel);
    }

    private static OpenClCache beginCache(Context context) {
        if (context == null) return null;
        try {
            // This APK ships one ABI. Include the runtime version and the
            // system image identity without logging either one.
            return OpenClCache.begin(context.getCacheDir(), nativeVersion(),
                    "arm64-v8a", Build.FINGERPRINT);
        } catch (RuntimeException | LinkageError unavailable) {
            return null;
        }
    }

    private FastSeparator(AssetManager assets, Context context, CancellationSignal cancel) {
        cancel.throwIfCanceled();
        this.assets = assets;
        long start = SystemClock.elapsedRealtimeNanos();
        System.loadLibrary("separation");
        try {
            while (!DEVICE.tryAcquire(25, TimeUnit.MILLISECONDS)) {
                cancel.throwIfCanceled();
                if (SystemClock.elapsedRealtimeNanos() - start > 25_000_000_000L)
                    throw new IllegalStateException("RETIRING");
            }
        } catch (InterruptedException stopped) {
            Thread.currentThread().interrupt();
            throw new OperationCanceledException();
        }
        try (OpenClCache cache = beginCache(context)) {
            cancel.throwIfCanceled();
            double opened;
            Check verified;
            String state = "off";
            try {
                handle = nativeOpen(assets, cache == null ? null : cache.path());
                opened = (SystemClock.elapsedRealtimeNanos() - start) / 1e6;
                verified = check(cancel);
            } catch (IllegalStateException rejected) {
                // This includes a wrong first inference. Destroy the candidate
                // before starting exactly one attempt with caching disabled.
                if (cache == null || !cache.supplied()) throw rejected;
                releaseHandle();
                cancel.throwIfCanceled();
                state = "fallback";
                handle = nativeOpen(assets, null);
                opened = (SystemClock.elapsedRealtimeNanos() - start) / 1e6;
                verified = check(cancel);
            }
            if (cache != null && !"fallback".equals(state) && nativeUpdateCache(handle)) {
                cancel.throwIfCanceled();
                state = cache.publish();
            }
            cancel.throwIfCanceled();
            first = verified;
            prepareMs = opened;
            readyMs = (SystemClock.elapsedRealtimeNanos() - start) / 1e6;
            cacheState = state;
            cacheBytes = cache == null ? 0 : cache.bytes();
        } catch (RuntimeException | Error failure) {
            try { releaseHandle(); }
            finally { DEVICE.release(); }
            throw failure;
        }
    }

    private void requireOwner() {
        if (Thread.currentThread() != owner) throw new IllegalStateException("WRONG_THREAD");
    }

    private void ready(CancellationSignal cancel) {
        requireOwner();
        if (handle == 0) throw new IllegalStateException("CLOSED");
        cancel.throwIfCanceled();
    }

    /** Timed inference includes copies and a finite-output check. Excludes reading test assets. */
    public Check check(CancellationSignal cancel) {
        ready(cancel);
        Check result = new Check(nativeCheck(handle, assets));
        cancel.throwIfCanceled();
        if (!(result.relativeL2 <= RELATIVE_LIMIT)) throw new Inaccurate(result);
        return result;
    }

    /**
     * One 1-frame to 5.78 s window of interleaved LR float PCM at 44100/48000 Hz.
     * Caller keeps input stable for the call and owns both returned arrays. No clipping.
     * Cancellation is cooperative before/after a synchronous GPU dispatch and within DSP.
     */
    public Stems separate(float[] pcm, int sampleRate, CancellationSignal cancel) {
        ready(cancel);
        if (sampleRate != 44100 && sampleRate != 48000)
            throw new IllegalArgumentException("SAMPLE_RATE");
        if (pcm == null || pcm.length == 0 || pcm.length % 2 != 0
                || pcm.length / 2 > sampleRate * 578 / 100)
            throw new IllegalArgumentException("WINDOW_LENGTH");
        Stems out = new Stems(sampleRate, pcm.length);
        nativeWindow(handle, pcm, sampleRate, out.vocals, out.instrumental, cancel);
        cancel.throwIfCanceled();
        return out;
    }

    private void releaseHandle() {
        long current = handle;
        handle = 0;
        if (current != 0) nativeClose(current);
    }

    @Override public void close() {
        requireOwner();
        if (handle == 0) return;
        try { releaseHandle(); }
        finally { DEVICE.release(); }
    }

    private static native String nativeVersion();
    private static native long nativeOpen(AssetManager assets, String cachePath);
    private static native boolean nativeUpdateCache(long handle);
    private static native double[] nativeCheck(long handle, AssetManager assets);
    private static native void nativeWindow(long handle, float[] pcm, int rate,
            float[] vocals, float[] instrumental, CancellationSignal cancel);
    private static native void nativeClose(long handle);
}
