package com.miaobili.lim;

import android.os.CancellationSignal;
import android.util.Log;
import androidx.media3.common.util.UnstableApi;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.locks.LockSupport;

/** UI-owned lifecycle. The playback thread only reads the current session and published windows. */
@UnstableApi
final class StemMixer {
    private static final ExecutorService CANCEL = Executors.newSingleThreadExecutor(
            r -> new Thread(r, "LIM stem cancellation"));
    private final ExecutorService worker = Executors.newSingleThreadExecutor(
            r -> new Thread(r, "LIM stem decoder"));
    private final boolean trace;
    private String source;
    volatile Session current;

    StemMixer(boolean trace) { this.trace = trace; }

    void source(String next) {
        reset();
        source = next;
    }

    void reset() {
        Session old = current;
        current = null;
        if (old == null) return;
        old.stopped = true;
        old.extension.windowStats = "";
        LockSupport.unpark(old.thread);
        CANCEL.execute(() -> {
            old.cancel.cancel();
            StemDecoder decoder = old.decoder;
            if (decoder != null) decoder.abort();
        });
    }

    void release() {
        source(null);
        worker.shutdown();
    }

    // READY is asynchronous. Recheck it from snapshot(), including while paused.
    void tick(ExtensionAudio extension, long positionMs, long durationMs, boolean playing, float speed) {
        if (source == null || extension == null || !extension.supportsWindows()) {
            if (current != null) reset();
            return;
        }
        Session s = current;
        long positionUs = Math.max(0, positionMs) * 1000;
        // If the listener paused before the first look-ahead window, prepare
        // the current passage instead of leaving a hole when playback resumes.
        if (s != null && (s.extension != extension || (s.playing && !playing
                && s.firstTargetUs > positionUs + 100_000 && s.mix.processed == 0))) {
            reset();
            s = null;
        }
        if (s == null) {
            s = new Session(extension, source, trace);
            s.update(positionUs, durationMs, playing, speed);
            current = s;
            worker.execute(s);
        } else {
            s.update(positionUs, durationMs, playing, speed);
        }
        s.report();
    }

    static final class Session implements Runnable {
        final ExtensionAudio extension;
        final StemMix mix = new StemMix();
        final CancellationSignal cancel = new CancellationSignal();
        final String source;
        final boolean trace;
        ByteBuffer scratch; // Allocated before publication, exclusively used by StemSink.
        volatile boolean stopped, playing, unsupported;
        volatile long submittedUs, positionUs, durationUs, firstTargetUs;
        volatile float speed;
        volatile Thread thread;
        volatile StemDecoder decoder;
        // Explicit SKIP may span an entire silent passage. Bound only failed
        // attempts. A new source or seek creates a fresh session and budget.
        private static final int MAX_UNAVAILABLE = 3;
        volatile int windowsReady, windowsSkipped, windowErrors;
        private int consecutiveUnavailable;
        volatile String phase = "正在准备人声模型";
        private long lastReport, lastTrace, lastProcessed;
        private int lastSkipped, lastErrors;
        private String lastPhase;
        private String stage = "prepare"; // Only fixed, non-media diagnostic labels.

        Session(ExtensionAudio extension, String source, boolean trace) {
            this.extension = extension;
            this.source = source;
            this.trace = trace;
        }

        void update(long position, long durationMs, boolean active, float rate) {
            boolean wake = playing != active || speed != rate;
            positionUs = position;
            durationUs = durationMs > 0 ? durationMs * 1000 : 0;
            speed = rate;
            playing = active;
            if (wake) LockSupport.unpark(thread);
        }

        private long cursor() {
            return playing ? Math.max(positionUs, submittedUs) : positionUs;
        }

        private long target() {
            long now = cursor();
            if (!playing) return now;
            long lead = (long) (3_600_000 * speed);
            long end = durationUs;
            return end > 0 ? Math.max(now, Math.min(now + lead, end - 3_000_000)) : now + lead;
        }

        boolean active() {
            return !stopped && extension.supportsWindows();
        }

        private void log(String event, long nanos) {
            if (trace) Log.i("MiaoBiliLIM", "stem_" + event + "_ms=" + nanos / 1_000_000
                    + " windowsReady=" + windowsReady + " processedFrames=" + mix.processed
                    + " changedFrames=" + mix.changed);
        }

        // Only the UI publishes JSON to the currently attached extension.
        void report() {
            long now = System.nanoTime();
            String state = unsupported ? "音频格式暂不支持，使用原音" : phase;
            long processed = mix.processed;
            if (state.equals(lastPhase) && windowsSkipped == lastSkipped && windowErrors == lastErrors
                    && (processed == lastProcessed
                    || now - lastReport < 300_000_000L)) return;
            lastReport = now;
            lastPhase = state;
            lastProcessed = processed;
            lastSkipped = windowsSkipped;
            lastErrors = windowErrors;
            extension.windowStats = ",\"windowState\":\"" + state + "\",\"processedFrames\":"
                    + processed + ",\"changedFrames\":" + mix.changed + ",\"windowsReady\":" + windowsReady
                    + ",\"windowsSkipped\":" + windowsSkipped + ",\"windowErrors\":" + windowErrors;
            if (trace && processed > 0 && now - lastTrace > 2_000_000_000L) {
                lastTrace = now;
                Log.i("MiaoBiliLIM", "stem_mix windowsReady=" + windowsReady
                        + " processedFrames=" + processed + " changedFrames=" + mix.changed);
            }
        }

        @Override public void run() {
            thread = Thread.currentThread();
            long start = System.nanoTime();
            try {
                if (!active()) return;
                extension.prepareWindows(cancel);
                if (!active()) return;
                log("prepare", System.nanoTime() - start);
                stage = "decode";
                scratch = ByteBuffer.allocateDirect(256 * 1024).order(ByteOrder.LITTLE_ENDIAN);
                firstTargetUs = target();
                long next = firstTargetUs;
                int retries = 0;
                while (active() && !unsupported) {
                    try (StemDecoder reader = new StemDecoder(source, next, cancel)) {
                        decoder = reader;
                        if (process(reader)) return;
                    } catch (IOException failedRead) {
                        if (!stage.equals("decode") || retries++ >= 1 || !active()) throw failedRead;
                        phase = "重新读取音频";
                    } finally {
                        decoder = null;
                    }
                    next = target();
                    StemMix.Window[] cached = mix.windows;
                    if (cached.length > 0) {
                        StemMix.Window last = cached[cached.length - 1];
                        next = Math.max(next, StemMix.timeUs(last.end, last.rate) - 200_000);
                    }
                }
            } catch (UnsupportedOperationException unsupportedFormat) {
                if (!stopped && stage.equals("separate")) windowErrors++;
                phase = "音频格式暂不支持，使用原音";
            } catch (Exception | LinkageError failure) {
                if (!stopped && stage.equals("separate")) windowErrors++;
                if (stage.equals("prepare")) phase = "模型准备失败，使用原音";
                else if (stage.equals("decode")) phase = "提前解码失败，使用原音";
                else phase = "人声分离失败，使用原音";
                if (!stopped) log(stage + "_failed", System.nanoTime() - start);
            } catch (OutOfMemoryError exhausted) {
                if (!stopped && stage.equals("separate")) windowErrors++;
                mix.windows = StemMix.EMPTY;
                phase = "分离内存不足，使用原音";
            } finally {
                thread = null;
                if (!stopped) log("finished", System.nanoTime() - start);
            }
        }

        // False requests a fresh seek when inference cannot keep up at high speeds.
        private boolean process(StemDecoder reader) throws Exception {
            while (active() && !unsupported) {
                stage = "decode";
                long decodeStarted = System.nanoTime();
                if (windowsReady == 0) phase = "正在提前解码";
                float[] stereo = reader.next();
                if (stereo == null) {
                    phase = windowsReady > 0 ? "已分离至结尾"
                            : windowsSkipped > 0 ? "已使用原音播放" : "没有可分离的音频";
                    return true;
                }
                if (!active() || unsupported) return true;
                log("decode", System.nanoTime() - decodeStarted);
                if (windowsReady == 0) phase = "正在分离首段人声";
                stage = "separate";
                long started = System.nanoTime();
                try {
                    float[] voice = extension.separateWindow(stereo, reader.rate,
                            StemMix.timeUs(reader.startFrame, reader.rate), cancel);
                    if (!active()) return true;
                    if (voice == null) throw new IllegalStateException("Missing output");
                    consecutiveUnavailable = 0;
                    if (voice.length == 0) {
                        // No cache entry for this interval. StemMix plays dry
                        // samples and fades into the next available window.
                        windowsSkipped++;
                        phase = "此段使用原音，已跳过 " + windowsSkipped + " 段";
                    } else {
                        if (voice.length != stereo.length && voice.length != stereo.length * 2)
                            throw new IllegalStateException("Bad output size");
                        for (float sample : voice) if (!Float.isFinite(sample))
                            throw new IllegalArgumentException("Nonfinite output");
                        mix.publish(new StemMix.Window(reader.startFrame, reader.rate, voice, stereo.length));
                        windowsReady++;
                        log("separate", System.nanoTime() - started);
                        phase = "已分离 " + windowsReady + " 段";
                    }
                } catch (TimeoutException unavailable) {
                    if (!active()) return true;
                    windowErrors++;
                    windowsSkipped++;
                    if (++consecutiveUnavailable >= MAX_UNAVAILABLE) {
                        phase = "连续 " + MAX_UNAVAILABLE + " 段未就绪，已停止分离并使用原音";
                        return true;
                    }
                    phase = "插件暂未就绪，此段使用原音";
                }
                // Missing windows obey the normal look-ahead limit too. In
                // particular, do not drain the decoder while paused or retry
                // the same block repeatedly during a plugin outage.
                if (stereo.length / 2 < reader.rate * 578 / 100) return true;
                long nextUs = StemMix.timeUs(reader.endFrame, reader.rate) - 200_000;
                // At rest keep two windows, then sleep until a UI transition.
                // During background playback the sink's submitted PTS keeps advancing.
                while (active() && !unsupported) {
                    long ahead = nextUs - cursor();
                    if (playing && ahead < -2_000_000 && durationUs > cursor() + 5_780_000) return false;
                    if (ahead <= Math.max(5_800_000L, (long) (4_000_000 * speed))) break;
                    if (playing) LockSupport.parkNanos(this, 500_000_000L);
                    else LockSupport.park(this);
                }
            }
            return true;
        }
    }
}
