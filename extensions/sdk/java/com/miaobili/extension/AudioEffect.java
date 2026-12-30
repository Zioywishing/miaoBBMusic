package com.miaobili.extension;

/** MBX 3 audio.effect. Create one independent instance for each graph node.
 * Configure on the playback thread at a block boundary, including after a seek.
 * Values are normalized and ordered exactly as in plugin.json. The caller owns
 * the stereo scratch array. In mono mode both slots contain the same input.
 * No allocation, locks, I/O or retained buffers in process(). */
public interface AudioEffect {
    void configure(int sampleRate, float[] values);
    /** Parameter edits during playback. Override to preserve tails or smooth controls. */
    default void update(int sampleRate, float[] values) { configure(sampleRate, values); }
    void process(double[] stereo, boolean isStereo);
}
