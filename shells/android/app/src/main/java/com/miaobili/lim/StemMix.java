package com.miaobili.lim;

import java.nio.ByteBuffer;

/** One stream's immutable, timestamped vocal estimates and playback-thread gain ramps. */
final class StemMix {
    static final class Window {
        final long start, end;
        final int rate;
        final float[] voice;
        final int offset;

        Window(long start, int rate, float[] voice) {
            this(start, rate, voice, voice.length);
        }

        Window(long start, int rate, float[] voice, int samples) {
            if (samples <= 0 || (samples & 1) != 0 || voice.length != samples && voice.length != 2 * samples)
                throw new IllegalArgumentException("Invalid stereo window");
            this.offset = voice.length == samples ? 0 : samples;
            this.start = start;
            this.rate = rate;
            this.voice = voice;
            this.end = start + samples / 2;
        }
    }

    static final Window[] EMPTY = new Window[0];
    static final int CAPACITY = 4;
    volatile Window[] windows = EMPTY;
    volatile long processed, changed;

    // Playback thread only. A missed deadline or a seek starts a new ramp.
    private MbxGraph activeGraph;
    private long nextFrame = Long.MIN_VALUE;
    private float mix, vocal, backing = 1f;

    static boolean supported(int rate, int channels) {
        return (rate == 44100 || rate == 48000) && (channels == 1 || channels == 2);
    }

    static long frame(long timeUs, int rate) {
        return Math.floorDiv(timeUs * rate + 500_000L, 1_000_000L);
    }

    static long timeUs(long frame, int rate) {
        return (frame * 1_000_000L + rate / 2) / rate;
    }

    /** Called by the decoder only. The sink always sees a complete snapshot. */
    void publish(Window window) {
        Window[] old = windows;
        int keep = Math.min(CAPACITY - 1, old.length);
        Window[] next = new Window[keep + 1];
        System.arraycopy(old, old.length - keep, next, 0, keep);
        next[keep] = window;
        windows = next;
    }

    static boolean intersects(Window[] available, long start, int frames, int rate) {
        for (Window w : available) {
            if (w.rate == rate && start < w.end && start + frames > w.start) return true;
        }
        return false;
    }

    private static float gain(float[] params, int index, float fallback) {
        if (params == null || params.length <= index || !Float.isFinite(params[index])) return fallback;
        return Math.max(0f, Math.min(1f, params[index]));
    }

    private static float approach(float value, float target, float step) {
        return value < target ? Math.min(target, value + step) : Math.max(target, value - step);
    }

    // Works on the sink's private native-order copy. No allocations, locks or IPC.
    void apply(Window[] available, ByteBuffer pcm, long start, int rate, int channels,
               boolean floating, float[] parameters) {
        apply(available, pcm, start, rate, channels, floating, parameters, null);
    }

    private final float[] mixResult=new float[2];
    private static float side(Window window, int at, int ch, int channels, float dry, float v) {
        if (window.offset == 0) return dry - v;
        at += window.offset;
        return channels == 1 ? (window.voice[at]+window.voice[at+1]) * .5f : window.voice[at+ch];
    }

    void apply(Window[] available, ByteBuffer pcm, long start, int rate, int channels,
               boolean floating, float[] parameters, MbxGraph graph) {
        if (activeGraph != graph) { activeGraph = graph; nextFrame = Long.MIN_VALUE; }
        int width = floating ? 4 : 2;
        int stride = channels * width;
        int frames = pcm.remaining() / stride;
        int ramp = rate / 100; // 10 ms at exposed edges and on late delivery.
        float step = 1f / ramp;
        float wantVocal = gain(parameters, 0, 0f);
        float wantBacking = gain(parameters, 1, 1f);
        int first = 0, applied = 0, altered = 0;
        for (int i = 0; i < frames; i++) {
            long f = start + i;
            while (first < available.length && available[first].end <= f) first++;
            if (first == available.length) break;
            Window a = available[first];
            if (f < a.start || a.rate != rate) continue;
            Window b = first + 1 < available.length ? available[first + 1] : null;
            if (b != null && (f < b.start || f >= b.end || b.rate != rate)) b = null;
            if (nextFrame == Long.MIN_VALUE || Math.abs(f - nextFrame) > 1) {
                if (graph != null) graph.reset();
                mix = 0f;
                vocal = wantVocal;
                backing = wantBacking;
            }
            nextFrame = f + 1;
            vocal = approach(vocal, wantVocal, step);
            backing = approach(backing, wantBacking, step);
            mix = Math.min(1f, mix + step);
            float weight = b == null ? Math.min(mix, (a.end - f) * step) : mix;
            float blend = b == null ? 0f : (float) (f - b.start) / (a.end - b.start);
            int ai = (int) (f - a.start) * 2;
            int bi = b == null ? 0 : (int) (f - b.start) * 2;
            boolean different = false;
            for (int ch = 0; ch < channels; ch++) {
                float voice = channels == 1 ? (a.voice[ai] + a.voice[ai + 1]) * .5f : a.voice[ai + ch];
                int at = pcm.position() + i * stride + ch * width;
                float dry = floating ? pcm.getFloat(at) : pcm.getShort(at) / 32768f;
                float music = side(a,ai,ch,channels,dry,voice);
                if (b != null) {
                    float other = channels == 1 ? (b.voice[bi] + b.voice[bi + 1]) * .5f : b.voice[bi + ch];
                    music += (side(b,bi,ch,channels,dry,other) - music) * blend;
                    voice += (other - voice) * blend;
                }
                if(graph!=null) graph.input(ch,voice,music);
                else mixResult[ch] = a.offset!=0 ? dry+weight*(vocal*voice+backing*music-dry)
                        : dry+weight*((backing-1f)*dry+(vocal-backing)*voice);
            }
            if(graph!=null){
                try {
                    double[] result=graph.run(rate,channels>1,vocal,backing);
                    for(int ch=0;ch<channels;ch++){
                        int at=pcm.position()+i*stride+ch*width;
                        float dry=floating?pcm.getFloat(at):pcm.getShort(at)/32768f;
                        mixResult[ch]=(float)(dry+weight*(result[ch]-dry));
                    }
                } catch(RuntimeException | LinkageError error) {
                    nextFrame=Long.MIN_VALUE;
                    break;
                }
            }
            for (int ch=0;ch<channels;ch++) {
                int at=pcm.position()+i*stride+ch*width;
                float dry=floating?pcm.getFloat(at):pcm.getShort(at)/32768f;
                float value=mixResult[ch];
                if (!Float.isFinite(value)) continue;
                if (floating) {
                    float output = Math.max(-1f, Math.min(1f, value));
                    if (output != dry) {
                        pcm.putFloat(at, output);
                        different = true;
                    }
                } else {
                    int output = Math.max(-32768, Math.min(32767, Math.round(value * 32768f)));
                    if (output != pcm.getShort(at)) {
                        pcm.putShort(at, (short) output);
                        different = true;
                    }
                }
            }
            applied++;
            if (different) altered++;
        }
        processed += applied;
        changed += altered;
    }
}
