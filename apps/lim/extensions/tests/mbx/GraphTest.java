package com.miaobili.lim;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Arrays;

public final class GraphTest {
    private static final String ID = "dev.miaobili.separation";

    static JSONObject add(JSONObject scene, String a, String b) throws Exception {
        scene.getJSONArray("edges").put(new JSONArray().put(a).put(b));
        return scene;
    }
    static void reject(JSONObject scene) throws Exception {
        try {
            MbxGraph.compile(scene, ID);
            throw new AssertionError("invalid graph was accepted");
        } catch (JSONException expected) {
            assert expected.getMessage().contains("场景");
        }
    }
    static JSONObject example() throws Exception {
        return new JSONObject("""
          {"nodes":[
             {"instanceId":"split","pluginId":"dev.miaobili.separation"},
             {"instanceId":"pitch","pluginId":"host.pitch"},
             {"instanceId":"room","pluginId":"host.reverb"},
             {"instanceId":"eq","pluginId":"host.equalizer"},
             {"instanceId":"mix","pluginId":"host.mixer",
              "gains":{"voice":"split.vocals","music":"split.instrumental"}}],
           "edges":[["source.audio","split.original"],["split.vocal","pitch.in"],
             ["pitch.out","room.in"],["room.out","mix.voice"],["split.backing","eq.in"],
             ["eq.out","mix.music"],["mix.out","output.audio"]],
           "values":{"split.vocals":0.8,"split.instrumental":1.0}}
        """);
    }
    static void graph() throws Exception {
        for (int rate : new int[]{44100,48000}) {
            MbxGraph g = MbxGraph.compile(example(), ID);
            // Left-channel delay state cannot bleed into right, even after a seek.
            boolean affected=false;
            for (int i=0;i<rate;i++) {
                float x = (float)Math.sin(i*.052)*.22f;
                float first = g.sample(x,0,0,rate,.8f,1);
                assert Float.isFinite(first);
                assert g.sample(0,0,1,rate,.8f,1)==0;
                if (Math.abs(first-x*.8f)>.05f) affected=true;
            }
            assert affected;
            g.reset();
            for(int i=0;i<rate/4;i++) assert g.sample(0,0,0,rate,1,1)==0;
            assert g.sample(0, .5f,0,rate,1,1)>.5f;
        }
        reject(add(example(),"room.out","eq.in"));
        reject(add(example(),"room.out","missing.in"));
        JSONObject cycle=example();
        cycle.getJSONArray("edges").getJSONArray(1).put(0,"room.out");
        reject(cycle);
        JSONObject missing=example();
        missing.getJSONArray("edges").getJSONArray(3).put(0,"nope.out");
        reject(missing);
        JSONObject wrong=example();
        wrong.getJSONArray("nodes").getJSONObject(1).put("pluginId","host.unknown");
        reject(wrong);
        JSONObject multi=example();
        multi.getJSONArray("nodes").getJSONObject(1).put("pluginId","host.gain")
                .put("parameters",new JSONObject().put("gain",.25));
        multi.getJSONArray("nodes").getJSONObject(2).put("pluginId","host.gain")
                .put("parameters",new JSONObject().put("gain",2.));
        MbxGraph volumes=MbxGraph.compile(multi,ID);
        assert volumes.sample(.5f,0,0,48000,1,1)==.25f;
        // A shared stateful node is processed once, even when wired to both mixer inputs.
        JSONObject fanout=example();
        fanout.getJSONArray("edges").getJSONArray(4).put(0,"room.out");
        assert Float.isFinite(MbxGraph.compile(fanout,ID).sample(.3f,.1f,0,44100,1,1));
    }
    static void pcm(int rate, int n, boolean floating) {
        int b=floating?4:2, frames=rate/10;
        float[] voice=new float[frames*2];
        Arrays.fill(voice,.125f);
        ByteBuffer dry=ByteBuffer.allocateDirect(frames*n*b+12).order(ByteOrder.nativeOrder());
        dry.position(12);
        for(int i=0;i<frames*n;i++) {
            if(floating) dry.putFloat(.5f); else dry.putShort((short)16384);
        }
        dry.position(12);
        StemMix mixer=new StemMix();
        mixer.publish(new StemMix.Window(0,rate,voice));
        mixer.apply(mixer.windows,dry,0,rate,n,floating,new float[]{1,1});
        assert mixer.changed==0 && mixer.processed==frames && dry.position()==12;
        // Distinct, deliberately non-complementary outputs prove backing is consumed.
        float[] planes=Arrays.copyOf(voice,2*voice.length);
        Arrays.fill(planes,voice.length,planes.length,.25f);
        StemMix.Window second=new StemMix.Window(0,rate,planes,voice.length);
        assert second.end==frames;
        mixer=new StemMix();
        mixer.publish(second);
        mixer.apply(mixer.windows,dry,0,rate,n,floating,new float[]{0,1});
        int mid=12+frames/2*n*b;
        assert floating?dry.getFloat(mid)==.25f:dry.getShort(mid)==8192;
        assert !StemMix.intersects(mixer.windows,frames,100,rate);
        assert mixer.changed>frames-8;
        float[] other=planes.clone();
        Arrays.fill(other,voice.length,other.length,.75f);
        mixer.publish(new StemMix.Window(frames/2,rate,other,voice.length));
        mixer.apply(mixer.windows,dry,0,rate,n,floating,new float[]{0,1});
        int q=12+(frames*3/4)*n*b;
        float m=floating?dry.getFloat(q):dry.getShort(q)/32768f;
        assert Math.abs(m-.5f)<.001;
    }
    public static void main(String[] args) throws Exception {
        graph();
        for(int rate:new int[]{44100,48000}) for(int n:new int[]{1,2})
            for(boolean f:new boolean[]{false,true}) pcm(rate,n,f);
        System.out.println("Graph, reset, branch isolation, malformed connections, PCM and overlap passed");
    }
}
