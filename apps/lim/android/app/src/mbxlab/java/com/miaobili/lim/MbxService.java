package com.miaobili.lim;

import androidx.annotation.RequiresApi;
import android.content.Intent;
import android.os.Build;
import android.os.CancellationSignal;
import android.os.SystemClock;
import android.util.Log;

import com.miaobili.extension.AudioPluginService;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;

/** Only this private process loads author code. The URI names a binding, not a package. */
@RequiresApi(27)
public final class MbxService extends AudioPluginService {
    // The old MNN provider needs exclusive device access. Never serialize plain
    // effects or independent tasks behind the lifetime of a loaded model.
    private static final Semaphore DEVICE = new Semaphore(1, true);
    private static final int PCM = 1, TASK = 2, WINDOW = 4, PORTS = 8;
    // Return codes from MbPlugin.ports, never inferred from the sample data.
    private static final int OK = 0, SKIP = 1, NOT_READY = 2, CANCELLED = 3, UNSUPPORTED = 4;

    private static native long open(String[] libs, String assets, String cache, String model, int flags,
                                    String[] portIds, int rates, CancellationSignal signal);
    private static native void reset(long ref);
    private static native void processBlock(long ref, ByteBuffer pcm, int frames, int rate,
                                            int channels, long epoch, long position,
                                            float[] parameters, CancellationSignal signal);
    private static native int render(long ref, float[] in, float[] out, int hz, long ptsUs,
                                      long epoch, long deadlineNs, float[] values, CancellationSignal signal);
    private static native String task(long ref, String id, float[] args, CancellationSignal signal);
    private static native void destroy(long ref);

    @Override protected boolean independentBindings() { return true; }

    @Override protected Processor createProcessor(Intent binding) throws Exception {
        String id = binding.getStringExtra("mbx_id"), revision = binding.getStringExtra("mbx_rev");
        if (id == null || revision == null || binding.getData() == null
                || !"mbx".equals(binding.getData().getScheme())
                || !"plugin".equals(binding.getData().getAuthority())
                || binding.getData().getPathSegments().size() != 2
                || !revision.equals(binding.getData().getPathSegments().get(0))) {
            throw new IllegalArgumentException("Missing plugin identity");
        }
        MbxApplication.Bundle bundle = ((MbxApplication) getApplication()).resolve(id, revision);
        if (bundle == null || !id.equals(bundle.entry.id) || !revision.equals(bundle.entry.revision)) {
            throw new IllegalStateException("Stale plugin binding");
        }
        Path model = null;
        if (bundle.entry.metadata.has("models")) {
            JSONObject profile = MbxModels.find(bundle.entry, binding.getStringExtra("mbx_model"));
            if (profile == null) throw new IllegalArgumentException("Missing model");
            model = MbxModels.directory(this, id, profile);
            if (!MbxModels.local(model)) throw new IllegalStateException("Missing offline file");
        }
        return new Session(bundle, model);
    }

    /** Restrict every port to a common, explicitly declared stereo format. */
    private static int rates(JSONObject manifest, JSONObject port) throws JSONException {
        JSONObject format = manifest.getJSONObject("formats").getJSONObject(port.getString("format"));
        if (!"audio.pcm".equals(format.getString("type")) || !"f32le".equals(format.getString("sample"))
                || !"interleaved".equals(format.getString("layout")) || format.getInt("channels") != 2) {
            throw new IllegalArgumentException("Unsupported port format");
        }
        JSONArray rates = format.getJSONArray("rates");
        int mask = 0;
        for (int i = 0; i < rates.length(); i++) {
            int rate = rates.getInt(i);
            if (rate == 44100) mask |= 1;
            if (rate == 48000) mask |= 2;
        }
        return mask;
    }

    private final class Session implements BoundProcessor {
        private final MbxApplication.Bundle bundle;
        private final int flags;
        private final String[] ids;
        private final int rateMask;
        private final CancellationSignal lifetime = new CancellationSignal();
        private long ref, epoch;
        private boolean retired, taskRunning;

        private final Path model;
        Session(MbxApplication.Bundle bundle, Path model) throws Exception {
            this.model = model;
            this.bundle = bundle;
            int mode, rates = 0;
            String[] names = null;
            switch (bundle.provider) {
                case "stereo-stem-v1": mode = WINDOW; break;
                case "pcm-v1": mode = PCM; break;
                case "task-v1": mode = TASK; break;
                case "ports-v1":
                    JSONObject manifest = bundle.manifest;
                    JSONArray inputs = manifest.getJSONArray("inputs");
                    JSONArray outputs = manifest.getJSONArray("outputs");
                    if (inputs.length() != 1 || outputs.length() < 1 || outputs.length() > 2) {
                        throw new IllegalArgumentException("Unsupported port layout");
                    }
                    names = new String[1 + outputs.length()];
                    names[0] = inputs.getJSONObject(0).getString("id");
                    rates = rates(manifest, inputs.getJSONObject(0));
                    for (int i = 0; i < outputs.length(); i++) {
                        JSONObject output = outputs.getJSONObject(i);
                        names[i + 1] = output.getString("id");
                        rates &= rates(manifest, output);
                    }
                    if (rates == 0) throw new IllegalArgumentException("No common sample rate");
                    if (outputs.length() == 2) {
                        if (!"original".equals(names[0])
                                || !("vocal".equals(names[1]) && "backing".equals(names[2])
                                || "backing".equals(names[1]) && "vocal".equals(names[2]))) {
                            throw new IllegalArgumentException("Expected original to vocal and backing");
                        }
                        // Shared memory is always vocal first, even for a reversed declaration.
                        names[1] = "vocal";
                        names[2] = "backing";
                        mode = WINDOW | PORTS;
                    } else mode = PCM | PORTS;
                    break;
                default: throw new IllegalArgumentException("No native provider");
            }
            ids = names;
            rateMask = rates;
            flags = mode | (bundle.entry.tasks.isEmpty() ? 0 : TASK);
            // Keep lazy window loading and GPU work on the window worker.
            if ((flags & WINDOW) == 0) initialize(lifetime);
        }

        private void initialize(CancellationSignal signal) throws Exception {
            signal.throwIfCanceled();
            if (ref != 0) return;
            System.loadLibrary("mbxrunner");
            boolean device = "stereo-stem-v1".equals(bundle.provider);
            if (device) {
                long start = SystemClock.elapsedRealtime();
                while (!DEVICE.tryAcquire(25, TimeUnit.MILLISECONDS)) {
                    signal.throwIfCanceled();
                    if (SystemClock.elapsedRealtime() - start > 25000) throw new IllegalStateException("Busy");
                }
            }
            try {
                signal.throwIfCanceled();
                Path cache = getCacheDir().toPath().resolve("mbx").resolve(bundle.entry.revision)
                        .resolve(Integer.toHexString(Build.FINGERPRINT.hashCode()));
                if (model != null) cache = cache.resolve(model.getFileName());
                Files.createDirectories(cache);
                Log.i("MBX.Lab", "worker=" + android.os.Process.myPid() + " rev=" + bundle.entry.revision
                        + " provider=" + bundle.provider);
                ref = open(bundle.preload, bundle.path.resolve("assets").toString(), cache.toString(),
                        model == null ? null : model.toString(), flags, ids, rateMask, signal);
                if (ref == 0) throw new IllegalStateException("Module rejected");
            } finally {
                if (device && ref == 0) DEVICE.release();
            }
        }

        @Override public void reset(int sampleRate, int channels) {
            if ((flags & PCM) == 0) return;
            epoch++;
            MbxService.reset(ref);
        }

        @Override public void process(ByteBuffer pcm, int frames, int rate, int channels,
                                      long position, float[] values) {
            if ((flags & PCM) == 0) throw new IllegalStateException("Not a short-block provider");
            processBlock(ref, pcm, frames, rate, channels, epoch, position, values, lifetime);
        }

        @Override public WindowProcessor windows() {
            if ((flags & WINDOW) == 0) return null;
            return new WindowProcessor() {
                private long lastStart = -1, lastEnd, lastStream;
                private int lastRate;
                @Override public boolean mixPresets() { return bundle.presets; }
                @Override public boolean dualStems() { return (flags & PORTS) != 0; }
                @Override public void prepare(CancellationSignal signal) throws Exception {
                    initialize(signal);
                }
                @Override public float[] separate(float[] input, int hz, long ptsUs,
                                                  CancellationSignal signal) {
                    return separate(input, hz, ptsUs, signal, null, 0, 0);
                }
                @Override public float[] separate(float[] input, int hz, long ptsUs,
                                                  CancellationSignal signal, float[] values,
                                                  long stream, long deadlineNs) {
                    if (ref == 0) throw new IllegalStateException("Closed");
                    // Adjacent inference windows can overlap by design.
                    if (stream != lastStream || hz != lastRate
                            || ptsUs <= lastStart || ptsUs > lastEnd + 1000) {
                        epoch++;
                        MbxService.reset(ref);
                    }
                    float[] out = new float[input.length * (dualStems() ? 2 : 1)];
                    int status = render(ref, input, out, hz, ptsUs, epoch, deadlineNs, values, signal);
                    // A cancelled binding is final. An author declining just
                    // this window must not stop the following inference.
                    signal.throwIfCanceled();
                    if (status == UNSUPPORTED) throw new UnsupportedOperationException("Window format");
                    if (status == NOT_READY || status == CANCELLED) throw new WindowNotReadyException();
                    if (status != OK && status != SKIP) throw new IllegalStateException("Window failure");
                    lastStream = stream;
                    lastStart = ptsUs;
                    lastEnd = ptsUs + input.length * 500000L / hz;
                    lastRate = hz;
                    return status == SKIP ? new float[0] : out;
                }
                @Override public void close() { retire(); }
            };
        }

        @Override public String runTask(String id, float[] values, CancellationSignal signal)
                throws Exception {
            if (!bundle.entry.tasks.contains(id)) throw new IllegalArgumentException("Unknown task");
            synchronized (this) {
                if (retired || taskRunning) throw new IllegalStateException("Busy or closed");
                taskRunning = true;
            }
            try {
                if ((flags & WINDOW) != 0) initialize(signal);
                signal.throwIfCanceled();
                return task(ref, id, values, signal);
            } finally {
                synchronized (this) {
                    taskRunning = false;
                    if (retired) dispose();
                }
            }
        }

        @Override public void close() {
            // WindowSession closes its own provider after pending inference.
            if ((flags & WINDOW) == 0) retire();
        }

        private synchronized void retire() {
            retired = true;
            lifetime.cancel();
            // A PCM meter may be concurrently waiting for audio. Cancellation
            // is cooperative; never free its state while the task still runs.
            if (!taskRunning) dispose();
        }

        private void dispose() {
            if (ref == 0) return;
            try { destroy(ref); }
            finally {
                ref = 0;
                if ("stereo-stem-v1".equals(bundle.provider)) DEVICE.release();
            }
        }
    }
}
