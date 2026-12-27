package com.miaobili.lim;

import android.app.Instrumentation;
import android.app.Presentation;
import android.graphics.Bitmap;
import android.hardware.display.DisplayManager;
import android.hardware.display.VirtualDisplay;
import android.media.ImageReader;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.TextureView;
import android.widget.FrameLayout;
import androidx.media3.common.AudioAttributes;
import androidx.media3.exoplayer.ExoPlayer;
import java.lang.reflect.Field;
import java.nio.ByteBuffer;
import java.util.concurrent.FutureTask;
import java.util.concurrent.Callable;
import java.util.concurrent.TimeUnit;
import org.json.JSONObject;

/** Lab-only, silent display. Compare the pause lens input with the actual
 * TextureView before any glass shaders or playback controls are drawn. */
public final class MbxFrameProbe extends Instrumentation {
    private static final int EDGE=172;
    private FrameLayout content;
    private VirtualDisplay display;
    private ImageReader sink;
    private Presentation window;
    private LimPlayer player;
    private ExoPlayer exo;
    private ExtensionCatalog.Entry plugin;
    private Bundle args;
    private final StringBuilder results=new StringBuilder();

    @Override public void onCreate(Bundle options) { args=options; start(); }

    private <T> T ui(Callable<T> task) throws Exception {
        FutureTask<T> future=new FutureTask<>(task);
        new Handler(Looper.getMainLooper()).post(future);
        return future.get(8,TimeUnit.SECONDS);
    }
    private void log(String line) {
        android.util.Log.i("MbxProbe",line);
        results.append(line).append('\n');
    }
    private void setup() throws Exception {
        MbxApplication app=(MbxApplication)getTargetContext().getApplicationContext();
        for(ExtensionCatalog.Entry entry:app.discover().entries)
            if("dev.miaobili.interpolation".equals(entry.id))plugin=entry;
        if(plugin==null)throw new AssertionError("missing interpolation plugin");
        ui(() -> {
            sink=ImageReader.newInstance(1280,720,android.graphics.PixelFormat.RGBA_8888,3);
            sink.setOnImageAvailableListener(reader -> {
                android.media.Image image=reader.acquireLatestImage();
                if(image!=null)image.close();
            },new Handler(Looper.getMainLooper()));
            display=app.getSystemService(DisplayManager.class).createVirtualDisplay("MBX pixel check",
                    1280,720,160,sink.getSurface(),DisplayManager.VIRTUAL_DISPLAY_FLAG_PRESENTATION
                    |DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY);
            window=new Presentation(app,display.getDisplay());
            content=new FrameLayout(window.getContext());
            window.setContentView(content);
            window.show();
            player=new LimPlayer(app,content);
            player.setRect(0,0,1280,720);
            player.display("16:9",false);
            return null;
        });
    }
    private void open(boolean hd, boolean insert, int port) throws Exception {
        ui(() -> {
            player.frames.set(insert?plugin:null,insert?plugin.defaults:null);
            boolean hls=port>0 && !"flv".equals(args.getString("stream"));
            String url=port>0?"http://127.0.0.1:"+port+(hls?"/live.m3u8":"/live.flv"):
                    "asset:///"+(hd?"hd.mp4":"fixture-media.mp4");
            player.open(url,"",hls,port>0?-1:0,true,0,1);
            // Only the test player opts out of audio focus. Never interrupt
            // another app or send input events to a user's activity.
            Field field=LimPlayer.class.getDeclaredField("player");
            field.setAccessible(true);
            exo=(ExoPlayer)field.get(player);
            exo.setAudioAttributes(AudioAttributes.DEFAULT,false);
            player.setPaused(false);
            return null;
        });
    }
    private JSONObject stats() throws Exception {
        return ui(() -> {
            long[] state=player.snapshot();
            return player.frames.stats(new JSONObject().put("position",state[0])
                    .put("duration",state[1]).put("seekable",exo.isCurrentMediaItemSeekable())
                    .put("playerError",state[6]).put("live",exo.isCurrentMediaItemLive())
                    .put("dynamic",exo.isCurrentMediaItemDynamic()));
        });
    }
    private double compare(String label,int width,int height,boolean mirror) throws Exception {
        ui(() -> {
            player.setRect(0,0,width,height);
            player.display("16:9",mirror);
            return null;
        });
        SystemClock.sleep(100);
        for(int tries=0;tries<45;tries++) {
            byte[] rgba=ui(() -> player.pauseSample(EDGE,width,height));
            if(rgba!=null) {
                double error=ui(() -> {
                    TextureView view=(TextureView)content.getChildAt(0);
                    Bitmap reference=view.getBitmap(width,height);
                    ByteBuffer copy=ByteBuffer.allocate(reference.getByteCount());
                    reference.copyPixelsToBuffer(copy);
                    reference.recycle();
                    long difference=0;
                    for(int y=0;y<EDGE;y++)for(int x=0;x<EDGE;x++) {
                        int u=width/2-EDGE/2+(mirror?EDGE-1-x:x);
                        int v=height/2-EDGE/2+y;
                        for(int c=0;c<3;c++)difference+=Math.abs((rgba[(y*EDGE+x)*4+c]&255)
                                -(copy.get((v*width+u)*4+c)&255));
                    }
                    return difference/(3.0*EDGE*EDGE);
                });
                log(label+" "+width+"x"+height+" mirror="+mirror+" RGB MAE="+error);
                return error;
            }
            SystemClock.sleep(20);
        }
        throw new AssertionError("no pause pixels for "+label);
    }
    private void pauseTests() throws Exception {
        double worst=0;
        for(boolean hd:new boolean[]{false,true})for(boolean insert:new boolean[]{false,true}) {
            open(hd,insert,0);
            SystemClock.sleep(2900);
            ui(() -> {player.setPaused(true);return null;});
            SystemClock.sleep(350);
            JSONObject info=stats();
            log("paused "+info);
            if(insert && info.optLong("inserted")==0)throw new AssertionError("no interpolation");
            String id=(hd?"1080p":"480p")+(insert?" on":" off");
            worst=Math.max(worst,compare(id,1280,720,false));
            worst=Math.max(worst,compare(id,960,540,true));
            if(insert) {
                // An enable flag can change while the last GL picture is frozen.
                // Only a new direct frame should change the crop coordinates.
                ui(() -> {player.frames.set(null,null);return null;});
                worst=Math.max(worst,compare(id+" disabled while paused",1280,720,false));
                ui(() -> {player.setPaused(false);return null;});
                SystemClock.sleep(900);
                ui(() -> {player.setPaused(true);return null;});
                SystemClock.sleep(350);
                if(player.frames.displayedBuffer!=null)throw new AssertionError("stale GL dimensions");
                worst=Math.max(worst,compare(id+" back to decoder",960,540,true));
            }
            ui(() -> {player.pauseSample(0,0,0);player.stop();return null;});
        }
        if(worst>8)throw new AssertionError("wrong pause backdrop, worst RGB MAE "+worst);
    }
    private void liveTest(int port) throws Exception {
        open(false,true,port);
        int seconds=Integer.parseInt(args.getString("seconds","75"));
        boolean flv="flv".equals(args.getString("stream"));
        long last=0;
        for(int second=1;second<=seconds;second++) {
            SystemClock.sleep(1000);
            JSONObject info=stats();
            if(second==1 || second%5==0 || second==seconds)log((flv?"FLV ":"HLS ")+second+" "+info);
            if(info.optInt("errors")!=0 || info.optInt("playerError")!=0)
                throw new AssertionError("playback failed "+info);
            // Media3 sees an unbounded HTTP-FLV response as a progressive,
            // non-seekable stream. A rolling HLS manifest is a dynamic live item.
            if(second%5==0 || second==seconds) {
                boolean live=flv ? !info.getBoolean("seekable")
                        : info.getBoolean("live") && info.getBoolean("dynamic");
                if(!live || info.getLong("duration")!=0 || info.getLong("inserted")<=last)
                    throw new AssertionError("no live interpolation "+info);
                last=info.getLong("inserted");
            }
        }
    }
    @Override public void onStart() {
        int code=-1;
        try {
            setup();
            int port=Integer.parseInt(args.getString("port","0"));
            if(port>0)liveTest(port); else pauseTests();
            log("PASS");
        } catch(Throwable failure) {
            code=0;
            log("FAIL "+failure);
            android.util.Log.e("MbxProbe","probe failure",failure);
        } finally {
            try {
                ui(() -> {
                    if(player!=null)player.release();
                    if(window!=null)window.dismiss();
                    if(display!=null)display.release();
                    if(sink!=null){sink.setOnImageAvailableListener(null,null);sink.close();}
                    return null;
                });
            } catch(Exception e) { code=0; log("cleanup failed "+e); }
            Bundle report=new Bundle();
            report.putString("stream",results.toString());
            finish(code,report);
        }
    }
}
