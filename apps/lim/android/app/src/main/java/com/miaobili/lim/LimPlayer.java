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
import java.util.ArrayList;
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
    private float pitch = 1f;

    LimPlayer(Context context, FrameLayout container) {
        traceFrames = (context.getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0
                && new File(context.getFilesDir(), "trace-frames").isFile();
        stems = new StemMixer(traceFrames);
        video = new MbxVideo(context);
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
                ? new ProgressiveMediaSource.Factory(http) : vodTrace.factory(false);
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
                protected AudioSink buildAudioSink(Context ctx, boolean floatOutput, boolean trackParams) {
                    // Keep Media3's Sonic processor, media clock mapping and speed
                    // changes. Run the rest of the scene after its pitch stage.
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
        player.setPlaybackParameters(new PlaybackParameters(speed, pitch));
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
        try {
            return pauseBackdrop.sample(texture, side, displaySize.x, displaySize.y,
                    videoSize.width, videoSize.height, mirror);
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
    void setExtensions(ExtensionAudio splitter, ExtensionAudio[] blocks) {
        if (effects.extension != splitter) {
            stems.reset();
            effects.extension = splitter;
        }
        if (!Arrays.equals(effects.blocks, blocks)) {
            effects.blocks = blocks;
            for (ExtensionAudio effect : blocks) effect.reset();
        }
    }

    void setEffects(float[] slots) {
        LimAudioScene scene = new LimAudioScene(slots, effects.sampleRate);
        if (player != null && scene.pitch != pitch) {
            player.setPlaybackParameters(new PlaybackParameters(
                    player.getPlaybackParameters().speed, scene.pitch));
        }
        pitch = scene.pitch;
        effects.requested = scene;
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
        // Publish a complete scene from the UI. Filter history is touched only
        // by Media3's playback thread, with no locks or JNI calls per sample.
        volatile int sampleRate = 48000;
        volatile LimAudioScene requested = new LimAudioScene(new float[0], sampleRate);
        volatile ExtensionAudio extension;
        volatile ExtensionAudio[] blocks = new ExtensionAudio[0];
        private final ByteBuffer chain = ByteBuffer.allocateDirect(256 * 1024).order(java.nio.ByteOrder.nativeOrder());
        private LimAudioScene current;
        private LimAudioScene previous;
        private int fade;

        void resetExtension() {
            ExtensionAudio active = extension;
            if (active != null) active.reset();
            for (ExtensionAudio effect : blocks) effect.reset();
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
            previous = current = null;
            fade = 0;
            if (inputAudioFormat.sampleRate > 0) {
                sampleRate = inputAudioFormat.sampleRate;
                current = new LimAudioScene(requested.slots, sampleRate);
            }
        }

        @Override
        public void queueInput(ByteBuffer input) {
            if (!input.hasRemaining()) return;
            LimAudioScene next = requested;
            if (current == null || current.slots != next.slots) {
                previous = current;
                current = next.rate == sampleRate ? next : new LimAudioScene(next.slots, sampleRate);
                fade = previous == null ? 0 : 64;
            }
            ByteBuffer output = replaceOutputBuffer(input.remaining());
            int channels = inputAudioFormat.channelCount;
            if (!current.bypass() || previous != null) {
                while (input.remaining() >= channels * 2) {
                    double l = input.getShort() / 32768.0;
                    double r = channels > 1 ? input.getShort() / 32768.0 : l;
                    LimAudioScene.Frame sample = current.process(l, r, channels > 1);
                    if (previous != null) {
                        LimAudioScene.Frame old = previous.process(l, r, channels > 1);
                        double t = fade / 64.0;
                        sample.l += (old.l - sample.l) * t;
                        sample.r += (old.r - sample.r) * t;
                        if (--fade == 0) previous = null;
                    }
                    if (channels == 1) {
                        output.putShort(pcm((sample.l + sample.r) * 0.5));
                    } else {
                        output.putShort(pcm(sample.l)).putShort(pcm(sample.r));
                        for (int ch = 2; ch < channels; ch++) output.putShort(input.getShort());
                    }
                }
            }
            output.put(input);
            output.flip();
            ExtensionAudio[] active = blocks;
            if (active.length == 0 || channels <= 0 || sampleRate <= 0) return;
            int bytes = output.remaining();
            if (bytes == 0 || bytes > chain.capacity() || bytes % (2 * channels) != 0) {
                for (ExtensionAudio effect : active) effect.reset();
                return;
            }
            long duration = bytes / (2 * channels) * 1_000_000_000L / sampleRate;
            long deadline = System.nanoTime() + Math.min(16_000_000L, duration * 3 / 4);
            int origin = output.position();
            chain.clear();
            chain.put(output);
            chain.flip();
            output.position(origin);
            for (ExtensionAudio effect : active) {
                if (!effect.process(chain, sampleRate, channels, deadline)) {
                    // All-or-dry. Never expose a partially processed chain or a split buffer.
                    for (ExtensionAudio e : active) e.reset();
                    return;
                }
            }
            if (blocks == active && System.nanoTime() <= deadline) {
                output.put(chain);
                output.position(origin);
            } else for (ExtensionAudio e : active) e.reset();
        }

        private static short pcm(double v) {
            return (short) Math.max(-32768L, Math.min(32767L, Math.round(v * 32768)));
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
        bufferingSince = 0;
        container.setKeepScreenOn(false);
    }

    void onResume() {
        background = false;
        bufferingSince = 0;
        if (player != null) updateScreen(player);
        else container.postDelayed(scheduleWarm, 450);
    }

    void stop() {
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
        unsupportedTrack = false;
        audioOnly = false;
        aspect = 0;
        container.setKeepScreenOn(false);
    }

    void release() {
        setExtensions(null, new ExtensionAudio[0]);
        stems.release();
        video.close();
        cancelWarm();
        stop();
        if (player != null) {
            player.removeListener(this);
            player.release();
            player = null;
        }
    }
}

/**
 * PCM kernels for the built-in audio scene slots in plugins/{pitch,equalizer,
 * dynamics,reverb}/web/dsp.js. A frame in always yields a frame out. All taps,
 * coefficients and delay buffers are prepared outside the sample loop.
 */
final class LimAudioScene {
    private static final int STRIDE = 15; // stage followed by 14 parameter slots
    private static final double KNEE = 0.8912509381337456; // -1 dBFS
    final float[] slots;
    final int rate;
    final float pitch;

    static final class Frame {
        double l, r;
    }

    private final Frame frame = new Frame();
    private final Stage[] stages;

    LimAudioScene(float[] slots, int rate) {
        this.slots = slots;
        this.rate = rate;
        ArrayList<Stage> chain = new ArrayList<>();
        double shift = 0;
        for (int offset = 0; offset < slots.length; offset += STRIDE) {
            float[] p = Arrays.copyOfRange(slots, offset + 1, offset + STRIDE);
            switch ((int) slots[offset]) {
                case 250:
                    if (p[4] >= 0.5) {
                        shift += p[0] + p[1] / 100.0;
                        if (p[2] >= 0.5 || p[5] >= 0.5) chain.add(new Leveler(rate, p));
                    }
                    break;
                case 300:
                    if (p[12] >= 0.5) {
                        Equalizer eq = new Equalizer(rate, p);
                        if (eq.bands.length != 0 || eq.width != 1) chain.add(eq);
                    }
                    break;
                case 325:
                    if (p[0] >= 0.5 && (p[1] > 0 || p[2] > 0 || p[3] > 0)) {
                        chain.add(new Dynamics(rate, p));
                    }
                    break;
                case 350:
                    if (p[0] >= 0.5 && p[1] > 0) chain.add(new Reverb(rate, p));
                    break;
                default:
                    throw new IllegalArgumentException("Unknown audio stage");
            }
        }
        stages = chain.toArray(new Stage[0]);
        pitch = (float) Math.pow(2, shift / 12);
    }

    boolean bypass() {
        return stages.length == 0;
    }

    Frame process(double left, double right, boolean stereo) {
        frame.l = left;
        frame.r = right;
        for (Stage stage : stages) {
            stage.apply(frame, stereo);
            if (stage.limit) {
                frame.l = limit(frame.l);
                frame.r = limit(frame.r);
            }
        }
        return frame;
    }

    private static double limit(double input) {
        double magnitude = Math.abs(input);
        if (magnitude <= KNEE) return input;
        double limited = KNEE + (1 - KNEE) * Math.tanh((magnitude - KNEE) / (1 - KNEE));
        return Math.copySign(limited, input);
    }

    private abstract static class Stage {
        final boolean limit;

        Stage(float limiter) {
            limit = limiter >= 0.5;
        }

        abstract void apply(Frame frame, boolean stereo);
    }

    // Direct form II transposed, with independent channel memory.
    private static final class Biquad {
        final double b0, b1, b2, a1, a2;
        private double l1, l2, r1, r2;

        Biquad(double b0, double b1, double b2, double a0, double a1, double a2) {
            this.b0 = b0 / a0;
            this.b1 = b1 / a0;
            this.b2 = b2 / a0;
            this.a1 = a1 / a0;
            this.a2 = a2 / a0;
        }

        static Biquad bell(int rate, int freq, double db, double q) {
            double w = 2 * Math.PI * Math.min(freq, rate * 0.45) / rate;
            double a = Math.pow(10, db / 40);
            double alpha = Math.sin(w) / (2 * q);
            double c = -2 * Math.cos(w);
            return new Biquad(1 + alpha * a, c, 1 - alpha * a, 1 + alpha / a, c, 1 - alpha / a);
        }

        static Biquad bass(int rate, double db) {
            double w = 2 * Math.PI * 85 / rate;
            double a = Math.pow(10, db / 40);
            double c = Math.cos(w), t = Math.sqrt(2 * a) * Math.sin(w);
            double b = a + 1 - (a - 1) * c;
            double d = a + 1 + (a - 1) * c;
            return new Biquad(a * (b + t), 2 * a * (a - 1 - (a + 1) * c), a * (b - t),
                    d + t, -2 * (a - 1 + (a + 1) * c), d - t);
        }

        static Biquad highPass(int rate) {
            double w = 2 * Math.PI * 80 / rate;
            double c = Math.cos(w), a = Math.sin(w) / Math.sqrt(2);
            return new Biquad((1 + c) / 2, -1 - c, (1 + c) / 2, 1 + a, -2 * c, 1 - a);
        }

        void apply(Frame x) {
            double l = b0 * x.l + l1;
            l1 = b1 * x.l - a1 * l + l2;
            l2 = b2 * x.l - a2 * l;
            double r = b0 * x.r + r1;
            r1 = b1 * x.r - a1 * r + r2;
            r2 = b2 * x.r - a2 * r;
            x.l = l;
            x.r = r;
        }
    }

    private static final class Leveler extends Stage {
        private static final double MAX_GAIN = Math.pow(10, 14.0 / 20);
        final Biquad highPass;
        final Frame detector = new Frame();
        final double target, smooth, attack, release;
        double power, gain = 1;

        Leveler(int rate, float[] p) {
            super(p[5]);
            highPass = p[2] >= 0.5 ? Biquad.highPass(rate) : null;
            target = Math.pow(10, p[3] / 20.0);
            smooth = 1 - Math.exp(-1 / (rate * 0.28));
            attack = 1 - Math.exp(-1 / (rate * 0.14));
            release = 1 - Math.exp(-1 / (rate * 0.45));
        }

        @Override
        void apply(Frame x, boolean stereo) {
            if (highPass == null) return;
            detector.l = x.l;
            detector.r = x.r;
            highPass.apply(detector);
            double energy = (detector.l * detector.l + detector.r * detector.r) * 0.5;
            if (energy >= 0.000016 || power >= 0.000016) {
                power = power == 0 ? energy : power + smooth * (energy - power);
                if (power >= 0.000016) {
                    double wanted = Math.min(MAX_GAIN, Math.max(1 / MAX_GAIN, target / Math.sqrt(power)));
                    gain += (wanted < gain ? attack : release) * (wanted - gain);
                }
            }
            x.l *= gain;
            x.r *= gain;
        }
    }

    private static final class Equalizer extends Stage {
        static final int[] HZ = {31, 62, 125, 250, 500, 1000, 2000, 4000, 8000, 16000};
        final Biquad[] bands;
        final double width;

        Equalizer(int rate, float[] p) {
            super(p[13]);
            ArrayList<Biquad> filters = new ArrayList<>();
            for (int i = 0; i < HZ.length; i++) {
                if (p[i] != 0) filters.add(Biquad.bell(rate, HZ[i], p[i], 1.4));
            }
            if (p[10] != 0) filters.add(Biquad.bass(rate, p[10] * 0.09));
            bands = filters.toArray(new Biquad[0]);
            width = p[11] / 100.0;
        }

        @Override
        void apply(Frame x, boolean stereo) {
            for (Biquad filter : bands) filter.apply(x);
            if (stereo && width != 1) {
                double mid = 0.5 * (x.l + x.r);
                double side = 0.5 * (x.l - x.r) * width;
                x.l = mid + side;
                x.r = mid - side;
            }
        }
    }

    private static final class Delay {
        final float[] samples;
        int cursor;
        double filtered;

        Delay(int length) {
            samples = new float[Math.max(1, length)];
        }

        double exchange(double value) {
            double old = samples[cursor];
            samples[cursor] = (float) value;
            if (++cursor == samples.length) cursor = 0;
            return old;
        }
    }

    private static final class Dynamics extends Stage {
        final double threshold, slope, makeup, attack, release, feed, lowPass;
        final Delay left, right;
        final Biquad presence;
        double envelope;

        Dynamics(int rate, float[] p) {
            super(p[4]);
            double c = p[1] / 100.0;
            threshold = -10 - 18 * c;
            slope = 1 / (1 + 4.5 * c) - 1;
            makeup = Math.min(10, threshold * slope * 0.42);
            attack = Math.exp(-1 / (rate * 0.008));
            release = Math.exp(-1 / (rate * 0.18));
            feed = p[2] / 100.0 * Math.pow(10, -4.5 / 20);
            lowPass = 1 - Math.exp(-2 * Math.PI * 700 / rate);
            left = new Delay(Math.round(rate * 0.00025f));
            right = new Delay(left.samples.length);
            presence = p[3] > 0 ? Biquad.bell(rate, 3000, p[3] * 0.04, 0.9) : null;
        }

        @Override
        void apply(Frame x, boolean stereo) {
            if (slope != 0) {
                double peak = Math.max(Math.abs(x.l), Math.abs(x.r));
                envelope = peak + (peak > envelope ? attack : release) * (envelope - peak);
                double delta = 20 * Math.log10(envelope + 1e-12) - threshold;
                double knee = delta <= -3 ? 0 : delta < 3 ? (delta + 3) * (delta + 3) / 12 : delta;
                double gain = Math.pow(10, (makeup + slope * knee) / 20);
                x.l *= gain;
                x.r *= gain;
            }
            if (stereo && feed != 0) {
                left.filtered += lowPass * (left.exchange(x.l) - left.filtered);
                right.filtered += lowPass * (right.exchange(x.r) - right.filtered);
                x.l = (x.l + right.filtered * feed) / (1 + feed);
                x.r = (x.r + left.filtered * feed) / (1 + feed);
            }
            if (presence != null) presence.apply(x);
        }
    }

    private static final class Reverb extends Stage {
        static final int[] COMBS = {1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617};
        static final int[] ALLPASS = {556, 441, 341, 225};
        final Delay[] left, right;
        final Delay preL, preR;
        final double feedback, damping, dry, direct, cross;

        Reverb(int rate, float[] p) {
            super(p[6]);
            left = taps(rate, 0);
            right = taps(rate, 23);
            int delay = Math.round(p[4] * rate / 1000);
            preL = delay > 0 ? new Delay(delay) : null;
            preR = delay > 0 ? new Delay(delay) : null;
            feedback = 0.28 + p[2] * 0.67;
            damping = p[3] * 0.85;
            dry = Math.cos(p[1] * Math.PI / 200);
            double wet = 2.8 * Math.sin(p[1] * Math.PI / 200);
            direct = wet * (1 + p[5] / 100.0) / 2;
            cross = wet - direct;
        }

        private static Delay[] taps(int rate, int offset) {
            Delay[] taps = new Delay[COMBS.length + ALLPASS.length];
            for (int i = 0; i < taps.length; i++) {
                int len = i < COMBS.length ? COMBS[i] : ALLPASS[i - COMBS.length];
                taps[i] = new Delay(Math.round((len + offset) * (rate / 44100f)));
            }
            return taps;
        }

        private double diffuse(double input, Delay[] taps) {
            double sum = 0;
            for (int i = 0; i < COMBS.length; i++) {
                Delay tap = taps[i];
                double old = tap.samples[tap.cursor];
                tap.filtered = old + damping * (tap.filtered - old);
                tap.exchange(input + tap.filtered * feedback);
                sum += old;
            }
            for (int i = COMBS.length; i < taps.length; i++) {
                Delay tap = taps[i];
                double old = tap.samples[tap.cursor];
                double value = sum + 0.5 * old;
                tap.exchange(value);
                sum = old - 0.5 * value;
            }
            return sum;
        }

        @Override
        void apply(Frame x, boolean stereo) {
            double l = (0.75 * x.l + 0.25 * x.r) * 0.022;
            double r = (0.75 * x.r + 0.25 * x.l) * 0.022;
            l = diffuse(preL == null ? l : preL.exchange(l), left);
            r = diffuse(preR == null ? r : preR.exchange(r), right);
            x.l = dry * x.l + direct * l + cross * r;
            x.r = dry * x.r + direct * r + cross * l;
        }
    }
}
