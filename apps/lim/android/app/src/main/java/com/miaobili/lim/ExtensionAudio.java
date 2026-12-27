package com.miaobili.lim;

import android.annotation.TargetApi;
import android.os.Binder;
import android.os.CancellationSignal;
import android.os.IBinder;
import android.os.Parcel;
import android.os.RemoteException;
import android.os.SharedMemory;

import com.miaobili.extension.AudioPluginService;
import com.miaobili.extension.AudioPluginService.Wire;

import java.nio.ByteBuffer;
import java.util.Arrays;
import java.util.Objects;
import java.util.concurrent.CountDownLatch;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.RejectedExecutionException;
import java.util.concurrent.ScheduledFuture;
import java.util.concurrent.ScheduledThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicLong;
import java.util.concurrent.atomic.AtomicReference;
import java.util.function.Consumer;

/**
 * One live binding. Media3 keeps its original bytes until the matching output
 * arrives in time. Only the IPC worker and the reply handler touch shared PCM.
 */
@TargetApi(27)
final class ExtensionAudio implements AutoCloseable {
    private static final long OPEN_NS = TimeUnit.SECONDS.toNanos(5);
    private static final long STALL_NS = TimeUnit.MILLISECONDS.toNanos(500);
    private static final long TASK_NS = TimeUnit.SECONDS.toNanos(60);
    private static final ScheduledThreadPoolExecutor TIMER = new ScheduledThreadPoolExecutor(
            1, r -> new Thread(r, "LIM audio watchdog"));
    static {
        TIMER.setRemoveOnCancelPolicy(true);
    }
    private static final ExecutorService EVENTS = Executors.newSingleThreadExecutor(
            r -> new Thread(r, "LIM extension results"));

    private final IBinder remote;
    private final Consumer<String> failure;
    private final IBinder.DeathRecipient death = () -> fail("音频插件服务已断开");
    private final ExecutorService transport = Executors.newSingleThreadExecutor(
            r -> Wire.audioThread(r, "LIM audio IPC"));
    private final ExecutorService control = Executors.newSingleThreadExecutor(
            r -> new Thread(r, "LIM task IPC"));
    private final AtomicBoolean closed = new AtomicBoolean();
    private final CountDownLatch opened = new CountDownLatch(1);
    private final ScheduledFuture<?> openTimeout;
    private volatile boolean ready;
    private volatile float[] parameters;
    private final ExtensionWindows windows = new ExtensionWindows(this::send);
    private volatile boolean windowMode;
    private boolean mixPresets, dualStems;
    // One release-store publishes matched gains, preset and graph at a PCM block boundary.
    static final class Routing {
        final float[] levels;
        final MbxGraph graph;
        Routing(float[] params, boolean presets, MbxGraph requested) {
            levels = Wire.windowGains(params, presets);
            graph = presets && levels.length >= 3 && Math.round(levels[2]*3f)==2 ? null : requested;
        }
    }
    private MbxGraph requestedGraph;
    volatile Routing routing;
    volatile String windowStats = ""; // Optional JSON fields, including their leading comma.

    // There is never a queue of old PCM. A late reply releases the slot but
    // cannot supply the output of a later request or a different binding.
    private final AtomicReference<Block> pending = new AtomicReference<>();
    private final AtomicReference<Task> task = new AtomicReference<>();
    private final AtomicLong ticket = new AtomicLong();
    private final AtomicLong generation = new AtomicLong();
    private final byte[] dry = new byte[Wire.BYTES];
    private final byte[] wet = new byte[Wire.BYTES];
    private final Object regionLock = new Object();
    private ByteBuffer mapping;
    private long stream, position; // Only accessed on Media3's thread.
    private int consecutiveMisses;
    private volatile int rate, channels;
    private volatile long frames, changed, blocks, bypassed, resets, misses, lastUs, peakUs, peakLateUs;
    private final AtomicLong errors = new AtomicLong();
    private final AtomicLong taskErrors = new AtomicLong();

    private static final class Block {
        final long id, offset;
        final long started = System.nanoTime();
        final int frames, rate, channels, bytes;
        final float[] parameters;
        final CountDownLatch output = new CountDownLatch(1);
        volatile boolean expired;
        boolean sent;
        boolean complete;

        Block(long id, long offset, int frames, int rate, int channels, float[] parameters) {
            this.id = id;
            this.offset = offset;
            this.frames = frames;
            this.rate = rate;
            this.channels = channels;
            this.bytes = frames * channels * 2;
            this.parameters = parameters;
        }
    }

    private final class Task {
        final long id;
        final AtomicBoolean replied = new AtomicBoolean();
        final ScheduledFuture<?> timeout;
        final Consumer<String> done;

        Task(long id, Consumer<String> done) {
            this.id = id;
            this.done = done;
            timeout = TIMER.schedule(() -> taskFailed(this, "插件后台任务超时", true),
                    TASK_NS, TimeUnit.NANOSECONDS);
        }
    }

    ExtensionAudio(IBinder binder, float[] parameters, Consumer<String> failure) {
        this.remote = Objects.requireNonNull(binder);
        this.failure = Objects.requireNonNull(failure);
        parameters(parameters);
        openTimeout = TIMER.schedule(() -> {
            if (!ready) fail("音频插件初始化超时");
        }, OPEN_NS, TimeUnit.NANOSECONDS);
        transport.execute(this::open);
    }

    private static float[] normalized(float[] incoming) {
        if (incoming == null) return new float[0];
        float[] copy = Arrays.copyOf(incoming, Math.min(incoming.length, Wire.MAX_PARAMETERS));
        for (int i = 0; i < copy.length; i++) {
            copy[i] = Float.isFinite(copy[i]) ? Math.max(0f, Math.min(1f, copy[i])) : 0f;
        }
        return copy;
    }

    synchronized void parameters(float[] parameters) {
        this.parameters = normalized(parameters);
        routing = new Routing(this.parameters,mixPresets,requestedGraph);
    }
    synchronized void route(float[] values, MbxGraph graph) {
        requestedGraph = graph;
        parameters(values);
    }

    private synchronized void negotiate(Parcel data) {
        if (ready) return;
        if (data.dataAvail() == 12 && data.readInt() == Wire.VOCAL_WINDOW
                && data.readInt() == Wire.WINDOW_VERSION) {
            int flags = data.readInt();
            dualStems = (flags & Wire.DUAL_STEMS) != 0;
            mixPresets = (flags & Wire.MIX_PRESETS) != 0;
            routing = new Routing(parameters,mixPresets,requestedGraph);
            windowMode = true;
        }
        ready = true;
    }

    boolean supportsWindows() {
        return ready && windowMode && !closed.get();
    }

    // The optional first load check and model warmup must never occupy Binder,
    // the UI looper or either real-time thread.
    void checkStartup(boolean prepare, Consumer<Boolean> result) {
        Thread worker = new Thread(() -> {
            boolean ok = false;
            try {
                if (opened.await(OPEN_NS,TimeUnit.NANOSECONDS) && ready && !closed.get()) {
                    if (prepare) prepareWindows(new CancellationSignal());
                    ok = true;
                }
            } catch (InterruptedException interrupted) {
                Thread.currentThread().interrupt();
            } catch (Exception failed) {
                // Without a pending upgrade the user can retry from the player.
            }
            if (!closed.get()) result.accept(ok);
        }, "LIM plugin startup");
        worker.start();
    }

    float[] windowParameters() { return routing.levels; }

    private void checkWindowSession(CancellationSignal cancel) {
        cancel.throwIfCanceled();
        if (!supportsWindows()) throw new IllegalStateException("长窗插件未就绪或已停用");
    }

    void prepareWindows(CancellationSignal cancel) throws Exception {
        checkWindowSession(cancel);
        windows.prepare(cancel);
        checkWindowSession(cancel);
    }

    float[] separateWindow(float[] stereo, int sampleRate, long startUs, CancellationSignal cancel)
            throws Exception {
        checkWindowSession(cancel);
        float[] result = windows.separate(stereo, sampleRate, startUs, cancel, dualStems, parameters);
        checkWindowSession(cancel);
        return result;
    }

    /** The next accepted block starts a fresh DSP stream, even at the same rate. */
    void reset() {
        generation.incrementAndGet();
    }

    private final Binder response = new Binder() {
        @Override
        protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
                throws RemoteException {
            if (code < Wire.READY || code > Wire.WINDOW_RESULT) {
                return super.onTransact(code, data, reply, flags);
            }
            if (closed.get()) return true;
            try {
                data.enforceInterface(Wire.CALLBACK);
                if (data.dataAvail() < 8 || data.dataSize() > Wire.MAX_RESULT * 2 + 1024) {
                    throw new IllegalArgumentException();
                }
                long id = data.readLong();
                switch (code) {
                    case Wire.READY:
                        if (id != 0) throw new IllegalArgumentException();
                        negotiate(data);
                        openTimeout.cancel(false);
                        opened.countDown();
                        break;
                    case Wire.WINDOW_RESULT:
                        if (!supportsWindows()) break;
                        String error = data.readString();
                        if (error == null || error.length() > 256 || data.dataAvail() != 0) {
                            throw new IllegalArgumentException();
                        }
                        windows.finish(id, error);
                        break;
                    case Wire.PROCESSED:
                        receive(id);
                        break;
                    case Wire.FAILED:
                        String message = data.readString();
                        fail(message == null || message.isEmpty() || message.length() > 256
                                ? "插件音频处理失败" : message);
                        break;
                    case Wire.RESULT:
                        Task current = task.get();
                        if (current != null && current.id == id
                                && current.replied.compareAndSet(false, true)) {
                            String json = data.readString();
                            EVENTS.execute(() -> {
                                if (Wire.isObject(json)) finish(current, json);
                                else taskFailed(current, "插件任务结果无效", false);
                            });
                        }
                        break;
                    default: break;
                }
            } catch (RuntimeException malformed) {
                fail("音频插件回复格式无效");
            }
            return true;
        }
    };

    private void send(int code, Consumer<Parcel> body) throws RemoteException {
        Parcel data = Parcel.obtain();
        try {
            data.writeInterfaceToken(AudioPluginService.ACTION);
            data.writeStrongBinder(response);
            if (body != null) body.accept(data);
            if (!remote.transact(code, data, null, IBinder.FLAG_ONEWAY)) throw new RemoteException();
        } finally {
            data.recycle();
        }
    }

    private void open() {
        if (closed.get()) return;
        try {
            remote.linkToDeath(death, 0);
            try (SharedMemory memory = SharedMemory.create("lim-audio", Wire.BYTES)) {
                mapping = memory.mapReadWrite();
                send(Wire.OPEN, data -> memory.writeToParcel(data, 0));
            }
        } catch (Exception error) {
            fail("无法建立音频插件共享内存会话");
        }
    }

    private void exchange(Block block) {
        try {
            synchronized (regionLock) {
                if (closed.get()) return;
                mapping.position(0);
                mapping.put(dry, 0, block.bytes);
                block.sent = true;
            }
            send(Wire.PROCESS, data -> {
                data.writeLong(block.id);
                data.writeInt(block.frames);
                data.writeInt(block.rate);
                data.writeInt(block.channels);
                data.writeLong(block.offset);
                Wire.writeParameters(data, block.parameters);
            });
        } catch (RemoteException | RuntimeException failure) {
            fail("音频插件通信失败，已恢复原音");
        }
    }

    // Snapshot the matching result on receipt. This saves a worker wakeup
    // and a second latch on every block. Never call Binder under regionLock.
    private void receive(long id) {
        Block block = pending.get();
        if (block == null || block.id != id) return;
        synchronized (regionLock) {
            if (!block.sent || closed.get() || pending.get() != block) return;
            if (block.expired) {
                peakLateUs = Math.max(peakLateUs, (System.nanoTime() - block.started) / 1000);
            } else {
                mapping.position(0);
                mapping.get(wet, 0, block.bytes);
                block.complete = true;
            }
            pending.compareAndSet(block, null);
        }
        block.output.countDown();
    }

    // Only an overdue request needs a watchdog. Normal audio and idle
    // bindings have no periodic timer, and an old ticket cannot fail a new one.
    private void expire(Block block) {
        block.expired = true;
        if (pending.get() != block) return;
        long remaining = STALL_NS - (System.nanoTime() - block.started);
        TIMER.schedule(() -> {
            if (pending.get() == block) fail("音频插件无响应，已恢复原音");
        }, remaining, TimeUnit.NANOSECONDS);
    }

    /** Process complete interleaved PCM16 frames without consuming the output buffer. */
    boolean process(ByteBuffer pcm, int sampleRate, int channelCount, long deadline) {
        if (!pcm.hasRemaining() || closed.get() || windowMode) return false;
        if (sampleRate <= 0 || channelCount <= 0 || channelCount > Wire.MAX_CHANNELS) {
            fail("音频插件不支持当前音频格式");
            return false;
        }
        int stride = channelCount * 2;
        int total = pcm.remaining() / stride;
        long epoch = generation.get();
        if (stream != epoch || rate != sampleRate || channels != channelCount) {
            stream = epoch;
            rate = sampleRate;
            channels = channelCount;
            position = 0;
        }
        if (!ready || windowMode || pending.get() != null || pcm.remaining() % stride != 0) {
            position = 0;
            bypassed += total;
            return false;
        }

        // One budget for the entire Media3 buffer, including splits. A wedged
        // remote costs at most the first wait, then following buffers pass dry.
        long start = System.nanoTime();
        long budget = deadline - start;
        if (budget <= 0) {
            position = 0;
            bypassed += total;
            return false;
        }
        int origin = pcm.position();
        int left = total;
        try {
            while (left > 0 && !closed.get() && generation.get() == epoch) {
                if (left < total && System.nanoTime() - start >= budget) break;
                int count = Math.min(left, Math.min(Wire.MAX_FRAMES, Wire.BYTES / stride));
                int from = pcm.position();
                Block block = new Block(ticket.incrementAndGet(), position, count,
                        sampleRate, channelCount, parameters);
                if (!pending.compareAndSet(null, block)) break;
                pcm.get(dry, 0, block.bytes);
                transport.execute(() -> exchange(block));
                long wait = budget - (System.nanoTime() - start);
                boolean answered = false;
                try {
                    answered = wait > 0 && block.output.await(wait, TimeUnit.NANOSECONDS);
                } finally {
                    if (!answered) expire(block);
                }
                if (!answered) {
                    misses++;
                    if (++consecutiveMisses >= 6) fail("插件持续超出处理时限，已恢复原音");
                    break;
                }
                if (!block.complete || closed.get() || generation.get() != epoch) break;
                consecutiveMisses = 0;
                int diff = 0;
                for (int i = 0; i < block.bytes; i += 2) {
                    if (dry[i] != wet[i] || dry[i + 1] != wet[i + 1]) diff++;
                }
                if (diff != 0) {
                    pcm.position(from);
                    pcm.put(wet, 0, block.bytes);
                }
                if (position == 0) resets++;
                position += count;
                left -= count;
                frames += count;
                changed += diff;
                blocks++;
                lastUs = (System.nanoTime() - block.started) / 1000;
                peakUs = Math.max(peakUs, lastUs);
            }
        } catch (InterruptedException interrupted) {
            Thread.currentThread().interrupt();
        } catch (RejectedExecutionException stopped) {
            // Concurrent unload. Leave any remaining PCM in its original state.
        } finally {
            pcm.position(origin);
            if (left != 0) {
                position = 0;
                bypassed += left;
            }
        }
        return left == 0 && !closed.get() && generation.get() == epoch;
    }

    void startTask(String id, float[] parameters, Consumer<String> done) {
        if (id == null || id.isEmpty() || id.length() > Wire.MAX_ID || closed.get()) {
            EVENTS.execute(() -> done.accept(Wire.error("任务标识无效或插件已停用")));
            return;
        }
        Task next = new Task(ticket.incrementAndGet(), Objects.requireNonNull(done));
        if (!task.compareAndSet(null, next)) {
            next.timeout.cancel(false);
            EVENTS.execute(() -> done.accept(Wire.error("请先完成当前任务")));
            return;
        }
        float[] values = normalized(parameters);
        try {
            control.execute(() -> {
                try {
                    if (!opened.await(OPEN_NS, TimeUnit.NANOSECONDS) || closed.get()) {
                        taskFailed(next, "插件尚未就绪", false);
                        return;
                    }
                    if (task.get() != next) return;
                    send(Wire.TASK, data -> {
                        data.writeLong(next.id);
                        data.writeString(id);
                        Wire.writeParameters(data, values);
                    });
                } catch (InterruptedException interrupted) {
                    Thread.currentThread().interrupt();
                    taskFailed(next, "任务被中断", false);
                } catch (RemoteException | RuntimeException failure) {
                    taskFailed(next, "无法启动插件任务", false);
                }
            });
        } catch (RejectedExecutionException stopped) {
            taskFailed(next, "插件已停用", false);
        }
    }

    void cancelTask() {
        Task current = task.get();
        if (current != null) taskFailed(current, null, true);
    }

    private void finish(Task current, String json) {
        if (!task.compareAndSet(current, null)) return;
        current.timeout.cancel(false);
        current.done.accept(json);
    }

    private void taskFailed(Task current, String message, boolean cancel) {
        if (!task.compareAndSet(current, null)) return;
        current.timeout.cancel(false);
        if (cancel && !closed.get()) {
            try {
                control.execute(() -> {
                    try {
                        send(Wire.CANCEL, data -> data.writeLong(current.id));
                    } catch (RemoteException | RuntimeException ignored) {
                        // The task is already invalid locally.
                    }
                });
            } catch (RejectedExecutionException ignored) {
                // Closing the session also cancels its outstanding task.
            }
        }
        if (message != null) taskErrors.incrementAndGet();
        EVENTS.execute(() -> current.done.accept(Wire.error(message == null ? "任务已取消" : message)));
    }

    String stats() {
        return "{\"ready\":" + (ready && !closed.get()) + ",\"frames\":" + frames
                + ",\"changed\":" + changed + ",\"errors\":" + errors.get()
                + ",\"blocks\":" + blocks + ",\"bypassed\":" + bypassed
                + ",\"misses\":" + misses + ",\"resets\":" + resets
                + ",\"sampleRate\":" + rate + ",\"channels\":" + channels
                + ",\"lastUs\":" + lastUs + ",\"peakUs\":" + peakUs
                + ",\"peakLateUs\":" + peakLateUs
                + ",\"taskErrors\":" + taskErrors.get() + windowStats + "}";
    }

    private void fail(String reason) {
        shutdown(reason);
    }

    @Override
    public void close() {
        shutdown(null);
    }

    private void shutdown(String reason) {
        if (!closed.compareAndSet(false, true)) return;
        ready = false;
        windows.close();
        openTimeout.cancel(false);
        opened.countDown();
        Block block = pending.getAndSet(null);
        if (block != null) block.output.countDown();
        Task current = task.get();
        if (current != null) taskFailed(current, "插件已停用", false);
        control.shutdown();
        transport.execute(() -> {
            try {
                send(Wire.CLOSE, null);
            } catch (RemoteException | RuntimeException ignored) {
                // A dead process has already released its side of the region.
            } finally {
                synchronized (regionLock) {
                    if (mapping != null) SharedMemory.unmap(mapping);
                    mapping = null;
                }
                try {
                    remote.unlinkToDeath(death, 0);
                } catch (RuntimeException ignored) {
                    // A failed initial connection may never have linked.
                }
            }
        });
        transport.shutdown();
        if (reason != null) {
            errors.incrementAndGet();
            EVENTS.execute(() -> failure.accept(reason));
        }
    }
}
