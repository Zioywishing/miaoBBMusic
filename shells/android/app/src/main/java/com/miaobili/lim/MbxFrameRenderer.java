package com.miaobili.lim;

import android.content.Context;
import android.os.Handler;
import android.view.Surface;
import androidx.media3.common.C;
import androidx.media3.common.ColorInfo;
import androidx.media3.common.Format;
import androidx.media3.exoplayer.ExoPlaybackException;
import androidx.media3.exoplayer.mediacodec.MediaCodecAdapter;
import androidx.media3.exoplayer.mediacodec.MediaCodecSelector;
import androidx.media3.exoplayer.video.MediaCodecVideoRenderer;
import androidx.media3.exoplayer.video.VideoRendererEventListener;
import java.nio.ByteBuffer;

/** Keep Media3's direct decoder output until a frame consumer has an input surface.
 * All codec interaction stays on the playback thread. The GPU never drives its clock. */
final class MbxFrameRenderer extends MediaCodecVideoRenderer {
    private final MbxFrameHost host;
    private MbxFramePipe pipe;
    private Surface display;
    private MediaCodecAdapter redirected;
    private long retryAt;

    MbxFrameRenderer(Context ctx, MediaCodecAdapter.Factory factory, MediaCodecSelector selector,
            long joining, boolean fallback, Handler handler, VideoRendererEventListener listener, MbxFrameHost host) {
        super(ctx, factory, selector, joining, fallback, handler, listener, 50);
        this.host = host;
    }

    @Override public void handleMessage(int type, Object message) throws ExoPlaybackException {
        if (type == MSG_SET_VIDEO_OUTPUT) {
            Surface next = message instanceof Surface ? (Surface)message : null;
            if (display != next) {
                detach(false);
                display = next;
            }
        }
        super.handleMessage(type,message);
    }

    private void detach(boolean restore) {
        MbxFramePipe p = pipe;
        if (p == null) return;
        MediaCodecAdapter codec = redirected;
        pipe = null;
        redirected = null;
        p.close();
        if (restore && codec != null && codec == getCodec() && display != null && display.isValid()) {
            codec.setOutputSurface(display);
        }
    }

    @Override protected void onCodecReleased(String name) {
        detach(false);
        super.onCodecReleased(name);
    }
    @Override protected void onDisabled() {
        detach(false);
        super.onDisabled();
    }
    @Override protected void onPositionReset(long positionUs, boolean joining) throws ExoPlaybackException {
        retryAt=0;
        detach(true);
        super.onPositionReset(positionUs,joining);
    }
    @Override public boolean isEnded() {
        return super.isEnded() && (pipe == null || !pipe.hasPending());
    }
    @Override public void render(long positionUs, long elapsedUs) throws ExoPlaybackException {
        if (pipe != null) {
            if (pipe.session != host.active() || pipe.failed || pipe.speed != getPlaybackSpeed()) detach(true);
            else if (getState()==STATE_STARTED && pipe.decoderTimedOut(System.nanoTime())) {
                // A late callback must never inherit the next frame's PTS.
                // Replace the entire input surface and let the codec render
                // directly during recovery. Keep the plugin session alive.
                pipe.session.decoderResets++;
                pipe.session.status="正在重连视频解码器";
                detach(true);
                retryAt=System.nanoTime()+250_000_000L;
            } else pipe.clock(positionUs - getOutputStreamOffsetUs(),getState()==STATE_STARTED);
        }
        super.render(positionUs,elapsedUs);
    }

    @Override protected void renderOutputBufferV21(MediaCodecAdapter codec, int index, long pts, long timeNs) {
        super.renderOutputBufferV21(codec,index,pts,timeNs);
        if(redirected==null)host.displayedBuffer=null;
    }

    @Override protected boolean processOutputBuffer(long positionUs, long elapsedUs,
            MediaCodecAdapter codec, ByteBuffer buffer, int index, int flags, int samples,
            long timestamp, boolean decodeOnly, boolean last, Format format) throws ExoPlaybackException {
        MbxFrameHost.Session selected = host.active();
        boolean usable = selected != null && display != null && display.isValid() && codec != null
                && format.drmInitData == null && format.cryptoType == C.CRYPTO_TYPE_NONE
                && !ColorInfo.isTransferHdr(format.colorInfo) && format.rotationDegrees == 0
                && format.width > 0 && format.height > 0 && format.width <= 4096 && format.height <= 4096
                && format.width * format.height <= 4096*2160;
        if (!usable && selected != null && format.width>0 && display!=null)
            selected.status="当前格式使用原画";
        if (pipe != null && (!usable || pipe.session != selected || pipe.width != format.width
                || pipe.height != format.height || (redirected != null && redirected != codec))) detach(true);
        if (usable && pipe == null && (retryAt==0 || System.nanoTime()>=retryAt)) {
            retryAt=0;
            pipe = new MbxFramePipe(host, selected, format.width,format.height, getPlaybackSpeed());
            pipe.clock(positionUs-getOutputStreamOffsetUs(), getState()==STATE_STARTED);
        }
        if (pipe != null && redirected == null && pipe.input != null) {
            try {
                codec.setOutputSurface(pipe.input);
                redirected = codec;
                pipe.attach(display);
            } catch (RuntimeException e) {
                selected.fail("解码器无法切换输出，已恢复原画");
                detach(true);
            }
        }
        if (redirected == null) {
            return super.processOutputBuffer(positionUs,elapsedUs,codec,buffer,index,flags,samples,
                    timestamp,decodeOnly,last,format);
        }
        long pts = timestamp - getOutputStreamOffsetUs();
        if ((decodeOnly && !last) || pts < 0 || (!last && timestamp < positionUs-50_000)) {
            skipOutputBuffer(codec,index,pts);
            return true;
        }
        if (!pipe.offer(pts, timestamp-positionUs)) return false;
        // A SurfaceTexture consumes immediately. Its listener pairs one release with one PTS.
        renderOutputBufferV21(codec,index,pts,System.nanoTime());
        return true;
    }
}
