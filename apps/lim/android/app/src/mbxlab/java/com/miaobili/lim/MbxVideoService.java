package com.miaobili.lim;

import android.app.Service;
import android.content.Intent;
import android.hardware.HardwareBuffer;
import android.os.Binder;
import android.os.IBinder;
import android.os.Parcel;
import android.os.Process;
import android.os.RemoteException;

/** Private :plugins service. Each one-way request receives at most one reply.
 * Native code never owns a Surface or a player, and is never loaded by the UI. */
public final class MbxVideoService extends Service {
    private static native int evaluate(String[] libraries, float[] parameters,
                                       HardwareBuffer input, HardwareBuffer output,
                                       long deadlineNs, float[] matrix);

    private final Binder endpoint = new Binder() {
        @Override protected boolean onTransact(int code, Parcel data, Parcel reply, int flags)
                throws RemoteException {
            if (code != MbxVideo.APPLY) return super.onTransact(code, data, reply, flags);
            if (Binder.getCallingUid() != Process.myUid()) return false;
            data.enforceInterface(MbxVideo.TOKEN);
            IBinder callback = data.readStrongBinder();
            if (callback == null) return false;
            HardwareBuffer source = null, target = null;
            int mode = -1;
            float[] matrix = new float[20];
            try {
                String id = data.readString(), revision = data.readString();
                float[] values = data.createFloatArray();
                long deadlineNs = data.readLong();
                if (data.readInt() == 1) {
                    source = HardwareBuffer.CREATOR.createFromParcel(data);
                    target = HardwareBuffer.CREATOR.createFromParcel(data);
                }
                long remaining = deadlineNs - System.nanoTime();
                if (remaining <= 0 || remaining > 5_000_000_000L || values == null || values.length > 16)
                    throw new IllegalArgumentException();
                MbxApplication.Bundle plugin = ((MbxApplication) getApplication()).resolve(id, revision);
                if (!"video-v1".equals(plugin.provider) || plugin.entry.defaults.length != values.length)
                    throw new IllegalArgumentException();
                System.loadLibrary("mbxvideo");
                mode = evaluate(plugin.preload, values, source, target, deadlineNs, matrix);
                if (!MbxVideo.valid(matrix) || System.nanoTime() >= deadlineNs) mode = -1;
            } catch (Exception | LinkageError failed) {
                mode = -1;
            } finally {
                Parcel response = Parcel.obtain();
                try {
                    response.writeInterfaceToken(MbxVideo.TOKEN);
                    response.writeInt(mode);
                    if (mode >= 0) response.writeFloatArray(matrix);
                    if (mode == 1) {
                        source.writeToParcel(response, 0);
                        target.writeToParcel(response, 0);
                    }
                    callback.transact(MbxVideo.RESULT, response, null, IBinder.FLAG_ONEWAY);
                } finally {
                    response.recycle();
                    if (source != null) source.close();
                    if (target != null) target.close();
                }
            }
            return true;
        }
    };

    @Override public IBinder onBind(Intent intent) { return endpoint; }
}
