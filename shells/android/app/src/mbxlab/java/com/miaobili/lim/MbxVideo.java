package com.miaobili.lim;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.ServiceConnection;
import android.graphics.ColorMatrixColorFilter;
import android.graphics.Paint;
import android.hardware.HardwareBuffer;
import android.os.Binder;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Parcel;
import android.os.Process;
import android.os.RemoteException;
import android.view.TextureView;

import java.util.Arrays;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * UI-thread control of a hardware-layer color transform. There is no decoder
 * replacement, SurfaceTexture listener or per-frame Binder call. The only two
 * buffers crossing IPC are 16x16 synthetic conformance samples on activation.
 */
final class MbxVideo implements AutoCloseable {
    static final String TOKEN = "com.miaobili.lim.video.v2";
    static final int APPLY = IBinder.FIRST_CALL_TRANSACTION;
    static final int RESULT = APPLY + 1;
    private static final int TIMEOUT_MS = 4000;
    private static final long USAGE = HardwareBuffer.USAGE_CPU_READ_OFTEN
            | HardwareBuffer.USAGE_CPU_WRITE_OFTEN | HardwareBuffer.USAGE_GPU_SAMPLED_IMAGE;

    private static native boolean prepare(HardwareBuffer source);
    private static native boolean verify(HardwareBuffer source, HardwareBuffer result, float[] matrix);

    interface MatrixSink {
        void onColorMatrix(float[] matrix20OrNull);
    }

    private final Context context;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService io = Executors.newSingleThreadExecutor(r -> new Thread(r, "mbx-video-ipc"));
    private TextureView texture;
    private MatrixSink matrixSink;
    private boolean videoActive;
    private float[] activeMatrix;
    private Paint paint;
    private ExtensionCatalog.Entry selected;
    private float[] values;
    private Connection connection;
    private IBinder service;
    private boolean closed, verified, scheduled;
    private String status = "", error = "";
    private Runnable changed;
    private volatile long generation;
    private final Runnable timeout = () -> fail("视频插件响应超时，已恢复原画");
    private final Runnable flush = this::submit;

    MbxVideo(Context context) {
        this.context = context.getApplicationContext();
    }

    String status() { return status; }
    String error() { return error; }
    void onChanged(Runnable callback) { changed = callback; }

    void attach(TextureView view) {
        if (closed || texture == view) return;
        if (texture != null && paint != null) texture.setLayerPaint(null);
        texture = view;
        if (activeMatrix != null) present();
    }

    void attachMatrixSink(MatrixSink sink) {
        if (closed || matrixSink == sink) return;
        matrixSink = sink;
        if (activeMatrix != null) present();
    }

    void setVideoActive(boolean active) {
        if (closed || videoActive == active) return;
        videoActive = active;
        if (matrixSink != null && activeMatrix != null) present();
    }

    void set(ExtensionCatalog.Entry entry, float[] parameters) {
        if (closed) return;
        if (entry == null || !entry.metadata.optBoolean("video")) {
            if (selected == null && error.isEmpty()) return;
            reset();
            report("", "");
            return;
        }
        float[] next = parameters == null ? entry.defaults : parameters;
        boolean same = selected != null && entry.grant().equals(selected.grant());
        if (same && Arrays.equals(values, next)) return;
        if (!same) reset();
        selected = entry;
        values = next.clone();
        ++generation;
        main.removeCallbacks(timeout);
        main.postDelayed(timeout, TIMEOUT_MS);
        if (activeMatrix == null) report("正在准备调色，当前播放原画", "");
        if (connection == null) {
            connection = new Connection();
            try {
                connection.registered = context.bindService(new Intent(context, MbxVideoService.class),
                        connection, Context.BIND_AUTO_CREATE);
                if (!connection.registered) fail("无法连接视频插件，当前播放原画");
            } catch (RuntimeException unavailable) {
                fail("视频处理服务不可用，当前播放原画");
            }
        } else if (service != null) {
            // Coalesce slider updates without holding the last result past the deadline.
            if (!scheduled) {
                scheduled = true;
                main.postDelayed(flush, 24);
            }
        }
    }

    private final class Connection implements ServiceConnection {
        boolean registered;

        @Override public void onServiceConnected(ComponentName name, IBinder remote) {
            if (connection != this || closed) return;
            service = remote;
            submit();
        }

        @Override public void onServiceDisconnected(ComponentName name) {
            if (connection == this) fail("视频插件已退出，已恢复原画");
        }

        @Override public void onNullBinding(ComponentName name) { onServiceDisconnected(name); }
        @Override public void onBindingDied(ComponentName name) { onServiceDisconnected(name); }
    }

    private void submit() {
        scheduled = false;
        IBinder remote = service;
        if (closed || selected == null || remote == null) return;
        long request = generation;
        long deadline = System.nanoTime() + TIMEOUT_MS * 1_000_000L;
        String id = selected.id, revision = selected.revision;
        float[] snapshot = values;
        boolean probe = !verified;
        io.execute(() -> {
            if (request != generation) return;
            try {
                send(remote, id, revision, request, snapshot, probe, deadline);
            } catch (RemoteException | RuntimeException | LinkageError bad) {
                main.post(() -> {
                    if (request == generation) fail("无法启动视频处理，已恢复原画");
                });
            }
        });
    }

    private void send(IBinder remote, String id, String revision, long request, float[] snapshot,
                      boolean probe, long deadline) throws RemoteException {
        HardwareBuffer input = null, output = null;
        Parcel data = Parcel.obtain();
        try {
            if (probe) {
                try {
                    System.loadLibrary("mbxvideo");
                    input = HardwareBuffer.create(16, 16, HardwareBuffer.RGBA_8888, 1, USAGE);
                    output = HardwareBuffer.create(16, 16, HardwareBuffer.RGBA_8888, 1, USAGE);
                    probe = prepare(input);
                } catch (RuntimeException | LinkageError unavailable) {
                    // Some graphics allocators lack the combined CPU/GPU usage.
                    // A validated matrix can still run on TextureView directly.
                    probe = false;
                }
            }
            data.writeInterfaceToken(TOKEN);
            data.writeStrongBinder(new Reply(request, deadline));
            data.writeString(id);
            data.writeString(revision);
            data.writeFloatArray(snapshot);
            data.writeLong(deadline);
            data.writeInt(probe ? 1 : 0);
            if (probe) {
                input.writeToParcel(data, 0);
                output.writeToParcel(data, 0);
            }
            if (request == generation && !remote.transact(APPLY, data, null, IBinder.FLAG_ONEWAY))
                throw new RemoteException("Unsupported video worker");
        } finally {
            data.recycle();
            if (input != null) input.close();
            if (output != null) output.close();
        }
    }

    private final class Reply extends Binder {
        final long request, deadline;

        Reply(long request, long deadline) {
            this.request = request;
            this.deadline = deadline;
        }

        @Override protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
                throws RemoteException {
            if (code != RESULT) return super.onTransact(code, data, reply, flags);
            if (Binder.getCallingUid() != Process.myUid()) return false;
            data.enforceInterface(TOKEN);
            if (request != generation) return true;
            float[] matrix = null;
            boolean tested = false;
            try {
                int mode = data.readInt();
                if (mode == 0 || mode == 1) {
                    float[] rgba = data.createFloatArray();
                    if (valid(rgba)) {
                        if (mode == 1) {
                            try (HardwareBuffer in = HardwareBuffer.CREATOR.createFromParcel(data);
                                 HardwareBuffer out = HardwareBuffer.CREATOR.createFromParcel(data)) {
                                tested = verify(in, out, rgba);
                            }
                        }
                        if (mode == 0 || tested) matrix = rgba;
                    }
                }
            } catch (RuntimeException | LinkageError invalid) {
                matrix = null;
            }
            float[] verifiedMatrix = matrix;
            boolean checked = tested;
            main.post(() -> {
                if (closed || request != generation) return;
                if (verifiedMatrix == null || System.nanoTime() >= deadline) {
                    fail("视频调色校验失败，已恢复原画");
                    return;
                }
                main.removeCallbacks(timeout);
                verified |= checked;
                activeMatrix = verifiedMatrix.clone();
                paint = null;
                present();
            });
            return true;
        }
    }

    static boolean valid(float[] matrix) {
        if (matrix == null || matrix.length != 20) return false;
        for (int i = 0; i < matrix.length; i++)
            if (!Float.isFinite(matrix[i]) || Math.abs(matrix[i]) > (i % 5 == 4 ? 255f : 8f))
                return false;
        return matrix[3] == 0 && matrix[8] == 0 && matrix[13] == 0 && matrix[15] == 0
                && matrix[16] == 0 && matrix[17] == 0 && matrix[18] == 1 && matrix[19] == 0;
    }

    private void present() {
        if (matrixSink != null) {
            matrixSink.onColorMatrix(activeMatrix == null ? null : activeMatrix.clone());
            if (!videoActive) {
                report("调色已就绪，等待视频画面", "");
                return;
            }
            report(verified ? "调色已启用 · 硬件缓冲校验通过" : "硬件层调色已启用", "");
            return;
        }
        if (texture == null) {
            report("调色已就绪，等待视频画面", "");
            return;
        }
        if (texture.isAttachedToWindow() && !texture.isHardwareAccelerated()) {
            fail("当前窗口不支持硬件调色，已恢复原画");
            return;
        }
        if (paint == null && activeMatrix != null) {
            paint = new Paint();
            paint.setColorFilter(new ColorMatrixColorFilter(activeMatrix));
        }
        texture.setLayerPaint(paint);
        report(verified ? "调色已启用 · 硬件缓冲校验通过" : "硬件层调色已启用", "");
    }

    private void report(String next, String problem) {
        if (status.equals(next) && error.equals(problem)) return;
        status = next;
        error = problem;
        if (changed != null) main.post(() -> { if (!closed && changed != null) changed.run(); });
    }

    private void fail(String message) {
        if (closed) return;
        // Preserve identity so an unrelated publish() cannot automatically
        // retry a dead worker. A parameter change or user re-enable may retry.
        ExtensionCatalog.Entry last = selected;
        float[] previous = values;
        reset();
        selected = last;
        values = previous;
        report("原画", message);
    }

    private void reset() {
        ++generation;
        main.removeCallbacks(timeout);
        main.removeCallbacks(flush);
        scheduled = verified = false;
        Connection old = connection;
        connection = null;
        service = null;
        if (old != null && old.registered) {
            try { context.unbindService(old); }
            catch (IllegalArgumentException alreadyGone) { /* Worker exited during teardown. */ }
        }
        if (texture != null && paint != null) texture.setLayerPaint(null);
        if (matrixSink != null && activeMatrix != null) matrixSink.onColorMatrix(null);
        paint = null;
        activeMatrix = null;
        selected = null;
        values = null;
    }

    @Override public void close() {
        if (closed) return;
        closed = true;
        reset();
        matrixSink = null;
        texture = null;
        changed = null;
        io.shutdownNow();
    }
}
