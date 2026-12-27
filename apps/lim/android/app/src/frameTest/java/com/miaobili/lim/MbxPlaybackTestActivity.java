package com.miaobili.lim;

import android.app.Activity;
import android.os.Bundle;
import android.os.Handler;
import android.util.Log;
import android.widget.FrameLayout;
import org.json.JSONObject;
import java.util.Arrays;

/** Only present in the isolated mbxlab APK. Drives the real Media3 and EGL path. */
public final class MbxPlaybackTestActivity extends Activity {
    private final Handler main = new Handler(android.os.Looper.getMainLooper());
    private LimPlayer player;
    private ExtensionCatalog.Entry plugin;
    private int seconds;
    private int duration, requestedHz, stallMs;
    private boolean stress;
    private volatile int images;
    private final android.os.HandlerThread drain=new android.os.HandlerThread("test-display");
    private android.hardware.display.VirtualDisplay testDisplay;
    private android.media.ImageReader sink;
    private android.app.Presentation window;

    @Override protected void onCreate(Bundle state) {
        super.onCreate(state);
        duration=getIntent().getIntExtra("seconds",0);
        requestedHz=getIntent().getIntExtra("hz",0);
        stallMs=getIntent().getIntExtra("stallMs",0);
        stress=getIntent().getBooleanExtra("stress",false);
        boolean panel=getIntent().getBooleanExtra("panel",false);
        FrameLayout content=output(panel);
        MbxApplication store=(MbxApplication)getApplication();
        new Thread(() -> {
            ExtensionCatalog list=store.discover();
            try { verifyEffects(list); verifyRouting(list); }
            catch(Throwable failure){Log.e("MbxTest","Effect test failed",failure);return;}
            for(ExtensionCatalog.Entry item:list.entries) {
                if ("dev.miaobili.interpolation".equals(item.id)) {
                    main.post(() -> {
                        if(isDestroyed())return;
                        plugin=item;
                        player=new LimPlayer(this,content);
                        player.setRect(0,0,content.getWidth(),content.getHeight());
                        content.addOnLayoutChangeListener((v,l,t,r,b,ol,ot,or,ob) ->
                                player.setRect(0,0,r-l,b-t));
                        player.frames.set(item,item.defaults);
                        String file=getIntent().getBooleanExtra("hd",false) ? "hd.mp4" : "fixture-media.mp4";
                        player.open("asset:///"+file,"",false,0,false,0,1);
                        if(!panel && requestedHz>0)simulateRefresh();
                        main.postDelayed(this::tick,1000);
                    });
                    return;
                }
            }
            Log.e("MbxTest","No interpolation package "+list.error);
        }).start();
    }
    private FrameLayout output(boolean panel) {
        if(panel) {
            android.view.WindowManager.LayoutParams params=getWindow().getAttributes();
            params.preferredRefreshRate=requestedHz;
            getWindow().setAttributes(params);
            FrameLayout content=new FrameLayout(this);
            setContentView(content);
            return content;
        }
        // A private display keeps the real TextureView visible even on a locked
        // lab tablet. Only this test's own presentation ever enters the reader.
        sink = android.media.ImageReader.newInstance(1280,720,android.graphics.PixelFormat.RGBA_8888,3);
        drain.start();
        sink.setOnImageAvailableListener(reader -> {
            try (android.media.Image image=reader.acquireNextImage()) {
                if(image!=null)images++;
            }
        },new Handler(drain.getLooper()));
        android.hardware.display.DisplayManager manager = getSystemService(android.hardware.display.DisplayManager.class);
        testDisplay=manager.createVirtualDisplay("MBX test",1280,720,160,sink.getSurface(),
                android.hardware.display.DisplayManager.VIRTUAL_DISPLAY_FLAG_PRESENTATION |
                android.hardware.display.DisplayManager.VIRTUAL_DISPLAY_FLAG_OWN_CONTENT_ONLY);
        window=new android.app.Presentation(this,testDisplay.getDisplay());
        FrameLayout content=new FrameLayout(window.getContext());
        window.setContentView(content);
        window.show();
        return content;
    }
    // Exercise the requested scheduling grid independently of the virtual
    // display's physical rate. Never change the tablet's display settings.
    private void simulateRefresh() {
        player.frames.refreshHz=requestedHz;
        main.postDelayed(this::simulateRefresh,100);
    }
    // Test the missing-delivery path without any injection hook in the APK
    // users install. Hold the lab's GL callback looper across one deadline.
    private void stallCallback() {
        for(Thread thread:Thread.getAllStackTraces().keySet()) {
            if(thread instanceof android.os.HandlerThread && "mbx-frame-gl".equals(thread.getName())) {
                new Handler(((android.os.HandlerThread)thread).getLooper()).post(() -> {
                    Log.i("MbxTest","holding decoder callback for "+stallMs+" ms");
                    android.os.SystemClock.sleep(stallMs);
                });
                return;
            }
        }
        throw new IllegalStateException("No frame thread for timeout test");
    }
    private void verifyRouting(ExtensionCatalog list) throws Exception {
        java.util.Map<String, ExtensionCatalog.Entry> entries = new java.util.HashMap<>();
        for (ExtensionCatalog.Entry item : list.entries) entries.put(item.id, item);
        ExtensionCatalog.Entry split = entries.get("dev.miaobili.separation");
        ExtensionCatalog.Entry room = entries.get("org.miaobb.reverb");
        if (split == null || room == null) return;
        android.content.SharedPreferences prefs = getSharedPreferences("fixture_graph", MODE_PRIVATE);
        prefs.edit().clear().commit();
        float[] levels = split.defaults.clone();
        MbxEffect.Factory factory = new MbxEffect.Factory(room);
        int[] loaded = {0};
        MbxGraph.Resolver resolver = (id, values) -> {
            if (!room.id.equals(id)) throw new org.json.JSONException("Unexpected effect");
            loaded[0]++;
            try { return factory.open(room.patch(room.defaults, values)); }
            catch (Exception failure) { throw new org.json.JSONException(failure.toString()); }
        };
        MbxRouting graph = new MbxRouting(prefs, split, resolver, id -> room.revision);
        JSONObject choose = new JSONObject().put("op", "preset").put("preset", "room");
        String error = graph.apply(choose, levels);
        if (!error.isEmpty() || graph.graph == null) throw new AssertionError("preset " + error);
        MbxGraph previous = graph.graph;
        if (graph.apply(new JSONObject().put("op","import").put("preset","{}"),levels).isEmpty()
                || graph.graph != previous) throw new AssertionError("invalid graph displaced current graph");
        JSONObject snapshot = new JSONObject().put("op","save").put("preset","studio");
        if (!graph.apply(snapshot, levels).isEmpty()) throw new AssertionError("snapshot");
        graph = new MbxRouting(prefs, split, resolver, id -> room.revision);
        if (graph.graph != null || loaded[0] != 1) throw new AssertionError("inactive scene executed code");
        graph.connect();
        if (graph.graph == null || loaded[0] != 2) throw new AssertionError("resume");
        graph = new MbxRouting(prefs, split, resolver, id -> "replaced");
        graph.connect();
        if (graph.graph != null || loaded[0] != 2) throw new AssertionError("stale revision");
        if (!graph.apply(snapshot.put("op","restore"),levels).isEmpty() || graph.graph == null || loaded[0] != 3)
            throw new AssertionError("explicit restore");
        Log.i("MbxTest","verified graph preset, failed edit, snapshot, inactive scan, revision change and restore");
    }

    private void verifyEffects(ExtensionCatalog list) throws Exception {
        int count=0;
        for(ExtensionCatalog.Entry entry:list.entries){
            if(!entry.metadata.has("effect") || !entry.id.startsWith("org.miaobb."))continue;
            MbxEffect.Factory factory=new MbxEffect.Factory(entry);
            float[] params=entry.patch(entry.defaults,entry.metadata.getJSONArray("presets")
                    .getJSONObject(2).getJSONObject("values"));
            MbxEffect processor=factory.open(params);
            for(int rate:new int[]{44100,48000}) {
                java.nio.ByteBuffer pcm=java.nio.ByteBuffer.allocateDirect(rate*4).order(java.nio.ByteOrder.nativeOrder());
                for(int i=0;i<rate;i++){
                    short v=(short)(Math.sin(2*Math.PI*440*i/rate)*14500);
                    pcm.putShort(v).putShort((short)(v/2));
                }
                pcm.flip();
                byte[] dry=new byte[pcm.remaining()];
                pcm.duplicate().get(dry);
                long start=System.nanoTime();
                if(!processor.process(pcm,rate,2,Long.MAX_VALUE))throw new AssertionError("bad DSP");
                long elapsed=(System.nanoTime()-start)/1000;
                byte[] first=new byte[pcm.remaining()];
                pcm.duplicate().get(first);
                if(Arrays.equals(dry,first))throw new AssertionError("no change "+entry.id);
                processor.reset();
                pcm.duplicate().put(dry);
                if(!processor.process(pcm,rate,2,Long.MAX_VALUE))throw new AssertionError("bad reset");
                byte[] repeat=new byte[pcm.remaining()];
                pcm.duplicate().get(repeat);
                if(!Arrays.equals(first,repeat))throw new AssertionError("non-repeatable "+entry.id);
                processor.set(entry.defaults);
                pcm.duplicate().put(dry);
                if (!processor.process(pcm,rate,2,Long.MAX_VALUE)) throw new AssertionError("parameter edit");
                processor.set(params);
                if (entry.id.equals("org.miaobb.gain")) {
                    float[] v=entry.defaults.clone();
                    v[0]=0;
                    processor.reset();
                    processor.set(v);
                    double[] frame={0.25,0.25};
                    processor.sample(frame,rate,true);
                    if (frame[0] != 0) throw new AssertionError("gain");
                    processor.set(entry.defaults);
                    for(int i=0;i<=rate/100;i++){
                        frame[0]=frame[1]=0.25;
                        processor.sample(frame,rate,true);
                        if (Math.abs(frame[0] - 0.25*i/(rate/100)) > 0.00001)
                            throw new AssertionError("gain ramp");
                    }
                    processor.set(params);
                }
                Log.i("MbxTest","DSP "+entry.id+" rate="+rate+" us="+elapsed+" changed="+processor.changed);
            }
            count++;
        }
        Log.i("MbxTest","validated effects="+count);
    }
    private void tick() {
        try {
            Log.i("MbxTest", (++seconds)+" "+Arrays.toString(player.snapshot())+" "+
                    player.frames.stats(new JSONObject().put("screen",images))+" "+player.frames.error());
            if(duration>0) {
                if(seconds>=duration || !player.frames.error().isEmpty()) { finish(); return; }
                if(seconds==3 && stallMs>0)stallCallback();
                if(stress) switch(seconds%20) {
                    case 4: player.setPaused(true); break;
                    case 5: player.seek(3000); player.setPaused(false); break;
                    case 8: player.setSpeed(1.5f); break;
                    case 12: player.setSpeed(.75f); break;
                    case 15: player.seek(12000); player.setSpeed(1); break;
                }
                main.postDelayed(this::tick,1000);
                return;
            }
            switch(seconds) {
                case 6: player.setPaused(true); break;
                case 7: player.seek(3000); player.setPaused(false); break;
                case 9: player.setSpeed(1.5f); break;
                case 11: player.frames.set(null,null); break;
                case 12: player.setSpeed(1); player.frames.set(plugin,plugin.defaults); break;
                case 16: finish(); return;
            }
            main.postDelayed(this::tick,1000);
        } catch (Exception e) { Log.e("MbxTest","playback test",e); finish(); }
    }
    @Override protected void onDestroy() {
        main.removeCallbacksAndMessages(null);
        if(player!=null)player.release();
        if(window!=null)window.dismiss();
        if(testDisplay!=null)testDisplay.release();
        if(sink!=null) {
            sink.setOnImageAvailableListener(null,null);
            new Handler(drain.getLooper()).post(sink::close);
            drain.quitSafely();
        }
        super.onDestroy();
    }
}
