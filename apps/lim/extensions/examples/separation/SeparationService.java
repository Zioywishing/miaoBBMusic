package dev.miaobili.separation;

import android.os.CancellationSignal;
import android.os.OperationCanceledException;
import android.os.SystemClock;
import android.util.Log;
import com.miaobili.extension.AudioPluginService;
import java.io.DataInputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Arrays;
import org.json.JSONArray;
import org.json.JSONObject;

public final class SeparationService extends AudioPluginService {
    private static final int FRAMES = 277440;

    // Both channels at the centers of 32 equal intervals. Generated from the
    // same random prefix by the original SIMD WASM + FP32 ONNX. The desktop
    // check recomputes these points. A correct sum alone cannot validate stems.
    private static final double[] VOICE_REFERENCE = {
        -0.000135654409, -0.000183492419, 0.000356226607, -0.000148823208,
        -0.000515342457, -8.97560858e-06, 9.56182266e-05, -0.000304856076,
        0.000958721794, 2.48115975e-05, -0.000166389087, -0.000142501231,
        -0.00017493077, -5.27884913e-05, -2.2038992e-05, -0.000272636476,
        -0.000431026565, -0.000177037204, 3.73866787e-05, 0.000113983784,
        0.000289781718, 1.9328334e-05, -0.000732868328, 0.000382664788,
        -4.47147177e-05, 0.000172454646, -0.000135187889, 3.59840196e-05,
        4.0443425e-05, -0.000601061154, -0.000190361388, -0.000160430092,
        0.000126480445, -0.0004648912, -4.37890667e-05, -0.000661904516,
        0.000143431083, -0.000734707399, 7.10252643e-05, 0.00062437728,
        -0.000112256261, -0.000413743488, 0.000366971915, 3.80741913e-05,
        7.5666394e-06, 0.000418973825, -0.000264048896, 0.000284506299,
        0.000284139795, 0.000200519396, -1.24832177e-05, -0.000678142707,
        -0.000886627007, -0.000492783671, -0.000646996137, -1.92702191e-05,
        0.000672947674, -5.4256845e-05, -0.000313426804, -0.000265654788,
        0.000361316022, 0.000228531862, -0.000180036266, -0.000471762149,
    };

    @Override protected Processor createProcessor() {
        // Legacy hosts have only the synchronous PCM16 callback. Never delay it.
        return (pcm, frames, rate, channels, position, parameters) -> {};
    }

    // WindowProcessor and runTask share the SDK's serial window worker. No
    // model is created on the service main thread, the Binder pool or Media3.
    private FastSeparator live;
    private boolean playbackClaimed;

    private FastSeparator engine(CancellationSignal cancel) {
        cancel.throwIfCanceled();
        if (live == null) {
            live = new FastSeparator(this, cancel);
            Log.i("LIM.Separation", "readyMs=" + Math.round(live.readyMs)
                    + " prepareMs=" + Math.round(live.prepareMs)
                    + " firstMs=" + Math.round(live.first.inferenceMs)
                    + " cache=" + live.cacheState + " cacheBytes=" + live.cacheBytes);
        }
        return live;
    }

    private void releaseModel() {
        FastSeparator current = live;
        live = null;
        if (current != null) current.close();
    }

    @Override protected WindowProcessor createWindowProcessor() {
        return new WindowProcessor() {
            @Override public boolean mixPresets() { return true; }

            @Override public void prepare(CancellationSignal cancel) {
                // Keep playback priority across gaps and pauses. V1 has no
                // separate end-of-track message, so only close releases it.
                playbackClaimed = true;
                engine(cancel);
            }

            @Override public float[] separate(float[] stereo, int sampleRate, long startUs,
                                               CancellationSignal cancel) {
                prepare(cancel);
                return live.separate(stereo, sampleRate, cancel).vocals;
            }

            @Override public void close() {
                playbackClaimed = false;
                releaseModel();
            }
        };
    }

    private static double elapsed(long start) {
        return (SystemClock.elapsedRealtimeNanos() - start) / 1e6;
    }

    private static JSONObject metrics(FastSeparator.Check check) throws Exception {
        JSONObject result = new JSONObject().put("ms", check.inferenceMs)
                .put("relativeL2", check.relativeL2).put("maxAbs", check.maxAbs);
        if (check.poolMiB >= 0) result.put("poolMiB", check.poolMiB);
        return result;
    }

    private void window(FastSeparator engine, CancellationSignal cancel, JSONObject result)
            throws Exception {
        // Reinterpret a prefix of the existing fixed random tensor as stereo test
        // samples. No host audio, external files, decoded streams or recordings.
        byte[] data = new byte[FRAMES * 2 * Float.BYTES];
        try (DataInputStream in = new DataInputStream(getAssets().open("fast/input.f32"))) {
            in.readFully(data);
        }
        float[] input = new float[FRAMES * 2];
        ByteBuffer.wrap(data).order(ByteOrder.LITTLE_ENDIAN).asFloatBuffer().get(input);
        cancel.throwIfCanceled();
        long start = SystemClock.elapsedRealtimeNanos();
        FastSeparator.Stems stems = engine.separate(input, 48000, cancel);
        double ms = elapsed(start);
        double vv = 0, bb = 0, max = 0;
        for (int i = 0; i < input.length; i++) {
            double v = stems.vocals[i], b = stems.instrumental[i];
            vv += v * v;
            bb += b * b;
            max = Math.max(max, Math.abs(v + b - input[i]));
        }
        if (!(vv > 0 && bb > 0 && max < 1e-5)) throw new IllegalStateException("REMIX");
        double error = 0, norm = 0;
        for (int i = 0; i < VOICE_REFERENCE.length; i++) {
            int index = ((i / 2) * 8670 + 4335) * 2 + i % 2;
            double expected = VOICE_REFERENCE[i];
            double delta = stems.vocals[index] - expected;
            error += delta * delta;
            norm += expected * expected;
        }
        double voiceL2 = Math.sqrt(error / norm);
        result.put("voiceSampleL2", voiceL2);
        if (!(voiceL2 <= 1e-3)) throw new IllegalStateException("WINDOW_ACCURACY");
        result.put("frames", FRAMES).put("sampleRate", 48000).put("windowMs", ms)
                .put("voiceRms", Math.sqrt(vv / input.length))
                .put("backingRms", Math.sqrt(bb / input.length)).put("maxRemixError", max);
    }

    @Override protected String runTask(String id, float[] parameters, CancellationSignal cancel)
            throws Exception {
        boolean record = "startup".equals(id);
        boolean heavy = "warm".equals(id) || "window".equals(id);
        if (!record && !"cold".equals(id) && !heavy) return Wire.error("不支持此任务，请更新插件");
        cancel.throwIfCanceled();
        if (playbackClaimed && heavy)
            return Wire.error("播放已占用模型，请停止播放并重新启用插件后自检");
        if ((record || playbackClaimed) && live == null) return Wire.error("暂无成功的启动记录");
        long start = SystemClock.elapsedRealtimeNanos();
        JSONObject result = new JSONObject().put("test", id).put("reused", live != null);
        // If a test starts before playback, keep its validated model for the
        // queued prepare. Never run another diagnostic inference during playback.
        try {
            FastSeparator engine = live != null ? live : engine(cancel);
            result.put("backend", "MNN OpenCL FP32").put("prepareMs", engine.prepareMs)
                    .put("readyMs", engine.readyMs).put("cacheState", engine.cacheState)
                    .put("cacheBytes", engine.cacheBytes).put("first", metrics(engine.first));
            if ("warm".equals(id)) {
                double[] ms = new double[3];
                JSONArray checks = new JSONArray();
                for (int i = 0; i < ms.length; i++) {
                    FastSeparator.Check check = engine.check(cancel);
                    checks.put(metrics(check));
                    ms[i] = check.inferenceMs;
                }
                Arrays.sort(ms);
                result.put("warm", checks).put("medianMs", ms[1]);
            } else if ("window".equals(id)) {
                window(engine, cancel, result);
            }
        } catch (OperationCanceledException cancelled) {
            throw cancelled;
        } catch (FastSeparator.Inaccurate failure) {
            releaseModel();
            return result.put("failedCheck", metrics(failure.check))
                    .put("error", "张量误差超限，请检查模型与驱动").toString();
        } catch (LinkageError missing) {
            return Wire.error("原生库加载失败，请检查 ARM64 安装包");
        } catch (IOException missing) {
            return Wire.error("测试数据读取失败，请重新安装插件");
        } catch (OutOfMemoryError exhausted) {
            if (!playbackClaimed) releaseModel();
            return Wire.error("内存不足，请关闭其他应用再试");
        } catch (IllegalStateException failure) {
            if (!playbackClaimed) releaseModel();
            String code = String.valueOf(failure.getMessage());
            String error;
            switch (code) {
                case "SESSION": case "NOT_OPENCL":
                    error = "OpenCL 不可用，请检查 GPU 驱动"; break;
                case "ASSET": case "MODEL_INVALID": case "MODEL_SIZE": case "TENSOR_SHAPE":
                    error = "模型资源异常，请重新安装插件"; break;
                case "MEMORY":
                    error = "内存不足，请关闭其他应用再试"; break;
                case "NON_FINITE": case "REMIX": case "REFERENCE": case "WINDOW_ACCURACY":
                    error = "计算结果异常，请核对模型和驱动"; break;
                default:
                    error = "推理失败，请重试或检查 GPU 驱动";
            }
            return result.put("error", error).put("code", code).toString();
        }
        cancel.throwIfCanceled();
        return result.put("ok", true).put("totalMs", elapsed(start)).toString();
    }
}
