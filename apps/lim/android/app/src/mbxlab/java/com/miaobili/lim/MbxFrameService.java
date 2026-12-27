package com.miaobili.lim;

import android.app.Service;
import android.content.Intent;
import android.hardware.HardwareBuffer;
import android.os.Binder;
import android.os.IBinder;
import android.os.Parcel;
import android.os.Process;
import android.os.RemoteException;

import java.nio.file.Files;
import java.nio.file.Path;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Owns one video provider in :mbxframes. No audio callback, UI thread or player
 * waits on this service. Create, process and destroy all use the same EGL thread. */
public final class MbxFrameService extends Service {
    static final String TOKEN = "com.miaobili.lim.frames.v2";
    static final int OPEN = IBinder.FIRST_CALL_TRANSACTION, FRAME = OPEN + 1, CLOSE = OPEN + 2;
    private static native long open(String[] libraries, String assets, String cache);
    private static native int process(long ptr, int mode, HardwareBuffer a, HardwareBuffer b,
            HardwareBuffer out, int w, int h, long epoch, long before, long now, long target,
            long deadlineNs, float[] parameters, float hz, float speed, long presented, long missed, byte[] detail);
    private static native void close(long ptr);

    private final ExecutorService gpu = Executors.newSingleThreadExecutor();
    private IBinder owner;
    private long instance;
    private int mode, count;

    private void retire() {
        if (instance != 0) close(instance);
        instance = 0;
        owner = null;
    }

    private int start(IBinder token, String id, String revision) throws Exception {
        MbxApplication.Bundle bundle = ((MbxApplication)getApplication()).resolve(id,revision);
        if (!MbxStoreCapabilities.FRAMES.equals(bundle.provider)) return -1;
        retire();
        Path cache = Files.createDirectories(getCacheDir().toPath().resolve("mbx").resolve(revision));
        System.loadLibrary("mbxvideo");
        instance = open(bundle.preload,bundle.path.resolve("assets").toString(),cache.toString());
        if (instance == 0) return -1;
        mode = switch (bundle.entry.metadata.getString("frameMode")) {
            case "filter" -> 1;
            case "temporal" -> 2;
            default -> 3;
        };
        count = bundle.entry.defaults.length;
        owner = token;
        return 0;
    }

    private int frame(IBinder token, Parcel data, byte[] detail) throws Exception {
        long epoch = data.readLong(), before = data.readLong(), now = data.readLong();
        long target = data.readLong(), deadline = data.readLong();
        float[] params = data.createFloatArray();
        float hz=data.readFloat(), speed=data.readFloat();
        long presented=data.readLong(), missed=data.readLong();
        try (HardwareBuffer a = data.readInt()==0 ? null : HardwareBuffer.CREATOR.createFromParcel(data);
             HardwareBuffer b = HardwareBuffer.CREATOR.createFromParcel(data);
             HardwareBuffer out = HardwareBuffer.CREATOR.createFromParcel(data)) {
            long remaining = deadline - System.nanoTime();
            if (remaining <= 0) return 2;
            if (remaining > 500_000_000L || now < 0 || epoch < 1 || params == null) return -1;
            return gpu.submit(() -> {
                if (owner != token || instance == 0 || params.length != count ||
                        (mode == 1 && a != null) || (a != null && (before < 0 || before >= now)) ||
                        (mode == 3 ? (a == null || target <= before || target >= now) : target != now))
                    return -1;
                return process(instance,mode,a,b,out,b.getWidth(),b.getHeight(),epoch,before,
                        now,target,deadline,params,hz,speed,presented,missed,detail);
            }).get();
        }
    }

    private final Binder endpoint = new Binder() {
        @Override protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
                throws RemoteException {
            if (code < OPEN || code > CLOSE) return super.onTransact(code,data,reply,flags);
            if (reply == null || Binder.getCallingUid() != Process.myUid()) return false;
            data.enforceInterface(TOKEN);
            IBinder token = data.readStrongBinder();
            if (token == null) return false;
            int result;
            byte[] detail = code == FRAME ? new byte[96] : null;
            try {
                if (code == OPEN) {
                    String id = data.readString(), revision = data.readString();
                    result = gpu.submit(() -> start(token,id,revision)).get();
                } else if (code == FRAME) result = frame(token,data,detail);
                else result = gpu.submit(() -> {
                    if (owner == token) retire();
                    return 0;
                }).get();
            } catch (Exception | LinkageError failed) {
                result = -1;
            }
            reply.writeNoException();
            reply.writeInt(result);
            if (detail != null) {
                int len=0;
                while (len<detail.length && detail[len]!=0) len++;
                reply.writeString(new String(detail,0,len,java.nio.charset.StandardCharsets.UTF_8));
            }
            return true;
        }
    };

    @Override public IBinder onBind(Intent intent) { return endpoint; }
    @Override public void onDestroy() {
        gpu.execute(this::retire);
        gpu.shutdown();
        super.onDestroy();
    }
}
