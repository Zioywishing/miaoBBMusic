package com.miaobili.extension;

import android.annotation.TargetApi;
import android.app.Service;
import android.content.ComponentName;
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
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.ThreadPoolExecutor;
import java.util.concurrent.TimeUnit;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicReference;

/** Private MBX worker. Each explicit host binding owns its DSP and shared PCM region. */
@TargetApi(27)
public abstract class AudioPluginService extends Service {
    /** Created and released on this binding's serial audio worker. */
    protected interface Processor {
        /** Called before the first block and after a discontinuity, seek or format change. */
        void reset(int sampleRate, int channels);

        /**
         * Overwrite interleaved, signed PCM16 in place. The native-order direct
         * buffer starts at zero and has exactly frames * channels * 2 bytes.
         * positionFrames counts frames since reset. The parameters are normalized
         * to [0, 1]. Both arguments are reused. Do not retain the parameters,
         * the buffer, a view of it, or its native address.
         */
        void process(ByteBuffer pcm, int frames, int sampleRate, int channels,
                     long positionFrames, float[] parameters);

        WindowProcessor windows();
        /** May run alongside PCM. Serialized with model preparation and window processing. */
        String runTask(String id, float[] parameters, CancellationSignal signal) throws Exception;
        void close();
    }

    protected abstract Processor createProcessor(Intent binding) throws Exception;

    /** A temporary lack of output. The host may request the next window. */
    protected static final class WindowNotReadyException extends RuntimeException {
        private static final long serialVersionUID = 1L;
        public WindowNotReadyException() {}
    }

    /** The window worker owns preparation, inference and release. */
    protected interface WindowProcessor {
        boolean mixPresets();
        /** Two planes contain vocals followed by backing, each interleaved stereo. */
        boolean dualStems();
        /** Return after a successful real inference. Repeated calls must be safe. */
        void prepare(CancellationSignal cancel) throws Exception;
        /** Return finite stereo samples for each output plane. */
        float[] separate(float[] stereo, int sampleRate, long startUs, CancellationSignal cancel,
                         float[] parameters, long epoch, long deadlineNs) throws Exception;
        void close();
    }

    /** Private one-way transport between the host and its own worker process. */
    public static final class Wire {
        private Wire() {}
        public static final String TOKEN = "com.miaobili.lim.MBX3_WORKER";
        public static final String CALLBACK = TOKEN + ".Callback";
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
        // Every READY carries exactly one capability word, including PCM and task bindings.
        public static final int WINDOWS = 1;
        public static final int MIX_PRESETS = 2;
        public static final int DUAL_STEMS = 4;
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
         * selector changes both effective gains atomically. */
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
            if (data.dataAvail() < Integer.BYTES) throw new IllegalArgumentException("missing parameters");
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
        return notifyClient(client, code, ticket, message, 0);
    }

    private static boolean notifyClient(IBinder client, int code, long ticket, String message,
                                        int windowFlags) {
        Parcel out = Parcel.obtain();
        try {
            out.writeInterfaceToken(Wire.CALLBACK);
            out.writeLong(ticket);
            if (message != null) out.writeString(message);
            if (code == Wire.READY) out.writeInt(windowFlags);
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
        if (intent == null || !Wire.TOKEN.equals(intent.getAction())
                || !new ComponentName(this, getClass()).equals(intent.getComponent())
                || intent.getData() == null) return null;
        String id = intent.getStringExtra("mbx_id");
        String revision = intent.getStringExtra("mbx_rev");
        String instance = intent.getData().getLastPathSegment();
        if (id == null || id.isEmpty() || revision == null || revision.isEmpty()
                || instance == null || intent.getData().getPathSegments().size() != 2) return null;
        String key = intent.getDataString();
        try {
            if (!("mbx://plugin/" + revision + "/" + UUID.fromString(instance)).equals(key)) return null;
        } catch (IllegalArgumentException malformed) {
            return null;
        }
        Endpoint endpoint = endpoints.get(key);
        if (endpoint == null) {
            endpoint = new Endpoint(new Intent(intent));
            endpoints.put(key, endpoint);
        }
        return endpoint;
    }

    @Override
    public final boolean onUnbind(Intent intent) {
        Endpoint endpoint = endpoints.remove(intent.getDataString());
        if (endpoint != null) endpoint.close();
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
                if (active != null) {
                    active.shutdown();
                    active = null;
                }
                audio.execute(windowWorker::shutdown);
                audio.shutdown();
            }
        }

        // One callback capability and death token per binding URI. A reconnect
        // gets a new URI and cannot replace this endpoint's session.
        private final Object sessions = new Object();
        private final ExecutorService audio = Executors.newSingleThreadExecutor(
                work -> Wire.audioThread(work, "LIM plugin audio"));
        // Tasks never occupy the PCM worker. Models and tasks share one serial queue.
        private final ThreadPoolExecutor windowWorker = new ThreadPoolExecutor(
                1, 1, 0L, TimeUnit.MILLISECONDS, new LinkedBlockingQueue<>(),
                r -> new Thread(r, "LIM worker jobs"));
        private Session active;
        private boolean destroyed;

        @Override
        protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
                throws RemoteException {
            if (code < Wire.OPEN || code > Wire.WINDOW_CANCEL) {
                return super.onTransact(code, data, reply, flags);
            }
            if (Binder.getCallingUid() != Process.myUid() || (flags & IBinder.FLAG_ONEWAY) == 0) {
                return false;
            }
            data.enforceInterface(Wire.TOKEN);
            if (data.dataSize() > 4096) return true;
            IBinder client = data.readStrongBinder();
            if (client == null) return true;
            if (code == Wire.OPEN) {
                open(client, data);
                return true;
            }
            Session session;
            synchronized (sessions) {
                session = active;
                if (destroyed || session == null || session.closing.get() || session.client != client) {
                    return true;
                }
            }
            try {
                switch (code) {
                    case Wire.PROCESS: session.enqueue(data); break;
                    case Wire.TASK: session.start(data); break;
                    case Wire.CANCEL:
                        if (data.dataAvail() != Long.BYTES) throw new IllegalArgumentException("cancel size");
                        session.cancel(data.readLong());
                        break;
                    case Wire.CLOSE:
                        if (data.dataAvail() != 0) throw new IllegalArgumentException("close size");
                        close();
                        break;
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

        private void open(IBinder client, Parcel data) {
            synchronized (sessions) {
                if (destroyed || active != null) return;
                SharedMemory memory = SharedMemory.CREATOR.createFromParcel(data);
                if (memory == null || memory.getSize() != Wire.BYTES || data.dataAvail() != 0) {
                    if (memory != null) memory.close();
                    return;
                }
                active = new Session(client, memory);
                audio.execute(active::prepare);
            }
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
                    region = memory.mapReadWrite();
                    processor = createProcessor(binding);
                    if (processor == null) throw new IllegalStateException();
                    WindowProcessor provider = processor.windows();
                    int flags = 0;
                    if (provider != null) {
                        windows = new WindowSession(windowWorker, provider,
                                (id, error) -> send(Wire.WINDOW_RESULT, id, error));
                        flags = Wire.WINDOWS;
                        if (provider.mixPresets()) flags |= Wire.MIX_PRESETS;
                        if (provider.dualStems()) flags |= Wire.DUAL_STEMS;
                    }
                    prepared = true;
                    busy.set(false);
                    if (!closing.get() && !notifyClient(client, Wire.READY, 0, null, flags)) Endpoint.this.close();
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
                if (ticket <= 0 || frames <= 0 || frames > Wire.MAX_FRAMES || count <= 0 || count > Wire.MAX_CHANNELS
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
                if (!prepared || ticket <= 0 || id == null || id.isEmpty() || id.length() > Wire.MAX_ID) {
                    send(Wire.RESULT, ticket, Wire.error("任务标识无效"));
                    return;
                }
                Job next = new Job(ticket, id, parameters);
                synchronized (sessions) {
                    if (closing.get()) return;
                    if (job.compareAndSet(null, next)) {
                        windowWorker.execute(next);
                        return;
                    }
                }
                send(Wire.RESULT, ticket, Wire.error("上一任务尚未结束"));
            }

            void cancel(long ticket) {
                Job current = job.get();
                if (current != null && current.ticket == ticket) current.cancelJob();
            }

            private final class Job implements Runnable {
                final long ticket;
                final String id;
                final float[] parameters;
                final CancellationSignal signal = new CancellationSignal();
                final AtomicBoolean cancelled = new AtomicBoolean();

                Job(long ticket, String id, float[] parameters) {
                    this.ticket = ticket;
                    this.id = id;
                    this.parameters = parameters;
                }

                void cancelJob() {
                    if (!cancelled.compareAndSet(false, true)) return;
                    // A plugin may install a blocking cancellation listener.
                    new Thread(signal::cancel, "LIM plugin cancel").start();
                }

                @Override
                public void run() {
                    String result;
                    try {
                        if (cancelled.get() || closing.get()) return;
                        if (windows == null) Wire.priority(Process.THREAD_PRIORITY_BACKGROUND);
                        result = processor.runTask(id, parameters, signal);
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
                if (!closing.get() && !notifyClient(client, code, ticket, message)) Endpoint.this.close();
            }

            void fail(String message) {
                send(Wire.FAILED, 0, message);
                Endpoint.this.close();
            }

            @Override
            public void binderDied() {
                Endpoint.this.close();
            }

            // Called once under the endpoint lock, before either executor stops.
            void shutdown() {
                closing.set(true);
                Job current = job.get();
                if (current != null) current.cancelJob();
                audio.execute(this::release);
            }

            // The DSP may still be using the native address. Unmap only after
            // that callback and its processor close have returned.
            private void release() {
                if (windows != null) windows.close();
                try {
                    if (processor != null) processor.close();
                } catch (Throwable ignored) {
                    // A faulty destructor must not prevent cleanup.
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
