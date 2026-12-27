package com.miaobili.extension;

import android.annotation.TargetApi;
import android.app.Service;
import android.content.Intent;
import android.os.Binder;
import android.os.CancellationSignal;
import android.os.IBinder;
import android.os.Parcel;
import android.os.Process;
import android.os.RemoteException;
import android.os.SharedMemory;
import android.util.JsonReader;
import android.util.JsonToken;

import org.json.JSONObject;

import java.io.IOException;
import java.io.StringReader;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.HashMap;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

/**
 * Base service for an independent Android audio extension APK (API 27+).
 * Export a subclass with the ACTION intent filter. An isolated process is
 * supported. The host supplies all samples via a session-specific shared region.
 * By default, one client UID per service instance. Reconnecting that UID
 * replaces the active session. The next processor starts after the previous one is closed.
 */
@TargetApi(27)
public abstract class AudioPluginService extends Service {
    public static final String ACTION = "com.miaobili.lim.AUDIO_PLUGIN_V1";

    /** Each session owns one processor. All three calls run on its serial audio worker. */
    public interface Processor {
        /** Called before the first block and after a discontinuity, seek or format change. */
        default void reset(int sampleRate, int channels) {}

        /**
         * Overwrite interleaved, signed PCM16 in place. The native-order direct
         * buffer starts at zero and has exactly frames * channels * 2 bytes.
         * positionFrames counts frames since reset. The parameters are normalized
         * to [0, 1]. Both arguments are reused. Do not retain the parameters,
         * the buffer, a view of it, or its native address.
         */
        void process(ByteBuffer pcm, int frames, int sampleRate, int channels,
                     long positionFrames, float[] parameters);

        /** Release any native state. */
        default void close() {}
    }

    /** Create independent DSP state on the audio worker, never on the service main thread. */
    protected Processor createProcessor() {
        throw new UnsupportedOperationException("Expected a processor factory");
    }

    /**
     * Private hosts may opt into one endpoint per explicit binding URI. The
     * default keeps the standalone APK's single-client and reconnect policy.
     * Called on the service main thread. Never resolve or load plugins here.
     */
    protected boolean independentBindings() { return false; }

    /** Runs on this binding's audio worker. No plugin state is service-global. */
    protected Processor createProcessor(Intent binding) throws Exception {
        return createProcessor();
    }

    /** Optional, instance-scoped replacements for the two legacy service hooks. */
    protected interface BoundProcessor extends Processor {
        default WindowProcessor windows() { return null; }
        String runTask(String id, float[] parameters, CancellationSignal signal) throws Exception;
    }

    /**
     * Optional non-realtime job. Runs concurrently with process() on its own
     * thread. Poll cancellation.throwIfCanceled() between chunks of work.
     * Return one JSON object of at most 16,384 characters.
     */
    protected String runTask(String id, float[] parameters, CancellationSignal cancellation)
            throws Exception {
        return Wire.error("此插件不支持后台任务");
    }

    /** A temporary lack of output. The host may request the next window. */
    public static final class WindowNotReadyException extends RuntimeException {
        private static final long serialVersionUID = 1L;
    }

    /**
     * Optional vocal provider. prepare, separate, close and this service's
     * runTask callbacks are serialized on one dedicated worker. The factory
     * itself runs before READY and must not load a model. No PCM crosses JSON.
     */
    public interface WindowProcessor {
        /** True only when parameter 2 is the optional four-way mix selector. */
        default boolean mixPresets() { return false; }
        /** Concatenate whole vocal and backing planes in the output region. */
        default boolean dualStems() { return false; }
        /** Return after a successful real inference. Repeated calls must be safe. */
        void prepare(CancellationSignal cancel) throws Exception;
        /** Equal-length, finite, interleaved stereo float32 vocals, starting at startUs. */
        float[] separate(float[] stereo, int sampleRate, long startUs,
                         CancellationSignal cancel) throws Exception;
        /** A dual provider may return an empty array to intentionally skip a window. */
        default float[] separate(float[] stereo, int sampleRate, long startUs,
                                 CancellationSignal cancel, float[] parameters, long epoch,
                                 long deadlineNs) throws Exception {
            return separate(stereo, sampleRate, startUs, cancel);
        }
        default void close() {}
    }

    /** Returning null keeps the exact V1 READY message and per-block processing. */
    protected WindowProcessor createWindowProcessor() { return null; }

    /** V1 transport shared by the host and the standalone SDK. All calls are one-way. */
    public static final class Wire {
        private Wire() {}
        public static final String CALLBACK = ACTION + ".Callback";
        public static final int OPEN = IBinder.FIRST_CALL_TRANSACTION;
        public static final int PROCESS = OPEN + 1;
        public static final int TASK = OPEN + 2;
        public static final int CANCEL = OPEN + 3;
        public static final int CLOSE = OPEN + 4;
        public static final int WINDOW_PREPARE = CLOSE + 1;
        public static final int WINDOW_RUN = CLOSE + 2;
        public static final int WINDOW_CANCEL = CLOSE + 3;
        public static final int READY = IBinder.FIRST_CALL_TRANSACTION;
        public static final int PROCESSED = READY + 1;
        public static final int FAILED = READY + 2;
        public static final int RESULT = READY + 3;
        public static final int WINDOW_RESULT = RESULT + 1;
        public static final int VOCAL_WINDOW = 0x564F434C; // VOCL
        public static final int WINDOW_VERSION = 1;
        public static final int MIX_PRESETS = 1;
        public static final int DUAL_STEMS = 2;
        // Reserved WINDOW_RESULT control values. Success remains an empty string.
        public static final String WINDOW_SKIPPED = "MBX_SKIP";
        public static final String WINDOW_NOT_READY = "MBX_NOT_READY";
        public static final String WINDOW_UNSUPPORTED = "MBX_UNSUPPORTED";
        public static final int BYTES = 64 * 1024;
        public static final int MAX_FRAMES = 4096;
        public static final int MAX_CHANNELS = 32;
        // An entire 16 KiB manifest cannot declare this many non-empty controls.
        public static final int MAX_PARAMETERS = 16384 / 16;
        public static final int MAX_ID = 128;
        public static final int MAX_RESULT = 16 * 1024;

        public static boolean validWindow(int frames, int rate) {
            return (rate == 44100 || rate == 48000) && frames > 0 && frames <= rate * 578 / 100;
        }

        public static void requireFinite(float[] samples) {
            for (float v : samples) if (!Float.isFinite(v)) {
                throw new IllegalArgumentException("非有限窗口采样");
            }
        }

        /** The first two controls are always vocal and backing. An optional
         * selector lets a single v1 set() atomically change both effective gains. */
        public static float[] windowGains(float[] values, boolean presets) {
            if (values.length < 2) return new float[]{0f, 1f};
            if (!presets || values.length < 3) return values;
            float[] mix = values.clone();
            switch (Math.round(values[2] * 3f)) {
                case 1: mix[0] = 0; mix[1] = 1; break;
                case 2: mix[0] = 1; mix[1] = 1; break;
                case 3: mix[0] = 1; mix[1] = 0; break;
                default: break;
            }
            return mix;
        }

        /** Raise only the two dedicated workers, never a pooled Binder thread. */
        public static Thread audioThread(Runnable work, String name) {
            return new Thread(() -> {
                priority(Process.THREAD_PRIORITY_AUDIO);
                work.run();
            }, name);
        }

        private static void priority(int value) {
            try {
                Process.setThreadPriority(value);
            } catch (SecurityException | IllegalArgumentException ignored) {
                // Some devices restrict priority changes in isolated services.
            }
        }

        public static String error(String message) {
            return "{\"error\":" + JSONObject.quote(message) + "}";
        }

        public static boolean isObject(String result) {
            if (result == null || result.length() > MAX_RESULT) return false;
            try (JsonReader reader = new JsonReader(new StringReader(result))) {
                if (reader.peek() != JsonToken.BEGIN_OBJECT) return false;
                reader.skipValue();
                return reader.peek() == JsonToken.END_DOCUMENT;
            } catch (IOException | RuntimeException ignored) {
                return false;
            }
        }

        public static void writeParameters(Parcel data, float[] values) {
            data.writeInt(values.length);
            for (float value : values) data.writeFloat(value);
        }

        static float[] readParameters(Parcel data, float[] reuse) {
            int n = data.readInt();
            if (n < 0 || n > MAX_PARAMETERS || data.dataAvail() != n * 4) {
                throw new IllegalArgumentException("parameter count");
            }
            float[] result = reuse != null && reuse.length == n ? reuse : new float[n];
            for (int i = 0; i < n; i++) {
                float value = data.readFloat();
                if (!(value >= 0 && value <= 1)) throw new IllegalArgumentException("parameter");
                result[i] = value;
            }
            return result;
        }
    }

    private static boolean notifyClient(IBinder client, int code, long ticket, String message) {
        return notifyClient(client, code, ticket, message, -1);
    }

    private static boolean notifyClient(IBinder client, int code, long ticket, String message,
                                        int windowFlags) {
        Parcel out = Parcel.obtain();
        try {
            out.writeInterfaceToken(Wire.CALLBACK);
            out.writeLong(ticket);
            if (message != null) out.writeString(message);
            if (code == Wire.READY && windowFlags >= 0) {
                out.writeInt(Wire.VOCAL_WINDOW);
                out.writeInt(Wire.WINDOW_VERSION);
                out.writeInt(windowFlags);
            }
            return client.transact(code, out, null, IBinder.FLAG_ONEWAY);
        } catch (RemoteException | RuntimeException gone) {
            return false;
        } finally {
            out.recycle();
        }
    }

    // Service lifecycle callbacks are confined to Android's main thread.
    private final Map<String, Endpoint> endpoints = new HashMap<>();

    @Override
    public final IBinder onBind(Intent intent) {
        if (intent == null || !ACTION.equals(intent.getAction())) return null;
        String key = independentBindings() ? intent.getDataString() : "";
        if (key == null) return null;
        Endpoint endpoint = endpoints.get(key);
        if (endpoint == null) {
            endpoint = new Endpoint(new Intent(intent));
            endpoints.put(key, endpoint);
        }
        return endpoint;
    }

    @Override
    public boolean onUnbind(Intent intent) {
        if (independentBindings()) {
            Endpoint endpoint = endpoints.remove(intent.getDataString());
            if (endpoint != null) endpoint.close();
        }
        return false;
    }

    @Override
    public void onDestroy() {
        for (Endpoint endpoint : endpoints.values()) endpoint.close();
        endpoints.clear();
        super.onDestroy();
    }

    private final class Endpoint extends Binder {
        private final Intent binding;

        Endpoint(Intent binding) { this.binding = binding; }

        void close() {
            synchronized (sessions) {
                if (destroyed) return;
                destroyed = true;
                if (active != null) active.shutdown();
                audio.execute(windowWorker::shutdown);
                audio.shutdown();
            }
        }

        // The client's callback Binder is both a capability and a death token.
        // runTask() can see service-wide measurements, so never share an instance
        // between UIDs or let two processors run concurrently during a reconnect.
        private final Object sessions = new Object();
        private final ExecutorService audio = Executors.newSingleThreadExecutor(
                work -> Wire.audioThread(work, "LIM plugin audio"));
        // Shared across reconnects so the old processor closes before the next
        // worker can allocate a model. An ordinary V1 service starts no extra thread.
        private final ThreadPoolExecutor windowWorker = new ThreadPoolExecutor(
                1, 1, 0L, TimeUnit.MILLISECONDS, new LinkedBlockingQueue<>(),
                r -> new Thread(r, "LIM vocal windows"));
        private int ownerUid = -1;
        private Session active;
        private Thread retiringTask; // Only accessed on the audio worker.
        private boolean destroyed;

        @Override
        protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
                throws RemoteException {
            if (code < Wire.OPEN || code > Wire.WINDOW_CANCEL) {
                return super.onTransact(code, data, reply, flags);
            }
            data.enforceInterface(ACTION);
            if (data.dataSize() > 4096) return true;
            IBinder client = data.readStrongBinder();
            if (client == null) return true;
            int uid = Binder.getCallingUid();
            if (code == Wire.OPEN) {
                open(uid, client, data);
                return true;
            }
            Session session;
            synchronized (sessions) {
                session = active;
                if (destroyed || uid != ownerUid || session == null || session.client != client) {
                    return true;
                }
            }
            try {
                switch (code) {
                    case Wire.PROCESS: session.enqueue(data); break;
                    case Wire.TASK: session.start(data); break;
                    case Wire.CANCEL: session.cancel(data.readLong()); break;
                    case Wire.CLOSE: session.shutdown(); break;
                    case Wire.WINDOW_PREPARE:
                    case Wire.WINDOW_RUN:
                    case Wire.WINDOW_CANCEL:
                        if (!session.prepared || session.windows == null) {
                            throw new IllegalArgumentException("windows not offered");
                        }
                        session.windows.receive(code, data);
                        break;
                    default: break;
                }
            } catch (RuntimeException invalid) {
                session.fail("音频插件请求无效");
            }
            return true;
        }

        private void open(int uid, IBinder client, Parcel data) {
            Session old;
            synchronized (sessions) {
                if (destroyed || (active != null && client == active.client)) return;
                old = active;
                if (ownerUid == -1 || uid == ownerUid) {
                    SharedMemory memory = SharedMemory.CREATOR.createFromParcel(data);
                    if (memory == null || memory.getSize() != Wire.BYTES || data.dataAvail() != 0) {
                        if (memory != null) memory.close();
                        return;
                    }
                    ownerUid = uid;
                    if (old != null) old.shutdown();
                    active = new Session(client, memory);
                    audio.execute(active::prepare);
                    if (old == null) return;
                } else {
                    old = null;
                }
            }
            if (old == null) notifyClient(client, Wire.FAILED, 0, "插件服务已由其他应用占用");
            else notifyClient(old.client, Wire.FAILED, 0, "插件会话已被新连接替换");
        }

        @TargetApi(27)
        private final class Session implements IBinder.DeathRecipient {
            final IBinder client;
            final SharedMemory memory;
            final AtomicBoolean closing = new AtomicBoolean();
            final AtomicBoolean busy = new AtomicBoolean(true);
            final AtomicReference<Job> job = new AtomicReference<>();
            private Processor processor;
            private WindowSession windows;
            private ByteBuffer region, block;
            private float[] parameters;
            private volatile boolean prepared;
            private int rate, channels;
            private long position;

            Session(IBinder client, SharedMemory memory) {
                this.client = client;
                this.memory = memory;
            }

            void prepare() {
                try {
                    client.linkToDeath(this, 0);
                    if (closing.get()) return;
                    // A cancelled task may still be reading the previous meter.
                    // Only a reconnect waits, and only before accepting any PCM.
                    if (retiringTask != null) {
                        retiringTask.join(1000);
                        if (retiringTask.isAlive()) {
                            fail("插件上一会话的任务未能及时退出");
                            return;
                        }
                        retiringTask = null;
                    }
                    region = memory.mapReadWrite();
                    processor = createProcessor(binding);
                    if (processor == null) throw new IllegalStateException();
                    WindowProcessor provider = processor instanceof BoundProcessor
                            ? ((BoundProcessor) processor).windows() : createWindowProcessor();
                    int flags = -1;
                    if (provider != null) {
                        windows = new WindowSession(windowWorker, provider,
                                (id, error) -> send(Wire.WINDOW_RESULT, id, error));
                        flags = provider.mixPresets() ? Wire.MIX_PRESETS : 0;
                        if (provider.dualStems()) flags |= Wire.DUAL_STEMS;
                    }
                    prepared = true;
                    busy.set(false);
                    if (!closing.get() && !notifyClient(client, Wire.READY, 0, null, flags)) shutdown();
                } catch (Throwable error) {
                    fail("插件初始化失败 · " + error.getClass().getSimpleName());
                }
            }

            void enqueue(Parcel data) {
                long ticket = data.readLong();
                int frames = data.readInt();
                int sampleRate = data.readInt();
                int count = data.readInt();
                long offset = data.readLong();
                if (frames <= 0 || frames > Wire.MAX_FRAMES || count <= 0 || count > Wire.MAX_CHANNELS
                        || frames * count * 2 > Wire.BYTES || sampleRate <= 0 || offset < 0
                        || !busy.compareAndSet(false, true)) {
                    throw new IllegalArgumentException("invalid or overlapping block");
                }
                parameters = Wire.readParameters(data, parameters);
                audio.execute(() -> {
                    if (closing.get()) return;
                    try {
                        if (offset == 0) {
                            processor.reset(sampleRate, count);
                        } else if (offset != position || rate != sampleRate || channels != count) {
                            throw new IllegalStateException("discontinuity without reset");
                        }
                        int bytes = frames * count * 2;
                        if (block == null || block.capacity() != bytes) {
                            region.limit(bytes);
                            block = region.slice();
                        }
                        block.clear();
                        block.order(ByteOrder.nativeOrder());
                        processor.process(block, frames, sampleRate, count, offset, parameters);
                        position = offset + frames;
                        rate = sampleRate;
                        channels = count;
                        busy.set(false);
                        send(Wire.PROCESSED, ticket, null);
                    } catch (Throwable error) {
                        fail("插件音频处理失败 · " + error.getClass().getSimpleName());
                    }
                });
            }

            void start(Parcel data) {
                long ticket = data.readLong();
                String id = data.readString();
                float[] parameters = Wire.readParameters(data, null);
                if (!prepared || id == null || id.isEmpty() || id.length() > Wire.MAX_ID) {
                    send(Wire.RESULT, ticket, Wire.error("任务标识无效"));
                    return;
                }
                Job next = new Job(ticket, id, parameters);
                synchronized (sessions) {
                    if (closing.get()) return;
                    if (job.compareAndSet(null, next)) {
                        if (windows == null) next.start();
                        else windowWorker.execute(next);
                        return;
                    }
                }
                send(Wire.RESULT, ticket, Wire.error("上一任务尚未结束"));
            }

            void cancel(long ticket) {
                Job current = job.get();
                if (current != null && current.ticket == ticket) current.cancelJob();
            }

            private final class Job extends Thread {
                final long ticket;
                final String id;
                final float[] parameters;
                final CancellationSignal signal = new CancellationSignal();
                final AtomicBoolean cancelled = new AtomicBoolean();

                Job(long ticket, String id, float[] parameters) {
                    super("LIM plugin task");
                    this.ticket = ticket;
                    this.id = id;
                    this.parameters = parameters;
                }

                void cancelJob() {
                    if (!cancelled.compareAndSet(false, true)) return;
                    // A plugin may install a blocking cancellation listener.
                    new Thread(() -> {
                        interrupt();
                        signal.cancel();
                    }, "LIM plugin cancel").start();
                }

                @Override
                public void run() {
                    String result;
                    try {
                        if (cancelled.get() || closing.get()) return;
                        if (windows == null) Wire.priority(Process.THREAD_PRIORITY_BACKGROUND);
                        result = processor instanceof BoundProcessor
                                ? ((BoundProcessor) processor).runTask(id, parameters, signal)
                                : runTask(id, parameters, signal);
                        if (!Wire.isObject(result)) result = Wire.error("插件任务返回了无效的 JSON 对象");
                    } catch (Throwable error) {
                        result = Wire.error("插件任务失败 · " + error.getClass().getSimpleName());
                    } finally {
                        job.compareAndSet(this, null);
                    }
                    if (!cancelled.get()) send(Wire.RESULT, ticket, result);
                }
            }

            private void send(int code, long ticket, String message) {
                if (!closing.get() && !notifyClient(client, code, ticket, message)) shutdown();
            }

            void fail(String message) {
                send(Wire.FAILED, 0, message);
                shutdown();
            }

            @Override
            public void binderDied() {
                shutdown();
            }

            void shutdown() {
                synchronized (sessions) {
                    if (!closing.compareAndSet(false, true)) return;
                    if (active == this) active = null;
                    Job current = job.get();
                    if (current != null) current.cancelJob();
                    audio.execute(this::release);
                }
            }

            // The DSP may still be using the native address. Unmap only after
            // that callback and its processor close have returned.
            private void release() {
                if (windows != null) windows.close();
                Job current = job.get();
                if (current != null) retiringTask = current;
                try {
                    if (processor != null) processor.close();
                } catch (Throwable ignored) {
                    // A faulty destructor must not prevent cleanup or reconnect.
                } finally {
                    if (region != null) SharedMemory.unmap(region);
                    memory.close();
                    try {
                        client.unlinkToDeath(this, 0);
                    } catch (RuntimeException ignored) {
                        // The host may have died before prepare completed.
                    }
                }
            }
        }
    }
}
