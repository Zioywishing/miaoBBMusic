package dev.miaobili.prism;

import android.os.CancellationSignal;
import android.os.SystemClock;
import com.miaobili.extension.AudioPluginService;
import java.nio.ByteBuffer;
import org.json.JSONObject;

/** No file, storage or network access. This service runs in an isolated process. */
public final class PrismService extends AudioPluginService {
    static { System.loadLibrary("prism"); }

    private static native void transform(ByteBuffer pcm, int frames, int channels,
            float previousWidth, float width, float previousGain, float gain, double[] meter);

    private final Object lock = new Object();
    private double seconds, energy, peak;
    private long samples;
    private boolean measuring;

    @Override protected Processor createProcessor() {
        return new Processor() {
            private final double[] meter = new double[2];
            private float previousWidth, previousGain;

            @Override public void reset(int sampleRate, int channels) {
                previousWidth = previousGain = -1;
            }

            @Override public void process(ByteBuffer pcm, int frames, int sampleRate, int channels,
                    long positionFrames, float[] values) {
                if (values.length != 2) throw new IllegalArgumentException("Expected width and gain");
                float width = values[0], gain = values[1];
                transform(pcm, frames, channels, previousWidth < 0 ? width : previousWidth, width,
                        previousGain < 0 ? gain : previousGain, gain, meter);
                previousWidth = width;
                previousGain = gain;
                synchronized (lock) {
                    if (!measuring || seconds >= 5) return;
                    seconds += (double) frames / sampleRate;
                    samples += (long) frames * channels;
                    energy += meter[0];
                    peak = Math.max(peak, meter[1]);
                    if (seconds >= 5) lock.notifyAll();
                }
            }
        };
    }

    private static double db(double level) {
        return Math.round(200 * Math.log10(Math.max(0.000001, level / 32768))) / 10.0;
    }

    @Override protected String runTask(String id, float[] values, CancellationSignal cancel)
            throws Exception {
        if (!"profile".equals(id)) throw new IllegalArgumentException("Unknown task");
        long start = SystemClock.elapsedRealtime();
        double rms, max, duration;
        synchronized (lock) {
            if (measuring) throw new IllegalStateException("测量正在进行");
            seconds = energy = peak = 0;
            samples = 0;
            measuring = true;
            try {
                while (seconds < 5) {
                    cancel.throwIfCanceled();
                    long elapsed = SystemClock.elapsedRealtime() - start;
                    if ((samples == 0 && elapsed > 4000) || elapsed > 12000) {
                        return new JSONObject().put("message", "请保持播放，再开始测量").toString();
                    }
                    lock.wait(100);
                }
                rms = Math.sqrt(energy / samples);
                max = peak;
                duration = seconds;
            } finally {
                measuring = false;
            }
        }
        cancel.throwIfCanceled();
        return new JSONObject().put("rmsDb", db(rms)).put("peakDb", db(max))
                .put("seconds", duration).toString();
    }
}
