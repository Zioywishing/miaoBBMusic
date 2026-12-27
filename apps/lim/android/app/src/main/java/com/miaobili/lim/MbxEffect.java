package com.miaobili.lim;

import com.miaobili.extension.AudioEffect;
import dalvik.system.InMemoryDexClassLoader;
import java.lang.reflect.Constructor;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.nio.file.Paths;
import org.json.JSONException;
import org.json.JSONObject;

/** The same block chain accepts private worker effects and in-process MBX effects. */
interface MbxProcessor {
    void reset();
    boolean process(ByteBuffer pcm, int rate, int channels, long deadline);
}

/** An independent effect instance per insertion. The app never resolves a DSP
 * algorithm by ID. Class loading happens when the user activates the package. */
final class MbxEffect implements MbxProcessor, MbxGraph.Effect {
    static final class Factory {
        final Constructor<? extends AudioEffect> create;
        Factory(ExtensionCatalog.Entry entry) throws Exception {
            byte[] dex=Files.readAllBytes(Paths.get(entry.metadata.getString("effectFile")));
            ClassLoader loader=new InMemoryDexClassLoader(ByteBuffer.wrap(dex),AudioEffect.class.getClassLoader());
            create=loader.loadClass(entry.metadata.getJSONObject("effect").getString("android"))
                    .asSubclass(AudioEffect.class).getConstructor();
        }
        MbxEffect open(float[] values) throws Exception { return new MbxEffect(create.newInstance(),values); }
    }

    private final AudioEffect effect;
    private final double[] lr = new double[2];
    private volatile float[] requested;
    private float[] configured;
    private volatile boolean dirty=true;
    private int sampleRate;
    volatile long frames,changed,errors;
    private MbxEffect(AudioEffect effect,float[] values) {
        this.effect=effect;
        set(values);
    }
    void set(float[] values) { requested=values.clone(); }
    @Override public void reset() { dirty=true; }
    private void prepare(int rate){
        float[] values=requested;
        if (dirty || sampleRate!=rate || configured!=values) {
            boolean restart = dirty || sampleRate != rate;
            dirty = false;
            if (restart) effect.configure(rate, values.clone());
            else effect.update(rate, values.clone());
            configured=values;
            sampleRate=rate;
        }
    }
    private static short pcm(double value) {
        return (short)Math.max(-32768L,Math.min(32767L,Math.round(value*32768)));
    }
    @Override public boolean process(ByteBuffer data,int rate,int channels,long deadline) {
        try {
            prepare(rate);
            int stride=channels*2, count=0;
            for(int at=data.position();at+stride<=data.limit();at+=stride) {
                short left=data.getShort(at),right=channels>1?data.getShort(at+2):left;
                lr[0]=left/32768.;lr[1]=right/32768.;
                effect.process(lr,channels>1);
                if(!Double.isFinite(lr[0]) || !Double.isFinite(lr[1]))throw new ArithmeticException();
                short a=pcm(channels>1?lr[0]:(lr[0]+lr[1])*.5),b=pcm(lr[1]);
                data.putShort(at,a);
                if(channels>1)data.putShort(at+2,b);
                if(a!=left || (channels>1 && b!=right))count++;
            }
            frames+=data.remaining()/stride;
            changed+=count;
            return true;
        }catch(RuntimeException | LinkageError failure){
            errors++;dirty=true;
            return false;
        }
    }
    @Override public void sample(double[] values,int rate,boolean stereo){
        prepare(rate);
        effect.process(values,stereo);
    }
    void stats(JSONObject out) throws JSONException {
        out.put("frames",frames).put("changed",changed).put("errors",errors).put("ready",true);
    }
}
