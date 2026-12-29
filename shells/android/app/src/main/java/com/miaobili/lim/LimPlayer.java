package com.miaobili.lim;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Point;
import android.graphics.Rect;
import android.graphics.SurfaceTexture;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.view.Gravity;
import android.view.Surface;
import android.view.TextureView;
import android.widget.FrameLayout;

import androidx.media3.common.AudioAttributes;
import androidx.media3.common.C;
import androidx.media3.common.Format;
import androidx.media3.common.MediaItem;
import androidx.media3.common.MimeTypes;
import androidx.media3.common.PlaybackException;
import androidx.media3.common.PlaybackParameters;
import androidx.media3.common.Player;
import androidx.media3.common.Tracks;
import androidx.media3.common.VideoSize;
import androidx.media3.common.audio.AudioProcessor;
import androidx.media3.common.audio.BaseAudioProcessor;
import androidx.media3.common.util.UnstableApi;
import androidx.media3.datasource.DataSource;
import androidx.media3.datasource.DataSpec;
import androidx.media3.datasource.HttpDataSource;
import androidx.media3.datasource.TransferListener;
import androidx.media3.exoplayer.DefaultRenderersFactory;
import androidx.media3.exoplayer.ExoPlayer;
import androidx.media3.exoplayer.audio.AudioSink;
import androidx.media3.exoplayer.audio.DefaultAudioSink;
import androidx.media3.exoplayer.hls.HlsMediaSource;
import androidx.media3.exoplayer.source.MediaSource;
import androidx.media3.exoplayer.source.MergingMediaSource;
import androidx.media3.exoplayer.source.ProgressiveMediaSource;

import org.json.JSONException;
import org.json.JSONObject;

import java.io.File;
import java.io.FileOutputStream;
import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.file.Files;
import java.util.Arrays;

/**
 * Activity-thread Media3 endpoint.
 *
 * Supports two output modes:
 * 1. Main app mode ({@link #LimPlayer(Context, SnapshotListener)}): zero TextureView / FrameLayout;
 *    decodes to the GL-owned external {@link Surface} from {@link VideoGlImporter}, pushes clock
 *    snapshots + streamInfo asynchronously, and forwards MbxVideo color matrices to GL.
 * 2. Lab/probe mode ({@link #LimPlayer(Context, FrameLayout)}): retains TextureView + PauseBackdrop
 *    so MbxFrameProbe and MbxPlaybackTestActivity keep working unchanged.
 */
@UnstableApi
final class LimPlayer implements Player.Listener {
    // nativeMediaSnapshot flags bit definitions (INTERFACE_CONTRACT.md §2.4).
    static final int FLAG_PLAYING = 1 << 0;
    static final int FLAG_PAUSED = 1 << 1;
    static final int FLAG_BUFFERING = 1 << 2;
    static final int FLAG_ENDED = 1 << 3;
    static final int FLAG_VIDEO_READY = 1 << 4;
    static final int FLAG_AUDIO_ONLY = 1 << 5;
    static final int FLAG_LIVE = 1 << 6;
    static final int FLAG_UNSUPPORTED_TRACK = 1 << 7;

    private static final long HEARTBEAT_MS = 500L;
    private static final long LIVE_INFO_INTERVAL_MS = 3_000L;

    interface SnapshotListener {
        void onPlayerSnapshot(long epoch, long basePosMs, long baseElapsedMs, long durationMs,
                              float speed, int flags, int errorCode, int videoW, int videoH,
                              String streamInfoJson);
        void onVideoSizeChanged(int width, int height);
        void onVideoColorMatrix(float[] matrix20OrNull);
        void onVideoFrameCleared();
    }

    private final Context context;
    private final boolean traceFrames;
    private VodTrace vodTrace;
    private final FrameLayout container;
    private final SnapshotListener listener;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final LoopbackHttpDataSource.Factory http = new LoopbackHttpDataSource.Factory();
    private final long[] state = new long[8];
    private final SceneProcessor effects = new SceneProcessor();
    private final StemMixer stems;

    // Field name "player" is retained for MbxFrameProbe compatibility.
    private ExoPlayer player;
    private TextureView texture;
    final MbxVideo video;
    final MbxFrameHost frames;
    private SurfaceTexture renderedTexture;
    private Surface externalSurface;
    private int externalSurfaceGen;
    private boolean renderedExternalFrame;
    private boolean hasVideoTrackUrl;
    private long currentEpoch;
    private int lastVideoW, lastVideoH;
    private long lastStreamInfoAtMs;
    private boolean heartbeatScheduled;
    private boolean released;

    private int x, y, width, height;
    private float aspect;
    private String aspectMode = "fit";
    private boolean mirror;
    private boolean background;
    private boolean live;
    private boolean audioOnly;
    private boolean listenOnly;
    private boolean unsupportedTrack;
    private long bufferingSince;

    /** Legacy TextureView mode retained for MbxFrameProbe / MbxPlaybackTestActivity. */
    LimPlayer(Context context, FrameLayout container) {
        traceFrames = (context.getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0
                && new File(context.getFilesDir(), "trace-frames").isFile();
        stems = new StemMixer(traceFrames);
        video = new MbxVideo(context);
        frames = new MbxFrameHost(context);
        this.context = context.getApplicationContext();
        this.container = container;
        this.listener = null;
        container.setBackgroundColor(Color.BLACK);
    }

    /** Main application mode: zero TextureView, renders into GL-owned external Surface. */
    LimPlayer(Context context, SnapshotListener listener) {
        traceFrames = (context.getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0
                && new File(context.getFilesDir(), "trace-frames").isFile();
        stems = new StemMixer(traceFrames);
        video = new MbxVideo(context);
        frames = new MbxFrameHost(context);
        this.context = context.getApplicationContext();
        this.container = null;
        this.listener = listener;
        video.attachMatrixSink(matrix -> {
            if (!released && this.listener != null) {
                this.listener.onVideoColorMatrix(matrix);
            }
        });
    }

    void setDisplayRefreshRate(float hz) {
        if (hz > 0f && Float.isFinite(hz)) {
            frames.refreshHz = hz;
        }
    }

    boolean isActive() {
        return !released && player != null && currentEpoch != 0L
                && hasActiveMedia() && player.getPlaybackState() != Player.STATE_ENDED;
    }

    private boolean hasActiveMedia() {
        return player != null && (player.getMediaItemCount() != 0
                || player.getPlaybackState() != Player.STATE_IDLE);
    }

    private void notifyCachedVideoSize() {
        if (listener == null || released) return;
        int w = lastVideoW;
        int h = lastVideoH;
        if ((w <= 0 || h <= 0) && player != null) {
            VideoSize vs = player.getVideoSize();
            if (vs.width > 0 && vs.height > 0) {
                w = vs.width;
                h = vs.height;
                lastVideoW = w;
                lastVideoH = h;
            }
        }
        if (w > 0 && h > 0) {
            listener.onVideoSizeChanged(w, h);
        }
    }

    /** Attaches the GL-owned Surface created by VideoGlImporter on onSurfaceCreated(). */
    void attachVideoSurface(Surface surface, int surfaceGen) {
        if (released || container != null) return;
        if (surfaceGen <= externalSurfaceGen) return;
        externalSurfaceGen = surfaceGen;
        if (surface == null || !surface.isValid()) {
            clearVideoSurfaceInternal();
            return;
        }
        externalSurface = surface;
        renderedExternalFrame = false;
        if (!background && player != null && !audioOnly && hasActiveMedia()) {
            notifyCachedVideoSize();
            player.setVideoSurface(surface);
            video.setVideoActive(hasVideoTrackUrl);
            updateFrameOutput();
        }
    }

    void clearVideoSurface() {
        if (container != null) return;
        clearVideoSurfaceInternal();
    }

    private void clearVideoSurfaceInternal() {
        externalSurface = null;
        renderedExternalFrame = false;
        frames.allowed = false;
        if (player != null) {
            player.clearVideoSurface();
        }
    }

    // Only the opt-in debug trace receives elapsed times. Never log a URI,
    // request, media identifier, position, or format from the playing item.
    void traceResolve(long queue, long settings, long history, long resolve, long poll) {
        if (traceFrames) android.util.Log.i("MiaoBiliLIM", "vod_queue_ns=" + queue
                + " vod_settings_ns=" + settings + " vod_history_ns=" + history
                + " vod_resolve_ns=" + resolve + " vod_poll_ns=" + poll);
    }

    private static final class VodTrace {
        final long start;
        volatile long videoBytes, audioBytes;
        long tracks, frame;
        boolean ready, polled;

        VodTrace(long start) {
            this.start = start;
        }

        // Each loader owns its listener. Late callbacks stay with the old item.
        ProgressiveMediaSource.Factory factory(boolean audio) {
            TransferListener listener = new TransferListener() {
                @Override public void onTransferInitializing(DataSource s, DataSpec d, boolean n) {}
                @Override public void onTransferStart(DataSource s, DataSpec d, boolean n) {}
                @Override public void onTransferEnd(DataSource s, DataSpec d, boolean n) {}
                @Override public void onBytesTransferred(DataSource s, DataSpec d, boolean n, int bytes) {
                    if (bytes <= 0) return;
                    if (audio) {
                        if (audioBytes == 0) audioBytes = System.nanoTime() - start;
                    } else if (videoBytes == 0) {
                        videoBytes = System.nanoTime() - start;
                    }
                }
            };
            return new ProgressiveMediaSource.Factory(
                    new LoopbackHttpDataSource.Factory().setTransferListener(listener));
        }
    }

    // Legacy TextureView layout helpers (used only when container != null).
    void setRect(int x, int y, int width, int height) {
        if (this.x == x && this.y == y && this.width == width && this.height == height) {
            return;
        }
        this.x = x;
        this.y = y;
        this.width = width;
        this.height = height;
        layoutVideo();
    }

    void display(String mode, boolean mirrored) {
        if (mode.equals(aspectMode) && mirrored == mirror) return;
        aspectMode = mode;
        mirror = mirrored;
        layoutVideo();
    }

    private final Point displaySize = new Point();

    private void contentSize(int width, int height, Point out) {
        float ratio = "16:9".equals(aspectMode) ? 16f / 9
                : "4:3".equals(aspectMode) ? 4f / 3 : aspect;
        if (ratio > 0 && Float.isFinite(ratio)) {
            boolean fill = "fill".equals(aspectMode);
            int scaledWidth = Math.max(1, Math.round(height * ratio));
            int scaledHeight = Math.max(1, Math.round(width / ratio));
            out.set(fill ? Math.max(width, scaledWidth) : Math.min(width, scaledWidth),
                    fill ? Math.max(height, scaledHeight) : Math.min(height, scaledHeight));
        } else {
            out.set(width, height);
        }
    }

    private void layoutVideo() {
        if (texture == null) return;
        boolean visible = width > 0 && height > 0;
        if (visible) contentSize(width, height, displaySize);
        else displaySize.set(1, 1);
        int w = displaySize.x;
        int h = displaySize.y;
        int baseWidth = Math.max(1, texture.getWidth());
        int baseHeight = Math.max(1, texture.getHeight());
        float sx = (float) w / baseWidth;
        float sy = (float) h / baseHeight;
        int left = visible ? x + (width - w) / 2 : 0;
        int top = visible ? y + (height - h) / 2 : 0;
        texture.setScaleX(mirror ? -sx : sx);
        texture.setScaleY(sy);
        texture.setTranslationX(mirror ? left + w : left);
        texture.setTranslationY(top);
        if (visible && (w > width || h > height)) {
            int cropX = mirror ? left + w - x - width : x - left;
            int cropY = y - top;
            texture.setClipBounds(new Rect((int) Math.floor(cropX / sx),
                    (int) Math.floor(cropY / sy),
                    (int) Math.ceil((cropX + width) / sx),
                    (int) Math.ceil((cropY + height) / sy)));
        } else {
            texture.setClipBounds(null);
        }
    }

    @Override
    public void onVideoSizeChanged(VideoSize size) {
        aspect = size.height > 0 ? size.width * size.pixelWidthHeightRatio / size.height : 0;
        if (size.width > 0 && size.height > 0) {
            lastVideoW = size.width;
            lastVideoH = size.height;
            if (listener != null && !released) {
                listener.onVideoSizeChanged(size.width, size.height);
            }
        }
        layoutVideo();
        pushSnapshot(true);
    }

    @Override
    public void onRenderedFirstFrame() {
        pauseBackdrop.reset();
        if (container != null) {
            if (texture != null && !audioOnly) {
                renderedTexture = texture.getSurfaceTexture();
                logFirstFrame(renderedTexture != null);
            }
        } else if (!audioOnly && externalSurface != null && externalSurface.isValid()) {
            renderedExternalFrame = true;
            logFirstFrame(true);
            pushSnapshot(true);
        }
    }

    private void logFirstFrame(boolean validTarget) {
        if (!traceFrames) return;
        long now = System.nanoTime();
        android.util.Log.i("MiaoBiliLIM", "first_video_ns=" + now);
        if (vodTrace != null && vodTrace.frame == 0 && validTarget) {
            vodTrace.frame = now;
            android.util.Log.i("MiaoBiliLIM", "vod_video_bytes_ns=" + vodTrace.videoBytes
                    + " vod_audio_bytes_ns=" + vodTrace.audioBytes
                    + " vod_tracks_ns=" + vodTrace.tracks
                    + " vod_frame_ns=" + (now - vodTrace.start));
        }
    }

    @Override
    public void onPlaybackStateChanged(int playbackState) {
        if (vodTrace != null && !vodTrace.ready && playbackState == Player.STATE_READY) {
            vodTrace.ready = true;
            android.util.Log.i("MiaoBiliLIM", "vod_ready_ns=" + (System.nanoTime() - vodTrace.start));
        }
        pushSnapshot(playbackState == Player.STATE_READY);
        updateHeartbeat();
    }

    @Override
    public void onPlayWhenReadyChanged(boolean playWhenReady, int reason) {
        pushSnapshot(false);
        updateHeartbeat();
    }

    @Override
    public void onPositionDiscontinuity(Player.PositionInfo oldPosition,
                                        Player.PositionInfo newPosition, int reason) {
        pushSnapshot(false);
    }

    @Override
    public void onTracksChanged(Tracks tracks) {
        boolean videoTrack = tracks.containsType(C.TRACK_TYPE_VIDEO);
        boolean audioTrack = tracks.containsType(C.TRACK_TYPE_AUDIO);
        if (videoTrack && vodTrace != null && vodTrace.tracks == 0) {
            vodTrace.tracks = System.nanoTime() - vodTrace.start;
        }
        if (listenOnly && videoTrack && !audioTrack) {
            setAudioOnly(false);
            return;
        }
        boolean wasAudioOnly = audioOnly;
        if (audioTrack || videoTrack) audioOnly = audioTrack && (listenOnly || !videoTrack);
        if (audioOnly) {
            renderedTexture = null;
            renderedExternalFrame = false;
            if (!wasAudioOnly && container == null && player != null) {
                player.clearVideoSurface();
                if (listener != null && !released) {
                    listener.onVideoFrameCleared();
                }
            }
        }
        unsupportedTrack = (videoTrack && !listenOnly && !tracks.isTypeSelected(C.TRACK_TYPE_VIDEO))
                || (audioTrack && !tracks.isTypeSelected(C.TRACK_TYPE_AUDIO));
        if (container == null) {
            video.setVideoActive(!audioOnly && hasVideoTrackUrl);
        }
        pushSnapshot(true);
    }

    boolean setAudioOnly(boolean enabled) {
        if (player == null) return false;
        Tracks tracks = player.getCurrentTracks();
        boolean audio = tracks.containsType(C.TRACK_TYPE_AUDIO);
        boolean videoTrack = tracks.containsType(C.TRACK_TYPE_VIDEO);
        if (enabled && videoTrack && !audio) return false;
        boolean hasVideoSource = container != null ? (texture != null) : hasVideoTrackUrl;
        boolean intrinsic = !hasVideoSource || (audio && !videoTrack);
        if (intrinsic && !enabled) return false;
        boolean disableVideo = enabled && !intrinsic;
        boolean changed = (audioOnly != enabled) || (listenOnly != disableVideo);
        if (audioOnly != enabled) {
            audioOnly = enabled;
            renderedTexture = null;
            renderedExternalFrame = false;
            bufferingSince = 0;
        }
        if (listenOnly != disableVideo) {
            listenOnly = disableVideo;
            unsupportedTrack = false;
            player.setTrackSelectionParameters(player.getTrackSelectionParameters()
                    .buildUpon().setTrackTypeDisabled(C.TRACK_TYPE_VIDEO, disableVideo).build());
        }
        if (container == null) {
            if (audioOnly) {
                player.clearVideoSurface();
                if (listener != null && !released) {
                    listener.onVideoFrameCleared();
                }
            } else if (!background && externalSurface != null && externalSurface.isValid() && hasActiveMedia()) {
                notifyCachedVideoSize();
                player.setVideoSurface(externalSurface);
            }
            video.setVideoActive(!audioOnly && hasVideoTrackUrl);
            updateFrameOutput();
            if (changed) pushSnapshot(true);
        }
        return true;
    }

    @Override
    public void onEvents(Player current, Player.Events events) {
        updateScreen(current);
        if (effects.extension != null && !live) {
            stems.tick(effects.extension, current.getCurrentPosition(), current.getDuration(),
                    current.isPlaying(), current.getPlaybackParameters().speed);
        }
    }

    private void updateScreen(Player current) {
        int playbackState = current.getPlaybackState();
        updateFrameOutput();
        if (container != null) {
            container.setKeepScreenOn(!background && texture != null && !audioOnly && current.getPlayWhenReady()
                    && (playbackState == Player.STATE_BUFFERING || playbackState == Player.STATE_READY));
        }
    }

    private static int extractHttpStatus(PlaybackException error) {
        Throwable cursor = error;
        for (int depth = 0; cursor != null && depth < 8; depth++, cursor = cursor.getCause()) {
            if (cursor instanceof HttpDataSource.InvalidResponseCodeException invalid) {
                return invalid.responseCode;
            }
        }
        return 0;
    }

    @Override
    public void onPlayerError(PlaybackException error) {
        if (live && error.errorCode == PlaybackException.ERROR_CODE_BEHIND_LIVE_WINDOW) {
            player.seekToDefaultPosition();
            player.prepare();
            return;
        }
        int httpStatus = extractHttpStatus(error);
        android.util.Log.w("MiaoBiliLIM", "player_error code=" + error.errorCode
                + (httpStatus > 0 ? " http=" + httpStatus : ""));
        pushSnapshot(true);
        updateHeartbeat();
    }

    private MediaSource mediaSource(String videoUrl, String audioUrl, boolean hls) {
        if (hls) return new HlsMediaSource.Factory(http).createMediaSource(MediaItem.fromUri(videoUrl));
        ProgressiveMediaSource.Factory factory = vodTrace == null
                ? new ProgressiveMediaSource.Factory(new androidx.media3.datasource.DefaultDataSource.Factory(context, http))
                : vodTrace.factory(false);
        if (videoUrl.isEmpty()) return factory.createMediaSource(MediaItem.fromUri(audioUrl));
        MediaSource primary = factory.createMediaSource(MediaItem.fromUri(videoUrl));
        if (audioUrl.isEmpty() || audioUrl.equals(videoUrl)) return primary;
        if (vodTrace != null) factory = vodTrace.factory(true);
        MediaSource sound = factory.createMediaSource(MediaItem.fromUri(audioUrl));
        return new MergingMediaSource(/* adjustPeriodTimeOffsets= */ true,
                /* clipDurations= */ true, primary, sound);
    }

    // Speculative idle warm-up of ExoPlayer renderer chain.
    private final android.os.MessageQueue.IdleHandler warmAtIdle = this::warmPlayer;

    private boolean warmPlayer() {
        boolean attached = container == null ? !released : container.isAttachedToWindow();
        if (!background && player == null && attached) {
            try {
                ensurePlayer();
            } catch (RuntimeException failure) {
                android.util.Log.w("MiaoBiliLIM", "Media3 warm-up unavailable", failure);
            }
        }
        return false;
    }

    private final Runnable scheduleWarm = () -> {
        if (!background && !released && player == null) {
            Looper.myQueue().addIdleHandler(warmAtIdle);
        }
    };

    private void cancelWarm() {
        if (container != null) container.removeCallbacks(scheduleWarm);
        main.removeCallbacks(scheduleWarm);
        Looper.myQueue().removeIdleHandler(warmAtIdle);
    }

    private void ensurePlayer() {
        if (player == null) {
            long started = traceFrames ? System.nanoTime() : 0;
            DefaultRenderersFactory renderers = new DefaultRenderersFactory(context) {
                @Override
                protected void buildVideoRenderers(Context ctx, int mode,
                        androidx.media3.exoplayer.mediacodec.MediaCodecSelector selector, boolean fallback,
                        android.os.Handler handler, androidx.media3.exoplayer.video.VideoRendererEventListener listener,
                        long joining, java.util.ArrayList<androidx.media3.exoplayer.Renderer> out) {
                    out.add(new MbxFrameRenderer(ctx, getCodecAdapterFactory(), selector, joining,
                            fallback, handler, listener, frames));
                }

                @Override
                protected AudioSink buildAudioSink(Context ctx, boolean floatOutput, boolean trackParams) {
                    AudioSink sink = new DefaultAudioSink.Builder(ctx)
                            .setEnableFloatOutput(false)
                            .setEnableAudioTrackPlaybackParams(false)
                            .setAudioProcessorChain(new SceneChain(effects))
                            .build();
                    return new StemSink(sink, stems);
                }
            }.setEnableDecoderFallback(true);
            player = new ExoPlayer.Builder(context, renderers)
                    .setAudioAttributes(AudioAttributes.DEFAULT, true)
                    .setHandleAudioBecomingNoisy(true)
                    .setWakeMode(C.WAKE_MODE_LOCAL)
                    .build();
            player.addListener(this);
            if (traceFrames) android.util.Log.i("MiaoBiliLIM", "player_init_ns=" + (System.nanoTime() - started));
        }
    }

    // --- Asynchronous epoch-guarded API (Main app mode) ---

    void openAsync(long epoch, String videoUrl, String audioUrl, boolean hls, long startMs,
                   boolean paused, float volume, float speed, boolean audioOnlyRequested) {
        if (released || epoch < currentEpoch) return;
        long started = traceFrames ? System.nanoTime() : 0;
        currentEpoch = epoch;
        stopPlaybackOnly();

        vodTrace = traceFrames && startMs >= 0 && !videoUrl.isEmpty() ? new VodTrace(started) : null;
        ensurePlayer();
        hasVideoTrackUrl = !videoUrl.isEmpty();
        live = startMs < 0;
        boolean intrinsicAudio = videoUrl.isEmpty();
        audioOnly = intrinsicAudio || audioOnlyRequested;
        listenOnly = audioOnlyRequested && !intrinsicAudio;
        player.setTrackSelectionParameters(player.getTrackSelectionParameters()
                .buildUpon().setTrackTypeDisabled(C.TRACK_TYPE_VIDEO, listenOnly).build());

        if (!audioOnly && !background && externalSurface != null && externalSurface.isValid()) {
            player.setVideoSurface(externalSurface);
        } else {
            player.clearVideoSurface();
        }
        video.setVideoActive(!audioOnly && hasVideoTrackUrl);
        updateFrameOutput();

        MediaSource source = mediaSource(videoUrl, audioUrl, hls);
        if (live) player.setMediaSource(source);
        else player.setMediaSource(source, startMs);
        player.setVolume(volume);
        setSpeed(speed);
        setPaused(paused);
        player.prepare();
        stems.source(live ? null : audioUrl.isEmpty() ? videoUrl : audioUrl);
        if (traceFrames) android.util.Log.i("MiaoBiliLIM", "player_open_ns=" + (System.nanoTime() - started));

        pushSnapshot(true);
        updateHeartbeat();
    }

    void stopAsync(long epoch) {
        if (released || epoch < currentEpoch) return;
        currentEpoch = epoch;
        stopPlaybackOnly();
    }

    void setPausedAsync(long epoch, boolean paused) {
        if (released || epoch != currentEpoch || player == null) return;
        setPaused(paused);
        pushSnapshot(false);
        updateHeartbeat();
    }

    void seekAsync(long epoch, long positionMs) {
        if (released || epoch != currentEpoch || player == null) return;
        seek(positionMs);
        pushSnapshot(false);
    }

    void setVolumeAsync(long epoch, float volume) {
        if (released || epoch != currentEpoch || player == null) return;
        setVolume(volume);
    }

    void setSpeedAsync(long epoch, float speed) {
        if (released || epoch != currentEpoch || player == null) return;
        setSpeed(speed);
        pushSnapshot(false);
    }

    void setAudioOnlyAsync(long epoch, boolean enabled) {
        if (released || epoch != currentEpoch || player == null) return;
        setAudioOnly(enabled);
    }

    private void stopPlaybackOnly() {
        cancelHeartbeat();
        frames.allowed = false;
        pauseBackdrop.reset();
        stems.source(null);
        vodTrace = null;
        bufferingSince = 0;
        live = false;
        hasVideoTrackUrl = false;
        renderedExternalFrame = false;
        lastVideoW = 0;
        lastVideoH = 0;
        lastStreamInfoAtMs = 0;
        if (player != null) {
            player.pause();
            player.stop();
            player.clearMediaItems();
            player.clearVideoSurface();
        }
        frames.displayedBuffer = null;
        unsupportedTrack = false;
        audioOnly = false;
        listenOnly = false;
        aspect = 0;
        video.setVideoActive(false);
        if (listener != null && !released) {
            listener.onVideoFrameCleared();
        }
    }

    private final Runnable heartbeat = new Runnable() {
        @Override
        public void run() {
            heartbeatScheduled = false;
            if (released || listener == null || player == null || currentEpoch == 0L || !hasActiveMedia()) {
                return;
            }
            int playbackState = player.getPlaybackState();
            boolean playbackActive = playbackState != Player.STATE_ENDED
                    && (player.getPlayWhenReady() || playbackState == Player.STATE_BUFFERING);
            if (playbackActive) {
                pushSnapshot(false);
            } else if (!background && effects.extension != null && !live) {
                tickStems();
            }
            updateHeartbeat();
        }
    };

    private void tickStems() {
        if (released || player == null || live || !hasActiveMedia()) return;
        ExtensionAudio ext = effects.extension;
        if (ext == null) return;
        long basePosMs = Math.max(0L, player.getCurrentPosition());
        long durationMs = Math.max(0L, player.getDuration());
        stems.tick(ext, basePosMs, durationMs, player.isPlaying(),
                player.getPlaybackParameters().speed);
    }

    private void updateHeartbeat() {
        if (listener == null || released) return;
        boolean needStemTick = !background && effects.extension != null && !live;
        boolean shouldRun = player != null && currentEpoch != 0L && hasActiveMedia()
                && player.getPlaybackState() != Player.STATE_ENDED
                && (player.getPlayWhenReady()
                        || player.getPlaybackState() == Player.STATE_BUFFERING
                        || needStemTick);
        if (shouldRun) {
            if (!heartbeatScheduled) {
                heartbeatScheduled = true;
                main.postDelayed(heartbeat, HEARTBEAT_MS);
            }
        } else {
            cancelHeartbeat();
        }
    }

    private void cancelHeartbeat() {
        heartbeatScheduled = false;
        main.removeCallbacks(heartbeat);
    }

    private void pushSnapshot(boolean includeStreamInfo) {
        if (listener == null || released || player == null || currentEpoch == 0L) return;
        int playbackState = player.getPlaybackState();
        PlaybackException error = player.getPlayerError();
        int code = error == null ? 0 : error.errorCode;
        if (code == 0 && playbackState == Player.STATE_READY && unsupportedTrack) {
            code = PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED;
        }
        boolean videoReady = renderedExternalFrame && !audioOnly
                && externalSurface != null && externalSurface.isValid();
        boolean waiting = playbackState == Player.STATE_BUFFERING
                || (!background && playbackState == Player.STATE_READY && !videoReady && !audioOnly);
        long nowElapsed = SystemClock.elapsedRealtime();
        if (waiting && code == 0 && player.getPlayWhenReady()) {
            if (bufferingSince == 0L) bufferingSince = nowElapsed;
            if (nowElapsed - bufferingSince > (live ? 15_000L : 35_000L)) {
                code = PlaybackException.ERROR_CODE_TIMEOUT;
            }
        } else {
            bufferingSince = 0L;
        }

        long basePosMs = Math.max(0L, player.getCurrentPosition());
        long durationMs = live ? 0L : Math.max(0L, player.getDuration());
        float speed = player.getPlaybackParameters().speed;
        if (effects.extension != null && !live) {
            stems.tick(effects.extension, basePosMs, durationMs, player.isPlaying(), speed);
        }

        int flags = 0;
        if (player.isPlaying()) flags |= FLAG_PLAYING;
        if (!player.getPlayWhenReady()) flags |= FLAG_PAUSED;
        if (playbackState == Player.STATE_BUFFERING) flags |= FLAG_BUFFERING;
        if (playbackState == Player.STATE_ENDED) flags |= FLAG_ENDED;
        if (videoReady) flags |= FLAG_VIDEO_READY;
        if (audioOnly) flags |= FLAG_AUDIO_ONLY;
        if (live) flags |= FLAG_LIVE;
        if (unsupportedTrack) flags |= FLAG_UNSUPPORTED_TRACK;

        VideoSize size = player.getVideoSize();
        int vw = size.width > 0 ? size.width : lastVideoW;
        int vh = size.height > 0 ? size.height : lastVideoH;

        String infoJson = null;
        boolean needInfo = includeStreamInfo
                || (lastStreamInfoAtMs == 0L && (videoReady || audioOnly))
                || (live && !waiting && nowElapsed - lastStreamInfoAtMs >= LIVE_INFO_INTERVAL_MS);
        if (needInfo) {
            try {
                infoJson = streamInfo();
                lastStreamInfoAtMs = nowElapsed;
            } catch (JSONException ignored) {
                infoJson = null;
            }
        }

        listener.onPlayerSnapshot(currentEpoch, basePosMs, nowElapsed, durationMs,
                speed, flags, code, vw, vh, infoJson);
    }

    // --- Legacy synchronous TextureView API (retained for MbxFrameProbe / MbxPlaybackTestActivity) ---

    void open(String videoUrl, String audioUrl, boolean hls, long startMs,
              boolean paused, float volume, float speed) {
        long started = traceFrames ? System.nanoTime() : 0;
        if (texture != null || (player != null && (player.getMediaItemCount() != 0
                || player.getPlaybackState() != Player.STATE_IDLE))) stop();
        vodTrace = traceFrames && startMs >= 0 && !videoUrl.isEmpty() ? new VodTrace(started) : null;
        ensurePlayer();
        hasVideoTrackUrl = !videoUrl.isEmpty();
        if (!videoUrl.isEmpty() && container != null) {
            texture = new TextureView(container.getContext());
            this.video.attach(texture);
            texture.setImportantForAccessibility(TextureView.IMPORTANT_FOR_ACCESSIBILITY_NO);
            texture.setPivotX(0f);
            texture.setPivotY(0f);
            texture.addOnLayoutChangeListener((view, l, t, r, b, previousLeft, previousTop,
                    previousRight, previousBottom) -> {
                if (view == texture && (r - l != previousRight - previousLeft
                        || b - t != previousBottom - previousTop)) layoutVideo();
            });
            container.addView(texture, new FrameLayout.LayoutParams(
                    FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT,
                    Gravity.LEFT | Gravity.TOP));
            player.setVideoTextureView(texture);
        }
        live = startMs < 0;
        audioOnly = videoUrl.isEmpty();
        updateFrameOutput();
        MediaSource source = mediaSource(videoUrl, audioUrl, hls);
        if (live) player.setMediaSource(source);
        else player.setMediaSource(source, startMs);
        player.setVolume(volume);
        setSpeed(speed);
        setPaused(paused);
        player.prepare();
        stems.source(live ? null : audioUrl.isEmpty() ? videoUrl : audioUrl);
        if (traceFrames) android.util.Log.i("MiaoBiliLIM", "player_open_ns=" + (System.nanoTime() - started));
    }

    void setPaused(boolean paused) {
        player.setPlayWhenReady(!paused);
    }

    void seek(long positionMs) {
        bufferingSince = 0;
        stems.reset();
        effects.resetExtension();
        player.seekTo(positionMs);
    }

    void setVolume(float volume) {
        player.setVolume(volume);
    }

    void setSpeed(float speed) {
        player.setPlaybackParameters(new PlaybackParameters(speed));
    }

    private final PauseBackdrop pauseBackdrop = new PauseBackdrop();

    // Retained for MbxFrameProbe compatibility.
    byte[] pauseSample(int side, int stageWidth, int stageHeight) {
        if (side <= 0) {
            pauseBackdrop.reset();
            return null;
        }
        if (background || audioOnly || texture == null || renderedTexture == null
                || texture.getSurfaceTexture() != renderedTexture || !texture.isAvailable()) return null;
        contentSize(stageWidth, stageHeight, displaySize);
        VideoSize videoSize = player.getVideoSize();
        android.util.Size buffer = frames.displayedBuffer;
        try {
            return pauseBackdrop.sample(texture, side, displaySize.x, displaySize.y,
                    buffer == null ? videoSize.width : buffer.getWidth(),
                    buffer == null ? videoSize.height : buffer.getHeight(), mirror);
        } catch (IllegalStateException detached) {
            pauseBackdrop.reset();
            return null;
        }
    }

    // Retained for legacy callers.
    String capturePng(String path) {
        if (background || audioOnly || texture == null || renderedTexture == null
                || !texture.isAvailable() || texture.getSurfaceTexture() != renderedTexture
                || width <= 0 || height <= 0) {
            return "当前没有可截图的视频画面";
        }
        File pending = null;
        Bitmap frame = null;
        try {
            File target = new File(path);
            String root = context.getFilesDir().getCanonicalPath() + File.separator;
            if (!target.isAbsolute() || !target.getCanonicalPath().startsWith(root)) {
                return "截图需保存在应用目录中";
            }
            if (target.exists()) return "截图文件已存在";
            File directory = target.getParentFile();
            if (directory == null || (!directory.mkdirs() && !directory.isDirectory())) {
                return "无法创建截图目录";
            }
            VideoSize size = player.getVideoSize();
            frame = size.width > 0 && size.height > 0
                    ? texture.getBitmap(size.width, size.height) : texture.getBitmap();
            if (frame == null) return "无法读取视频画面，请重试";
            pending = File.createTempFile(".frame-", ".tmp", directory);
            try (FileOutputStream output = new FileOutputStream(pending)) {
                if (!frame.compress(Bitmap.CompressFormat.PNG, 100, output)) {
                    return "截图编码失败，请重试";
                }
            }
            Files.move(pending.toPath(), target.toPath());
            pending = null;
            return "";
        } catch (OutOfMemoryError error) {
            return "截图所需内存不足";
        } catch (IOException | RuntimeException error) {
            return "无法保存截图，请检查剩余空间后重试";
        } finally {
            if (frame != null) frame.recycle();
            if (pending != null) {
                try {
                    Files.deleteIfExists(pending.toPath());
                } catch (IOException ignored) {
                    // Preserve the original capture error.
                }
            }
        }
    }

    // Export only display fields. MediaItem, metadata, headers and media URLs stay here.
    String streamInfo() throws JSONException {
        JSONObject info = new JSONObject();
        Tracks tracks = player.getCurrentTracks();
        if (tracks.containsType(C.TRACK_TYPE_AUDIO)) {
            info.put("audioOnly", !tracks.containsType(C.TRACK_TYPE_VIDEO));
        }
        Format videoFormat = player.getVideoFormat();
        VideoSize size = player.getVideoSize();
        if (size.width > 0 && size.height > 0) {
            info.put("videoWidth", size.width);
            info.put("videoHeight", size.height);
        } else if (videoFormat != null && videoFormat.width > 0 && videoFormat.height > 0) {
            info.put("videoWidth", videoFormat.width);
            info.put("videoHeight", videoFormat.height);
        }
        if (videoFormat != null) {
            putFormat(info, "video", videoFormat);
            if (videoFormat.frameRate > 0 && Float.isFinite(videoFormat.frameRate)) {
                info.put("fps", (double) videoFormat.frameRate);
            }
        }
        Format audioFormat = player.getAudioFormat();
        if (audioFormat != null) {
            putFormat(info, "audio", audioFormat);
            if (audioFormat.sampleRate > 0) info.put("audioSampleRate", audioFormat.sampleRate);
            if (audioFormat.channelCount > 0) info.put("audioChannels", audioFormat.channelCount);
        }
        int errorHttp = extractHttpStatus(player.getPlayerError());
        if (errorHttp > 0) {
            info.put("errorHttpStatus", errorHttp);
        }
        return info.toString();
    }

    private static void putFormat(JSONObject info, String type, Format format) throws JSONException {
        String mime = format.sampleMimeType;
        String codec = mime == null ? format.codecs
                : MimeTypes.getCodecsCorrespondingToMimeType(format.codecs, mime);
        info.put(type + "Codec", codec == null ? mime : codec);
        if (format.averageBitrate > 0) {
            info.put(type + "BitrateKbps", format.averageBitrate / 1000.0);
        }
    }

    // The manager owns lifetimes. Adding a block effect must not reset the window decoder.
    void setExtensions(ExtensionAudio splitter, MbxProcessor[] blocks) {
        if (effects.extension != splitter) {
            stems.reset();
            effects.extension = splitter;
            if (listener != null && !released) {
                tickStems();
                updateHeartbeat();
            }
        }
        if (!Arrays.equals(effects.blocks, blocks)) {
            effects.blocks = blocks;
            for (MbxProcessor effect : blocks) effect.reset();
        }
    }

    private static final class SceneChain extends DefaultAudioSink.DefaultAudioProcessorChain {
        private final AudioProcessor[] processors;

        SceneChain(SceneProcessor effects) {
            AudioProcessor[] defaults = super.getAudioProcessors();
            processors = Arrays.copyOf(defaults, defaults.length + 1);
            processors[defaults.length] = effects;
        }

        @Override
        public AudioProcessor[] getAudioProcessors() {
            return processors;
        }
    }

    private static final class SceneProcessor extends BaseAudioProcessor {
        private int sampleRate = 48000;
        volatile ExtensionAudio extension;
        volatile MbxProcessor[] blocks = new MbxProcessor[0];
        private final ByteBuffer chain = ByteBuffer.allocateDirect(256 * 1024).order(java.nio.ByteOrder.nativeOrder());

        void resetExtension() {
            ExtensionAudio active = extension;
            if (active != null) active.reset();
            for (MbxProcessor effect : blocks) effect.reset();
        }

        @Override
        protected AudioFormat onConfigure(AudioFormat format) {
            return format.encoding == C.ENCODING_PCM_16BIT ? format : AudioFormat.NOT_SET;
        }

        @Override
        protected void onFlush() {
            resetExtension();
            if (inputAudioFormat.sampleRate > 0) sampleRate = inputAudioFormat.sampleRate;
        }

        @Override
        public void queueInput(ByteBuffer input) {
            if (!input.hasRemaining()) return;
            ByteBuffer output = replaceOutputBuffer(input.remaining());
            int channels = inputAudioFormat.channelCount;
            output.put(input);
            output.flip();
            MbxProcessor[] active = blocks;
            if (active.length == 0 || channels <= 0 || sampleRate <= 0) return;
            int bytes = output.remaining();
            if (bytes == 0 || bytes > chain.capacity() || bytes % (2 * channels) != 0) {
                for (MbxProcessor effect : active) effect.reset();
                return;
            }
            long duration = bytes / (2 * channels) * 1_000_000_000L / sampleRate;
            long deadline = System.nanoTime() + Math.min(16_000_000L, duration * 3 / 4);
            int origin = output.position();
            chain.clear();
            chain.put(output);
            chain.flip();
            output.position(origin);
            for (MbxProcessor effect : active) {
                if (!effect.process(chain, sampleRate, channels, deadline)) {
                    for (MbxProcessor e : active) e.reset();
                    return;
                }
            }
            if (blocks == active) {
                output.put(chain);
                output.position(origin);
            } else {
                for (MbxProcessor e : active) e.reset();
            }
        }
    }

    // Legacy polled snapshot retained for MbxFrameProbe / MbxPlaybackTestActivity.
    long[] snapshot() {
        int playbackState = player.getPlaybackState();
        PlaybackException error = player.getPlayerError();
        int code = error == null ? 0 : error.errorCode;
        if (code == 0 && playbackState == Player.STATE_READY && unsupportedTrack) {
            code = PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED;
        }
        boolean ready = container != null
                ? (renderedTexture != null && texture != null && renderedTexture == texture.getSurfaceTexture())
                : (renderedExternalFrame && externalSurface != null && externalSurface.isValid());
        if (ready && vodTrace != null && !vodTrace.polled && vodTrace.frame != 0) {
            vodTrace.polled = true;
            android.util.Log.i("MiaoBiliLIM", "vod_frame_poll_ns=" + (System.nanoTime() - vodTrace.frame));
        }
        boolean waiting = playbackState == Player.STATE_BUFFERING
                || (!background && playbackState == Player.STATE_READY && !ready && !audioOnly);
        if (waiting && code == 0 && player.getPlayWhenReady()) {
            long now = SystemClock.elapsedRealtime();
            if (bufferingSince == 0) bufferingSince = now;
            if (now - bufferingSince > (live ? 15_000 : 35_000)) {
                code = PlaybackException.ERROR_CODE_TIMEOUT;
            }
        } else {
            bufferingSince = 0;
        }
        state[0] = Math.max(0, player.getCurrentPosition());
        state[1] = live ? 0 : Math.max(0, player.getDuration());
        if (effects.extension != null && !live) {
            stems.tick(effects.extension, state[0], state[1], player.isPlaying(),
                    player.getPlaybackParameters().speed);
        }
        state[2] = player.getPlayWhenReady() ? 0 : 1;
        state[3] = waiting ? 1 : 0;
        state[4] = playbackState == Player.STATE_ENDED ? 1 : 0;
        state[5] = ready ? 1 : 0;
        state[6] = code;
        state[7] = audioOnly ? 1 : 0;
        return state;
    }

    void onPause() {
        pauseBackdrop.reset();
        cancelWarm();
        background = true;
        frames.allowed = false;
        bufferingSince = 0;
        if (container != null) {
            container.setKeepScreenOn(false);
        } else {
            // Detach video output surface immediately while keeping audio playback running seamlessly.
            clearVideoSurfaceInternal();
            if (hasActiveMedia()) {
                pushSnapshot(false);
            }
            updateHeartbeat();
        }
    }

    void onResume() {
        background = false;
        updateFrameOutput();
        bufferingSince = 0;
        if (player != null) {
            if (container != null) {
                updateScreen(player);
            } else {
                if (!audioOnly && hasActiveMedia() && externalSurface != null && externalSurface.isValid()) {
                    notifyCachedVideoSize();
                    player.setVideoSurface(externalSurface);
                    video.setVideoActive(hasVideoTrackUrl);
                    updateFrameOutput();
                }
                tickStems();
                updateHeartbeat();
            }
        } else {
            if (container != null) container.postDelayed(scheduleWarm, 450);
            else main.postDelayed(scheduleWarm, 450);
        }
    }

    private void updateFrameOutput() {
        boolean hasOutput = container != null
                ? (texture != null)
                : (externalSurface != null && externalSurface.isValid() && hasVideoTrackUrl);
        frames.allowed = !background && !audioOnly && hasOutput;
        if (container != null && container.getDisplay() != null) {
            frames.refreshHz = container.getDisplay().getRefreshRate();
        }
    }

    void stop() {
        cancelHeartbeat();
        frames.allowed = false;
        pauseBackdrop.reset();
        stems.source(null);
        vodTrace = null;
        bufferingSince = 0;
        live = false;
        hasVideoTrackUrl = false;
        renderedExternalFrame = false;
        lastVideoW = 0;
        lastVideoH = 0;
        lastStreamInfoAtMs = 0;
        if (player != null) {
            player.pause();
            player.stop();
            player.clearMediaItems();
            if (texture != null) player.clearVideoTextureView(texture);
            else player.clearVideoSurface();
        }
        if (texture != null && container != null) {
            video.attach(null);
            container.removeView(texture);
        }
        texture = null;
        renderedTexture = null;
        frames.displayedBuffer = null;
        unsupportedTrack = false;
        audioOnly = false;
        listenOnly = false;
        aspect = 0;
        video.setVideoActive(false);
        if (container != null) container.setKeepScreenOn(false);
    }

    void release() {
        released = true;
        cancelHeartbeat();
        setExtensions(null, new MbxProcessor[0]);
        stems.release();
        video.close();
        frames.close();
        cancelWarm();
        stop();
        externalSurface = null;
        if (player != null) {
            player.removeListener(this);
            player.release();
            player = null;
        }
    }
}
