package com.miaobili.lim;

import android.annotation.TargetApi;
import android.os.CancellationSignal;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.SharedMemory;
import android.system.OsConstants;

import com.miaobili.extension.AudioPluginService.Wire;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.Semaphore;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.TimeoutException;
import java.util.concurrent.atomic.AtomicLong;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.Consumer;

/** One instance per binding. Only the background caller maps PCM and waits. */
@TargetApi(27)
final class ExtensionWindows {
    interface Sender {
        void send(int code, Consumer<Parcel> body) throws RemoteException;
    }

    private static final long POLL_NS = TimeUnit.MILLISECONDS.toNanos(10);
    private static final long PREPARE_NS = TimeUnit.SECONDS.toNanos(45);
    private static final long WINDOW_NS = TimeUnit.SECONDS.toNanos(15);
    private final Sender sender;
    private final Semaphore slot = new Semaphore(1, true);
    private final AtomicLong serial = new AtomicLong();
    private final AtomicReference<Call> active = new AtomicReference<>();
    private volatile boolean closed;
    private boolean prepared; // only under slot
    // StemMixer assigns one token per playback session, including every seek.
    private CancellationSignal stream;
    private long epoch;

    ExtensionWindows(Sender sender) {
        this.sender = sender;
    }

    // Every call has a fresh pair of FDs. Neither a cancelled writer nor a
    // duplicate callback can change a later call's data or completion.
    private static final class Call {
        final long id;
        final CountDownLatch done = new CountDownLatch(1);
        String error;
        Call(long id) { this.id = id; }
    }

    void finish(long id, String error) {
        Call call = active.get();
        if (call != null && call.id == id && active.compareAndSet(call, null)) {
            call.error = error;
            call.done.countDown();
        }
    }

    void close() {
        closed = true;
        Call call = active.getAndSet(null);
        if (call != null) call.done.countDown();
    }

    private long remaining(CancellationSignal cancel, long deadline) throws Exception {
        cancel.throwIfCanceled();
        if (closed) throw new IOException("长窗会话已关闭");
        long left = deadline - System.nanoTime();
        if (left <= 0) throw new TimeoutException("人声窗口处理超时");
        return Math.min(left, POLL_NS);
    }

    private void acquire(CancellationSignal cancel, long deadline) throws Exception {
        // Do not replace a caller's cancellation listener or wait on Media3.
        while (!slot.tryAcquire(remaining(cancel, deadline), TimeUnit.NANOSECONDS)) {
            // Recheck cancellation and session validity while another call retires.
        }
    }

    void prepare(CancellationSignal cancel) throws Exception {
        long deadline = System.nanoTime() + PREPARE_NS;
        acquire(cancel, deadline);
        try {
            remaining(cancel, deadline);
            if (!prepared) {
                request(Wire.WINDOW_PREPARE, null, cancel, deadline);
                prepared = true;
            }
            remaining(cancel, deadline);
        } finally {
            slot.release();
        }
    }

    float[] separate(float[] stereo, int rate, long startUs, CancellationSignal cancel)
            throws Exception {
        return separate(stereo, rate, startUs, cancel, false, null);
    }

    /** Two planes, each interleaved stereo. Never change the v1 single-output request. */
    float[] separate(float[] stereo, int rate, long startUs, CancellationSignal cancel,
                     boolean dualStems, float[] parameters) throws Exception {
        cancel.throwIfCanceled();
        if (stereo == null || (stereo.length & 1) != 0 || startUs < 0
                || !Wire.validWindow(stereo.length / 2, rate)) {
            throw new IllegalArgumentException("无效的立体声音频窗口");
        }
        long deadline = System.nanoTime() + WINDOW_NS;
        acquire(cancel, deadline);
        try {
            remaining(cancel, deadline);
            if (!prepared) throw new IllegalStateException("请先准备长窗插件");
            Wire.requireFinite(stereo);
            int bytes = stereo.length * Float.BYTES;
            int outputs = dualStems ? 2 : 1;
            if (dualStems && stream != cancel) {
                stream = cancel;
                epoch++;
            }
            try (SharedMemory input = SharedMemory.create("lim-window-in", bytes);
                 SharedMemory output = SharedMemory.create("lim-window-out", bytes * outputs)) {
                ByteBuffer write = input.mapReadWrite();
                try {
                    write.order(ByteOrder.nativeOrder()).asFloatBuffer().put(stereo);
                } finally {
                    SharedMemory.unmap(write);
                }
                if (!input.setProtect(OsConstants.PROT_READ)) throw new IOException("窗口输入只读保护失败");
                // Map before sending. The provider never receives a handle to
                // an existing playback allocation or a previous output window.
                ByteBuffer read = output.mapReadOnly();
                try {
                    boolean published = request(Wire.WINDOW_RUN, data -> {
                        data.writeInt(stereo.length / 2);
                        data.writeInt(rate);
                        data.writeLong(startUs);
                        input.writeToParcel(data, 0);
                        output.writeToParcel(data, 0);
                        if (dualStems) {
                            data.writeLong(epoch);
                            data.writeLong(deadline);
                            Wire.writeParameters(data, parameters == null ? new float[0] : parameters);
                        }
                    }, cancel, deadline);
                    if (!published) return new float[0];
                    float[] voice = new float[stereo.length * outputs];
                    read.order(ByteOrder.nativeOrder()).asFloatBuffer().get(voice);
                    Wire.requireFinite(voice);
                    remaining(cancel, deadline);
                    return voice;
                } finally {
                    SharedMemory.unmap(read);
                }
            }
        } finally {
            slot.release();
        }
    }

    private static void header(Parcel data, long id) {
        data.writeInt(Wire.VOCAL_WINDOW);
        data.writeInt(Wire.WINDOW_VERSION);
        data.writeLong(id);
    }

    private boolean request(int code, Consumer<Parcel> body, CancellationSignal cancel, long deadline)
            throws Exception {
        Call call = new Call(serial.incrementAndGet());
        active.set(call);
        boolean sent = false;
        try {
            remaining(cancel, deadline);
            sender.send(code, data -> {
                header(data, call.id);
                if (body != null) body.accept(data);
            });
            sent = true;
            while (!call.done.await(remaining(cancel, deadline), TimeUnit.NANOSECONDS)) {
                // Shared cancellation signals are polled between bounded waits.
            }
            remaining(cancel, deadline);
            // Provider errors must not trigger a new media read or seek.
            if (call.error == null) throw new IllegalStateException("无效的窗口响应");
            if (code == Wire.WINDOW_RUN) {
                if (Wire.WINDOW_SKIPPED.equals(call.error)) return false;
                if (Wire.WINDOW_NOT_READY.equals(call.error)) throw new TimeoutException("插件暂未就绪");
                if (Wire.WINDOW_UNSUPPORTED.equals(call.error)) throw new UnsupportedOperationException();
            }
            if (!call.error.isEmpty()) throw new IllegalStateException(call.error);
            return true;
        } finally {
            if (active.compareAndSet(call, null) && sent && !closed) {
                try {
                    sender.send(Wire.WINDOW_CANCEL, data -> header(data, call.id));
                } catch (RemoteException | RuntimeException ignored) {
                    // Local invalidation is final even if the peer has died.
                }
            }
        }
    }
}
