package com.miaobili.lim;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.ServiceConnection;
import android.os.Binder;
import android.os.Handler;
import android.os.IBinder;
import android.os.Parcel;
import android.view.TextureView;

import org.json.JSONObject;

import java.util.concurrent.BlockingQueue;
import java.util.concurrent.LinkedBlockingQueue;
import java.util.concurrent.TimeUnit;

/** Deterministic UI/IPC state test. Android native buffer tests are separate. */
public final class VideoControlTest {
    private static final float[] IDENTITY = {1,0,0,0,0, 0,1,0,0,0, 0,0,1,0,0, 0,0,0,1,0};
    private static int checks;

    private static void check(boolean success) {
        if (!success) throw new AssertionError("video assertion " + (checks + 1));
        ++checks;
    }

    private static final class FakeContext extends Context {
        final BlockingQueue<IBinder> requests = new LinkedBlockingQueue<>();
        ServiceConnection listener;
        int bindings;

        @Override public boolean bindService(Intent i, ServiceConnection service, int flags) {
            listener = service;
            ++bindings;
            listener.onServiceConnected(null, new Binder() {
                @Override protected boolean onTransact(int code, Parcel data, Parcel reply, int flags) {
                    data.enforceInterface(MbxVideo.TOKEN);
                    if (code != MbxVideo.APPLY) return false;
                    requests.add(data.readStrongBinder());
                    return true;
                }
            });
            return true;
        }

        @Override public void unbindService(ServiceConnection service) {
            check(service == listener && bindings > 0);
            --bindings;
        }

        IBinder request() throws Exception {
            Handler.advance(24);
            IBinder callback = requests.poll(3, TimeUnit.SECONDS);
            check(callback != null);
            return callback;
        }
    }

    private static void answer(IBinder callback, float[] matrix) throws Exception {
        Parcel data = Parcel.obtain();
        data.writeInterfaceToken(MbxVideo.TOKEN);
        data.writeInt(0);
        data.writeFloatArray(matrix);
        check(callback.transact(MbxVideo.RESULT, data, null, IBinder.FLAG_ONEWAY));
    }

    public static void main(String[] args) throws Exception {
        FakeContext context = new FakeContext();
        JSONObject data = new JSONObject().put("api",2).put("name","test");
        ExtensionCatalog.Entry entry = new ExtensionCatalog.Entry(new ComponentName(context, MbxService.class),
                "test","revision","1.0.0", data, "");
        entry.metadata.put("video", true);
        TextureView first = new TextureView(), second = new TextureView();
        try (MbxVideo video = new MbxVideo(context)) {
            video.set(entry, new float[]{1});
            answer(context.request(), IDENTITY);
            check(video.status().contains("等待") && video.error().isEmpty());
            video.attach(first);
            check(first.paint != null && video.status().contains("启用"));
            video.attach(second);
            check(first.paint == null && second.paint != null);
            video.set(entry, new float[]{.5f});
            IBinder expired = context.request();
            Handler.advance(4000);
            check(second.paint == null && video.error().contains("超时") && context.bindings == 0);
            answer(expired, IDENTITY);
            check(second.paint == null && context.bindings == 0);
            video.set(entry, new float[]{.5f}); // same state must not cause an automatic retry loop
            check(context.bindings == 0);
            video.set(null, null);
            video.set(entry, new float[]{.5f});
            float[] broken = IDENTITY.clone();
            broken[4] = Float.NaN;
            answer(context.request(), broken);
            check(second.paint == null && video.error().contains("校验") && context.bindings == 0);
            video.set(entry, new float[]{.4f});
            answer(context.request(), IDENTITY);
            check(second.paint != null && video.error().isEmpty());
            context.listener.onServiceDisconnected(null);
            check(second.paint == null && context.bindings == 0 && video.error().contains("退出"));
            video.set(entry, new float[]{.3f});
            IBinder obsolete = context.request();
            video.set(null, null);
            answer(obsolete, IDENTITY);
            check(second.paint == null && context.bindings == 0 && video.status().isEmpty());
            video.set(entry, new float[]{.2f});
            answer(context.request(), IDENTITY);
            check(second.paint != null);
        }
        check(second.paint == null && context.bindings == 0);
        System.out.println("MBX video lifecycle: " + checks + " assertions passed");
    }
}
