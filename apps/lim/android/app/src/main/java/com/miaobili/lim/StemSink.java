package com.miaobili.lim;

import androidx.media3.common.C;
import androidx.media3.common.Format;
import androidx.media3.common.MimeTypes;
import androidx.media3.common.util.UnstableApi;
import androidx.media3.exoplayer.audio.AudioSink;
import androidx.media3.exoplayer.audio.ForwardingAudioSink;

import java.nio.ByteBuffer;

/** Mix decoded PCM on its source timeline, before trimming, Sonic and the effects chain. */
@UnstableApi
final class StemSink extends ForwardingAudioSink {
    private final StemMixer mixer;
    private int rate, channels, stride;
    private boolean floating;
    private long offsetUs;
    private ByteBuffer input, forwarded;
    private StemMixer.Session owner;
    private int origin;

    StemSink(AudioSink delegate, StemMixer mixer) {
        super(delegate);
        this.mixer = mixer;
    }

    @Override public void configure(Format format, int size, int[] map)
            throws AudioSink.ConfigurationException {
        super.configure(format, size, map);
        rate = format.sampleRate;
        channels = format.channelCount;
        floating = format.pcmEncoding == C.ENCODING_PCM_FLOAT;
        stride = MimeTypes.AUDIO_RAW.equals(format.sampleMimeType)
                && StemMix.supported(rate, channels)
                && (floating || format.pcmEncoding == C.ENCODING_PCM_16BIT)
                ? channels * (floating ? 4 : 2) : 0;
    }

    @Override public void setOutputStreamOffsetUs(long offsetUs) {
        super.setOutputStreamOffsetUs(offsetUs);
        this.offsetUs = offsetUs;
    }

    private void begin(ByteBuffer buffer, long presentationTimeUs) {
        input = forwarded = buffer;
        owner = null;
        StemMixer.Session s = mixer.current;
        if (s == null || !s.active() || !buffer.hasRemaining()) return;
        s.unsupported = stride == 0;
        if (stride == 0 || buffer.remaining() % stride != 0
                || presentationTimeUs == C.TIME_UNSET || offsetUs == C.TIME_UNSET) return;
        long pts = presentationTimeUs - offsetUs;
        int frames = buffer.remaining() / stride;
        s.submittedUs = pts + StemMix.timeUs(frames, rate);
        StemMix.Window[] windows = s.mix.windows;
        if (windows.length == 0) return;
        long start = StemMix.frame(pts, rate);
        if (!StemMix.intersects(windows, start, frames, rate)) return;
        ByteBuffer copy = s.scratch;
        if (copy == null || buffer.remaining() > copy.capacity()) return;
        // MediaCodec may return a read-only buffer at a nonzero byte offset.
        origin = buffer.position();
        copy.clear();
        copy.put(buffer);
        buffer.position(origin);
        copy.flip();
        ExtensionAudio.Routing routing = s.extension.routing;
        s.mix.apply(windows, copy, start, rate, channels, floating, routing.levels, routing.graph);
        forwarded = copy;
        owner = s;
    }

    @Override public boolean handleBuffer(ByteBuffer buffer, long presentationTimeUs, int encodedCount)
            throws AudioSink.InitializationException, AudioSink.WriteException {
        // DefaultAudioSink requires the same object for retries. Pin even a
        // dry first attempt so a newly arrived window cannot change it.
        if (buffer != input) begin(buffer, presentationTimeUs);
        if (owner != null && (owner != mixer.current || !owner.active())) {
            // Restore unconsumed dry bytes on revocation without swapping buffers.
            int position = forwarded.position();
            forwarded.put(buffer);
            buffer.position(origin + position);
            forwarded.position(position);
            owner = null;
        }
        boolean consumed = super.handleBuffer(forwarded, presentationTimeUs, encodedCount);
        if (forwarded != buffer) buffer.position(origin + forwarded.position());
        if (consumed) clearPending();
        return consumed;
    }

    private void clearPending() {
        input = forwarded = null;
        owner = null;
    }

    @Override public void flush() {
        super.flush();
        clearPending();
    }

    @Override public void reset() {
        super.reset();
        clearPending();
        stride = 0;
        offsetUs = 0;
    }

    @Override public void release() {
        super.release();
        clearPending();
    }
}
