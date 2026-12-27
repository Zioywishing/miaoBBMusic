package com.miaobili.lim;

import android.content.Context;
import android.graphics.Bitmap;
import android.graphics.Color;
import android.graphics.Point;
import android.graphics.Rect;
import android.graphics.SurfaceTexture;
import android.os.SystemClock;
import android.view.Gravity;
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
import androidx.media3.datasource.DefaultHttpDataSource;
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
 * Activity-thread Media3 endpoint for Rust playback. The host supplies loopback
 * URLs. LIM draws the cover and controls above this non-interactive underlay.
 */
@UnstableApi
final class LimPlayer implements Player.Listener {
    private final Context context;
    private final boolean traceFrames;
    private VodTrace vodTrace;
    private final FrameLayout container;
    private final DefaultHttpDataSource.Factory http = new DefaultHttpDataSource.Factory();
    private final long[] state = new long[8];
    private final SceneProcessor effects = new SceneProcessor();
    private final StemMixer stems;

    private ExoPlayer player;
    private TextureView texture;
    final MbxVideo video;
    final MbxFrameHost frames;
    private SurfaceTexture renderedTexture;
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

    LimPlayer(Context context, FrameLayout container) {
        traceFrames = (context.getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0
                && new File(context.getFilesDir(), "trace-frames").isFile();
        stems = new StemMixer(traceFrames);
        video = new MbxVideo(context);
        frames = new MbxFrameHost(context);
        this.context = context.getApplicationContext();
        this.container = container;
        container.setBackgroundColor(Color.BLACK);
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
                    new DefaultHttpDataSource.Factory().setTransferListener(listener));
        }
    }

    // Physical pixels in the same coordinate space as LimView. A resize, including
    // fullscreen, only moves the existing texture and never resets the decoder.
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

    // Share the aspect and crop calculation between the video and pause lens.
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
        // A fully clipped TextureView may never create a surface. Until LIM has
        // a rect, keep one pixel behind its opaque cover so preparation can finish.
        boolean visible = width > 0 && height > 0;
        if (visible) contentSize(width, height, displaySize);
        else displaySize.set(1, 1);
        int w = displaySize.x;
        int h = displaySize.y;
        // Keep a single, window-sized TextureView. Animating layout params
        // requests traversal and resizes the decoder surface on each vsync.
        // View properties affect presentation only, leaving getBitmap intact.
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
            // Clip bounds are in the unscaled view's local space. Round out
            // on both edges. LIM clips the outermost fractional pixel.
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
        layoutVideo();
    }

    @Override
    public void onRenderedFirstFrame() {
        pauseBackdrop.reset();
        if (texture != null && !audioOnly) {
            renderedTexture = texture.getSurfaceTexture();
            if (traceFrames) {
                long now = System.nanoTime();
                android.util.Log.i("MiaoBiliLIM", "first_video_ns=" + now);
                if (vodTrace != null && vodTrace.frame == 0 && renderedTexture != null) {
                    vodTrace.frame = now;
                    android.util.Log.i("MiaoBiliLIM", "vod_video_bytes_ns=" + vodTrace.videoBytes
                            + " vod_audio_bytes_ns=" + vodTrace.audioBytes
                            + " vod_tracks_ns=" + vodTrace.tracks
                            + " vod_frame_ns=" + (now - vodTrace.start));
                }
            }
        }
    }

    @Override
    public void onPlaybackStateChanged(int state) {
        if (vodTrace != null && !vodTrace.ready && state == Player.STATE_READY) {
            vodTrace.ready = true;
            android.util.Log.i("MiaoBiliLIM", "vod_ready_ns=" + (System.nanoTime() - vodTrace.start));
        }
    }

    @Override
    public void onTracksChanged(Tracks tracks) {
        // READY with a disabled renderer should request a compatible pair
        // instead of silently losing the soundtrack or video.
        boolean video = tracks.containsType(C.TRACK_TYPE_VIDEO);
        boolean audio = tracks.containsType(C.TRACK_TYPE_AUDIO);
        if (video && vodTrace != null && vodTrace.tracks == 0) {
            vodTrace.tracks = System.nanoTime() - vodTrace.start;
        }
        if (listenOnly && video && !audio) {
            // A request made during resolve must not leave a silent video
            // with both renderers disabled when its tracks finally arrive.
            setAudioOnly(false);
            return;
        }
        if (audio || video) audioOnly = audio && (listenOnly || !video);
        if (audioOnly) renderedTexture = null;
        unsupportedTrack = (video && !listenOnly && !tracks.isTypeSelected(C.TRACK_TYPE_VIDEO))
                || (audio && !tracks.isTypeSelected(C.TRACK_TYPE_AUDIO));
    }

    // Also called after open, since ExoPlayer retains track selection across
    // items. Keep the audio renderer, playback position and play intent intact.
    boolean setAudioOnly(boolean enabled) {
        Tracks tracks = player.getCurrentTracks();
        boolean audio = tracks.containsType(C.TRACK_TYPE_AUDIO);
        boolean video = tracks.containsType(C.TRACK_TYPE_VIDEO);
        if (enabled && video && !audio) return false;
        boolean intrinsic = texture == null || (audio && !video);
        if (intrinsic && !enabled) return false;
        boolean disableVideo = enabled && !intrinsic;
        if (audioOnly != enabled) {
            audioOnly = enabled;
            renderedTexture = null;
            bufferingSince = 0;
        }
        if (listenOnly != disableVideo) {
            listenOnly = disableVideo;
            unsupportedTrack = false;
            player.setTrackSelectionParameters(player.getTrackSelectionParameters()
                    .buildUpon().setTrackTypeDisabled(C.TRACK_TYPE_VIDEO, disableVideo).build());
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
        container.setKeepScreenOn(!background && texture != null && !audioOnly && current.getPlayWhenReady()
                && (playbackState == Player.STATE_BUFFERING || playbackState == Player.STATE_READY));
    }

    @Override
    public void onPlayerError(PlaybackException error) {
        if (live && error.errorCode == PlaybackException.ERROR_CODE_BEHIND_LIVE_WINDOW) {
            player.seekToDefaultPosition();
            player.prepare();
        }
    }

    private MediaSource mediaSource(String video, String audio, boolean hls) {
        if (hls) return new HlsMediaSource.Factory(http).createMediaSource(MediaItem.fromUri(video));
        ProgressiveMediaSource.Factory factory = vodTrace == null
                ? new ProgressiveMediaSource.Factory(new androidx.media3.datasource.DefaultDataSource.Factory(context, http)) : vodTrace.factory(false);
        if (video.isEmpty()) return factory.createMediaSource(MediaItem.fromUri(audio));
        MediaSource primary = factory.createMediaSource(MediaItem.fromUri(video));
        if (audio.isEmpty() || audio.equals(video)) return primary;
        // Bilibili DASH returns independent indexed MP4 files. Feed both
        // extractors to one player so seek, buffering and rate share a clock.
        if (vodTrace != null) factory = vodTrace.factory(true);
        MediaSource sound = factory.createMediaSource(MediaItem.fromUri(audio));
        return new MergingMediaSource(/* adjustPeriodTimeOffsets= */ true,
                /* clipDurations= */ true, primary, sound);
    }

    // Load Media3 and construct its renderer chain once at idle. There is no
    // media item, network request, decoder, audio focus or wake lock until open.
    // The player and all listeners continue to live on the Activity looper.
    private final android.os.MessageQueue.IdleHandler warmAtIdle = this::warmPlayer;
    private boolean warmPlayer() {
        if (!background && player == null && container.isAttachedToWindow()) {
            try {
                ensurePlayer();
            } catch (RuntimeException failure) {
                // A speculative warm-up failure must not take down navigation.
                android.util.Log.w("MiaoBiliLIM", "Media3 warm-up unavailable", failure);
            }
        }
        return false;
    }
    private final Runnable scheduleWarm = () -> {
        if (!background && player == null) android.os.Looper.myQueue().addIdleHandler(warmAtIdle);
    };

    private void cancelWarm() {
        container.removeCallbacks(scheduleWarm);
        android.os.Looper.myQueue().removeIdleHandler(warmAtIdle);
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
                    out.add(new MbxFrameRenderer(ctx,getCodecAdapterFactory(),selector,joining,
                            fallback,handler,listener,frames));
                }
                @Override
                protected AudioSink buildAudioSink(Context ctx, boolean floatOutput, boolean trackParams) {
                    // Keep Media3's Sonic processor, media clock mapping and speed
                    // changes. Enabled block processors run in the selected order.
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

    // Called only by android_playback.rs. A negative start selects the live edge.
    void open(String video, String audio, boolean hls, long startMs,
              boolean paused, float volume, float speed) {
        long started = traceFrames ? System.nanoTime() : 0;
        // Rust normally stopped the previous source before resolving this one.
        // Live line switches and finished items can still own a source here.
        if (texture != null || (player != null && (player.getMediaItemCount() != 0
                || player.getPlaybackState() != Player.STATE_IDLE))) stop();
        vodTrace = traceFrames && startMs >= 0 && !video.isEmpty() ? new VodTrace(started) : null;
        ensurePlayer();
        if (!video.isEmpty()) {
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
        audioOnly = video.isEmpty();
        updateFrameOutput();
        MediaSource source = mediaSource(video, audio, hls);
        if (live) player.setMediaSource(source);
        else player.setMediaSource(source, startMs);
        player.setVolume(volume);
        setSpeed(speed);
        setPaused(paused);
        player.prepare();
        stems.source(live ? null : audio.isEmpty() ? video : audio);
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

    // Polled only while the lens is visible. Null means no new source frame.
    byte[] pauseSample(int side, int stageWidth, int stageHeight) {
        if (side <= 0) {
            pauseBackdrop.reset();
            return null;
        }
        if (background || audioOnly || texture == null || renderedTexture == null
                || texture.getSurfaceTexture() != renderedTexture || !texture.isAvailable()) return null;
        contentSize(stageWidth, stageHeight, displaySize);
        VideoSize videoSize = player.getVideoSize();
        // PixelCopy's crop is in producer pixels. The content aspect and
        // the size of the buffer containing those pixels are independent.
        android.util.Size buffer=frames.displayedBuffer;
        try {
            return pauseBackdrop.sample(texture, side, displaySize.x, displaySize.y,
                    buffer==null ? videoSize.width : buffer.getWidth(),
                    buffer==null ? videoSize.height : buffer.getHeight(), mirror);
        } catch (IllegalStateException detached) {
            pauseBackdrop.reset();
            return null;
        }
    }

    // Called synchronously from the Activity thread. Only publish a complete
    // PNG at the exact app-private path chosen by the caller.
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

    // Export only display fields. MediaItem, metadata, headers and media URLs
    // stay on the player side of the bridge.
    String streamInfo() throws JSONException {
        JSONObject info = new JSONObject();
        Tracks tracks = player.getCurrentTracks();
        if (tracks.containsType(C.TRACK_TYPE_AUDIO)) {
            info.put("audioOnly", !tracks.containsType(C.TRACK_TYPE_VIDEO));
        }
        Format video = player.getVideoFormat();
        VideoSize size = player.getVideoSize();
        if (size.width > 0 && size.height > 0) {
            info.put("videoWidth", size.width);
            info.put("videoHeight", size.height);
        } else if (video != null && video.width > 0 && video.height > 0) {
            info.put("videoWidth", video.width);
            info.put("videoHeight", video.height);
        }
        if (video != null) {
            putFormat(info, "video", video);
            if (video.frameRate > 0 && Float.isFinite(video.frameRate)) {
                info.put("fps", (double) video.frameRate);
            }
        }
        Format audio = player.getAudioFormat();
        if (audio != null) {
            putFormat(info, "audio", audio);
            if (audio.sampleRate > 0) info.put("audioSampleRate", audio.sampleRate);
            if (audio.channelCount > 0) info.put("audioChannels", audio.channelCount);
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
            // Stay active for neutral scenes so live changes need no decoder restart.
            return format.encoding == C.ENCODING_PCM_16BIT ? format : AudioFormat.NOT_SET;
        }

        @Override
        protected void onFlush() {
            // A seek or decoder switch must not leak old delay lines into new audio.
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
                    // All-or-dry. Never expose a partially processed chain or a split buffer.
                    for (MbxProcessor e : active) e.reset();
                    return;
                }
            }
            // The worker transport has its own read deadline. Once every node has
            // produced a block, discarding it would only introduce a dry glitch.
            if (blocks == active) {
                output.put(chain);
                output.position(origin);
            } else for (MbxProcessor e : active) e.reset();
        }

    }

    // Borrowed synchronously from the UI thread. Keep field order in sync with
    // Rust's snapshot() and avoid object/string allocations on every tick.
    long[] snapshot() {
        int playbackState = player.getPlaybackState();
        PlaybackException error = player.getPlayerError();
        int code = error == null ? 0 : error.errorCode;
        if (code == 0 && playbackState == Player.STATE_READY && unsupportedTrack) {
            code = PlaybackException.ERROR_CODE_DECODING_FORMAT_UNSUPPORTED;
        }
        boolean ready = renderedTexture != null && texture != null
                && renderedTexture == texture.getSurfaceTexture();
        if (ready && vodTrace != null && !vodTrace.polled && vodTrace.frame != 0) {
            vodTrace.polled = true;
            android.util.Log.i("MiaoBiliLIM", "vod_frame_poll_ns=" + (System.nanoTime() - vodTrace.frame));
        }
        // A background TextureView may have no surface even while audio and
        // the playback clock are healthy. Still detect real network stalls.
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
        container.setKeepScreenOn(false);
    }

    void onResume() {
        background = false;
        updateFrameOutput();
        bufferingSince = 0;
        if (player != null) updateScreen(player);
        else container.postDelayed(scheduleWarm, 450);
    }

    private void updateFrameOutput() {
        frames.allowed = !background && !audioOnly && texture != null;
        if (container.getDisplay() != null) frames.refreshHz = container.getDisplay().getRefreshRate();
    }

    void stop() {
        frames.allowed = false;
        pauseBackdrop.reset();
        stems.source(null);
        vodTrace = null;
        bufferingSince = 0;
        live = false;
        if (player != null) {
            player.pause();
            player.stop();
            player.clearMediaItems();
            if (texture != null) player.clearVideoTextureView(texture);
        }
        if (texture != null) { video.attach(null); container.removeView(texture); }
        texture = null;
        renderedTexture = null;
        frames.displayedBuffer = null;
        unsupportedTrack = false;
        audioOnly = false;
        aspect = 0;
        container.setKeepScreenOn(false);
    }

    void release() {
        setExtensions(null, new MbxProcessor[0]);
        stems.release();
        video.close();
        frames.close();
        cancelWarm();
        stop();
        if (player != null) {
            player.removeListener(this);
            player.release();
            player = null;
        }
    }
}
