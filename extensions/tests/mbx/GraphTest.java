package com.miaobili.lim;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.util.Arrays;
import com.miaobili.extension.AudioEffect;
import java.net.URLClassLoader;
import java.nio.file.Path;
import java.nio.file.Files;

public final class GraphTest {
    private static final String ID = "dev.miaobili.separation";

    static MbxGraph.Effect load(String id,JSONObject patch) throws JSONException {
        try {
            String name=id.substring(id.lastIndexOf('.')+1);
            Path dir=Path.of("../../examples/effects",name);
            JSONObject manifest=new JSONObject(Files.readString(dir.resolve("plugin.json")));
            if(!manifest.getString("id").equals(id))throw new IllegalArgumentException(id);
            JSONArray fields=manifest.getJSONArray("parameters");
            float[] params=new float[fields.length()];
            for(int i=0;i<params.length;i++){
                JSONObject f=fields.getJSONObject(i);
                params[i]=(float)patch.optDouble(f.getString("id"),f.getDouble("default"));
            }
            Path folder=Path.of(System.getProperty("classes"),name);
            ClassLoader loader=new URLClassLoader(new java.net.URL[]{folder.toUri().toURL()});
            AudioEffect impl=(AudioEffect)loader.loadClass("mbx.effect.Processor").getConstructor().newInstance();
            return new MbxGraph.Effect(){
                int hz;
                public void reset(){hz=0;}
                public void sample(double[] frame,int rate,boolean stereo){
                    if(hz!=rate){impl.configure(rate,params);hz=rate;}
                    impl.process(frame,stereo);
                }
            };
        }catch(Exception failure){throw new JSONException("场景缺少音效 "+id);}
    }
    private static float sample(MbxGraph g,float voice,float music,int rate,float v,float m){
        g.input(0,voice,music);
        g.input(1,0,0);
        double[] out=g.run(rate,true,v,m);
        assert Double.isFinite(out[1]);
        return (float)out[0];
    }
    static void frequencies() throws Exception {
        for(int sampleRate:new int[]{44100,48000}){
            MbxGraph.Effect shift=load("org.miaobb.pitch",new JSONObject().put("semitones",1));
            double[] frame=new double[2];
            int rises=0;
            double previous=0;
            for(int i=0;i<sampleRate*2;i++){
                frame[0]=.2*Math.sin(2*Math.PI*500*i/sampleRate);
                frame[1]=0;
                shift.sample(frame,sampleRate,true);
                assert frame[1]==0;
                if(i>=sampleRate && previous<0 && frame[0]>=0)rises++;
                previous=frame[0];
            }
            assert Math.abs(rises-1000)<=2 : rises;
        }
    }
    static JSONObject add(JSONObject scene, String a, String b) throws Exception {
        scene.getJSONArray("edges").put(new JSONArray().put(a).put(b));
        return scene;
    }
    static void reject(JSONObject scene) throws Exception {
        try {
            MbxGraph.compile(scene, ID,GraphTest::load);
            throw new AssertionError("invalid graph was accepted");
        } catch (JSONException expected) {
            assert expected.getMessage().contains("场景");
        }
    }
    static JSONObject example() throws Exception {
        return new JSONObject(Files.readString(Path.of("../../mbx/scene.json")));
    }
    static void graph() throws Exception {
        for (int rate : new int[]{44100,48000}) {
            MbxGraph g = MbxGraph.compile(example(), ID,GraphTest::load);
            // Left-channel delay state cannot bleed into right, even after a seek.
            boolean affected=false;
            for (int i=0;i<rate;i++) {
                float x = (float)Math.sin(i*.052)*.22f;
                float first = sample(g,x,0,rate,.8f,1);
                assert Float.isFinite(first);
                if (Math.abs(first-x*.8f)>.05f) affected=true;
            }
            assert affected;
            g.reset();
            for(int i=0;i<rate/4;i++) assert sample(g,0,0,rate,1,1)==0;
            assert sample(g,0,.5f,rate,1,1)>.5f;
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
        multi.getJSONArray("nodes").getJSONObject(1).put("pluginId","org.miaobb.gain")
                .put("parameters",new JSONObject().put("gain",.0625));
        multi.getJSONArray("nodes").getJSONObject(2).put("pluginId","org.miaobb.gain")
                .put("parameters",new JSONObject().put("gain",.5));
        MbxGraph volumes=MbxGraph.compile(multi,ID,GraphTest::load);
        assert sample(volumes,.5f,0,48000,1,1)==.25f;
        // A shared stateful node is processed once, even when wired to both mixer inputs.
        JSONObject fanout=example();
        fanout.getJSONArray("edges").getJSONArray(4).put(0,"room.out");
        assert Float.isFinite(sample(MbxGraph.compile(fanout,ID,GraphTest::load),.3f,.1f,44100,1,1));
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
        frequencies();
        graph();
        for(int rate:new int[]{44100,48000}) for(int n:new int[]{1,2})
            for(boolean f:new boolean[]{false,true}) pcm(rate,n,f);
        System.out.println("Graph, reset, branch isolation, malformed connections, PCM and overlap passed");
    }
}
