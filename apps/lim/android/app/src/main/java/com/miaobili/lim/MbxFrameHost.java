package com.miaobili.lim;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.ServiceConnection;
import android.hardware.HardwareBuffer;
import android.os.Binder;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.Parcel;
import android.os.RemoteException;
import org.json.JSONException;
import org.json.JSONObject;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicLong;
import java.util.function.IntConsumer;

/** One revision per connection. Only the private IPC lane waits for the worker.
 * An in-flight request owns buffer references until the reply, even on timeout. */
final class MbxFrameHost {
    private final Context context;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService io = Executors.newSingleThreadExecutor(r -> new Thread(r,"mbx-frame-ipc"));
    private final AtomicLong serial = new AtomicLong();
    private volatile Session selected;
    volatile boolean allowed;
    volatile float refreshHz = 60;
    // Size of the last EGL image submitted to the player's TextureView.
    // A direct codec frame uses Media3's own video dimensions instead.
    volatile android.util.Size displayedBuffer;
    Runnable changed;

    MbxFrameHost(Context ctx) { context = ctx.getApplicationContext(); }
    long nextEpoch() { return serial.incrementAndGet(); }
    Session active() {
        Session s = selected;
        return allowed && s != null && s.ready ? s : null;
    }
    boolean ready() { Session s=selected; return s != null && s.ready; }
    String error() { Session s=selected; return s == null ? "" : s.error; }
    String status() { Session s=selected; return s == null ? "" : s.status; }
    JSONObject stats(JSONObject data) throws JSONException {
        Session s = selected;
        if (s == null) return data;
        return data.put("ready",s.ready).put("frames",s.frames).put("changed",s.changedFrames)
                .put("submitted",s.submitted).put("completed",s.completed)
                .put("coalesced",s.coalesced).put("presented",s.presented).put("inserted",s.inserted).put("late",s.late)
                .put("inputWaits",s.inputWaits).put("outputWaits",s.outputWaits)
                .put("decoderResets",s.decoderResets)
                .put("bypassed",s.bypassed).put("lastUs",s.lastUs).put("errors",s.errors)
                .put("width",s.width).put("height",s.height).put("epoch",s.epoch)
                .put("targetFps",s.targetFps).put("detail",s.detail)
                .put("effectiveFps", Math.min(refreshHz,s.targetFps));
    }

    void set(ExtensionCatalog.Entry entry, float[] parameters) {
        Session old = selected;
        if (old != null && entry != null && old.entry.grant().equals(entry.grant()) && old.error.isEmpty()) {
            old.params = parameters.clone();
            return;
        }
        selected = null;
        if (old != null) old.stop();
        if (entry != null) {
            Session s = new Session(entry, parameters.clone());
            selected = s;
            s.bind();
        }
    }
    void close() { set(null,null); io.shutdown(); }

    final class Session implements ServiceConnection {
        final ExtensionCatalog.Entry entry;
        final String mode;
        volatile int targetFps;
        volatile String detail = "";
        final IBinder token = new Binder();
        private final AtomicBoolean busy = new AtomicBoolean();
        private final AtomicLong requests = new AtomicLong();
        private IBinder service;
        private boolean bound;
        volatile boolean ready;
        volatile String status = "正在加载视频插件", error = "";
        volatile float[] params;
        volatile long frames, changedFrames, submitted, completed, inserted, late, bypassed,
                lastUs, errors, presented, coalesced, epoch, inputWaits, outputWaits, decoderResets;
        volatile int width, height;
        private final Runnable timeout = () -> fail("视频插件启动超时，已恢复原画");

        Session(ExtensionCatalog.Entry entry, float[] values) {
            this.entry = entry;
            params = values;
            mode = entry.metadata.optString("frameMode");
            targetFps = entry.metadata.optInt("targetFps");
        }
        void bind() {
            main.postDelayed(timeout,5000);
            try {
                bound = context.bindService(new Intent(context,MbxFrameService.class),this,Context.BIND_AUTO_CREATE);
                if (!bound) fail("无法绑定视频插件，已恢复原画");
            } catch (RuntimeException e) { fail("视频工作进程不可用，已恢复原画"); }
        }
        void fail(String why) {
            main.post(() -> {
                if (selected != this || !error.isEmpty()) return;
                error = why;
                errors++;
                stop();
                if (changed != null) changed.run();
            });
        }
        void stop() {
            ready = false;
            main.removeCallbacks(timeout);
            IBinder remote = service;
            service = null;
            if (remote != null) io.execute(() -> transact(remote,MbxFrameService.CLOSE,null));
            if (bound) {
                bound = false;
                context.unbindService(this);
            }
        }
        @Override public void onServiceConnected(ComponentName name, IBinder remote) {
            if (selected != this || !bound) return;
            service = remote;
            io.execute(() -> {
                int rc = transact(remote,MbxFrameService.OPEN,null);
                main.post(() -> {
                    if (selected != this || !bound || service != remote) return;
                    main.removeCallbacks(timeout);
                    if (rc != 0) { fail("视频插件初始化失败，已恢复原画"); return; }
                    status = "视频插件已就绪，等待适用的视频";
                    ready = true;
                    if (changed != null) changed.run();
                });
            });
        }
        @Override public void onServiceDisconnected(ComponentName name) { fail("视频插件已断开，已恢复原画"); }
        @Override public void onBindingDied(ComponentName name) { onServiceDisconnected(name); }
        @Override public void onNullBinding(ComponentName name) { onServiceDisconnected(name); }

        private int transact(IBinder remote, int code, java.util.function.Consumer<Parcel> write) {
            Parcel data = Parcel.obtain(), reply = Parcel.obtain();
            try {
                data.writeInterfaceToken(MbxFrameService.TOKEN);
                data.writeStrongBinder(token);
                if (code == MbxFrameService.OPEN) {
                    data.writeString(entry.id);
                    data.writeString(entry.revision);
                } else if (write != null) write.accept(data);
                if (!remote.transact(code,data,reply,0)) return -1;
                reply.readException();
                int rc=reply.readInt();
                if (code == MbxFrameService.FRAME && rc >= 0) {
                    String value=reply.readString();
                    if (value != null && !value.isEmpty()) detail=value;
                }
                return rc;
            } catch (RemoteException | RuntimeException e) { return -1; }
            finally { data.recycle(); reply.recycle(); }
        }

        boolean submit(long generation, long before, long now, long at, long deadline,
                HardwareBuffer a, HardwareBuffer b, HardwareBuffer output, float speed, IntConsumer finished) {
            if (active()!=this || !busy.compareAndSet(false,true)) return false;
            IBinder remote = service;
            float[] snapshot = params;
            long seq = requests.incrementAndGet();
            Runnable watchdog = () -> {
                if (requests.get()==seq && busy.get()) fail("视频插件无响应，已恢复原画");
            };
            main.postDelayed(watchdog,1500);
            try {
                io.execute(() -> {
                    long started = System.nanoTime();
                    int result = active()!=this || generation!=epoch || started>=deadline ? 2 :
                            transact(remote,MbxFrameService.FRAME,p -> {
                                p.writeLong(generation); p.writeLong(before); p.writeLong(now);
                                p.writeLong(at); p.writeLong(deadline); p.writeFloatArray(snapshot);
                                p.writeFloat(refreshHz); p.writeFloat(speed);
                                p.writeLong(presented); p.writeLong(late+bypassed+coalesced);
                                p.writeInt(a==null ? 0 : 1);
                                if (a!=null) a.writeToParcel(p,0);
                                b.writeToParcel(p,0);
                                output.writeToParcel(p,0);
                            });
                    lastUs = (System.nanoTime()-started)/1000;
                    main.removeCallbacks(watchdog);
                    if (result >= 0) {
                        if (result >> 8 > 0 && generation==epoch) targetFps = result >> 8;
                        result &= 255;
                    }
                    busy.set(false);
                    if (result < 0 || result > 2) fail("视频处理失败或格式不支持，已恢复原画");
                    finished.accept(snapshot == params ? result : 1);
                });
                submitted++;
                return true;
            } catch (java.util.concurrent.RejectedExecutionException closed) {
                main.removeCallbacks(watchdog);
                busy.set(false);
                return false;
            }
        }
    }
}
