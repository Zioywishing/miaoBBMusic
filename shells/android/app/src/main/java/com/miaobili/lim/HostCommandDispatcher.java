package com.miaobili.lim;

import android.annotation.SuppressLint;
import android.graphics.Bitmap;
import android.graphics.BitmapFactory;
import android.graphics.Rect;
import android.graphics.drawable.BitmapDrawable;
import android.os.SystemClock;
import android.text.Editable;
import android.text.InputFilter;
import android.text.InputType;
import android.text.Spanned;
import android.text.style.ImageSpan;
import android.util.Log;
import android.util.TypedValue;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.MotionEvent;
import android.view.View;
import android.view.inputmethod.EditorInfo;
import android.view.inputmethod.InputMethodManager;
import android.widget.FrameLayout;

import androidx.annotation.OptIn;
import androidx.media3.common.util.UnstableApi;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import dev.lim.input.LimEditText;

/**
 * UI-thread sequential executor for all 20 outbound HostCommand ops from INTERFACE_CONTRACT.md §2.3.
 * Owns the sole active LimEditText inside editorOverlay (Z = 0) and MediaSession artwork caching.
 */
@OptIn(markerClass = UnstableApi.class)
final class HostCommandDispatcher {
    private static final String TAG = "MiaoBiliDispatch";

    private final MainActivity activity;
    private final FrameLayout editorOverlay;
    private final LimPlayer player;
    private final LimExtensions extensions;
    private final LimDocuments documents;
    private final LimUpdater updater;
    private final InputMethodManager keyboard;

    private LimGlView glView;
    private float density = 1f;
    private int keyboardInsetPx;
    private boolean paused;
    private boolean closed;

    // Active IME overlay state (one LimEditText per connectionId, strictly on UI thread).
    private LimEditText editor;
    private long editorRevision;
    private boolean commentGrid;
    private int editorInk;
    private int editorMuted;
    private final Rect editorClip = new Rect();

    // MediaSession artwork & last session snapshot so mediaArtwork and mediaSession work in either order.
    private String artworkCoverUrl = "";
    private Bitmap artworkBitmap;
    private PendingSession lastSession;

    private static final class PendingSession {
        final String title;
        final String artist;
        final String cover;
        final long positionMs;
        final long sampledElapsedMs;
        final long durationMs;
        final float speed;
        final boolean playing;
        final boolean loading;
        final boolean live;
        final boolean canPrev;
        final boolean canNext;

        PendingSession(String title, String artist, String cover, long positionMs, long sampledElapsedMs,
                       long durationMs, float speed, boolean playing, boolean loading, boolean live,
                       boolean canPrev, boolean canNext) {
            this.title = title;
            this.artist = artist;
            this.cover = cover;
            this.positionMs = positionMs;
            this.sampledElapsedMs = sampledElapsedMs;
            this.durationMs = durationMs;
            this.speed = speed;
            this.playing = playing;
            this.loading = loading;
            this.live = live;
            this.canPrev = canPrev;
            this.canNext = canNext;
        }

        LimPlaybackService.State toServiceState(Bitmap coverBitmap) {
            long elapsed = SystemClock.elapsedRealtime() - sampledElapsedMs;
            long clockPos = playing && !loading
                    ? positionMs + Math.round(elapsed * speed)
                    : positionMs;
            if (durationMs > 0L) {
                clockPos = Math.min(clockPos, durationMs);
            }
            return new LimPlaybackService.State(
                    title, artist, Math.max(0L, clockPos), durationMs, speed,
                    playing, loading, live, canPrev, canNext, coverBitmap);
        }
    }

    private final LimEditText.Sink edits = new LimEditText.Sink() {
        @Override
        public void changed(long id, String value, int base, int extent, int start, int end) {
            if (closed || glView == null || editor == null || id != editor.connection) return;
            long rev = ++editorRevision;
            glView.sendImeSnapshot(id, rev, value, base, extent, start, end);
        }

        @Override
        public void focus(long id, boolean focused) {
            if (closed || glView == null || editor == null || id != editor.connection) return;
            if (commentGrid) return;
            glView.sendEditorFocus(id, focused);
        }
    };

    HostCommandDispatcher(MainActivity activity, FrameLayout editorOverlay,
                          LimPlayer player, LimExtensions extensions, LimDocuments documents,
                          LimUpdater updater) {
        this.activity = activity;
        this.editorOverlay = editorOverlay;
        this.player = player;
        this.extensions = extensions;
        this.documents = documents;
        this.updater = updater;
        this.keyboard = activity.getSystemService(InputMethodManager.class);
        updateDensity();
    }

    void attachGlView(LimGlView view) {
        this.glView = view;
    }

    void updateDensity() {
        float d = activity.getResources().getDisplayMetrics().density;
        density = (d > 0f && Float.isFinite(d)) ? d : 1f;
    }

    void setKeyboardInsetPx(int insetPx) {
        keyboardInsetPx = insetPx;
    }

    void setPaused(boolean paused) {
        this.paused = paused;
    }

    void flushEditor() {
        if (!closed && editor != null) {
            editor.flush();
        }
    }

    void onKeyboardHidden() {
        if (commentGrid || closed || paused || glView == null) return;
        // Dismiss the IME without submitting a query or throwing away a dialog draft.
        if (editor != null && editor.hasFocus() && activity.hasWindowFocus()) {
            editor.flush();
            glView.requestFocus();
        }
    }

    void close() {
        if (closed) return;
        closed = true;
        if (editor != null) {
            LimEditText old = editor;
            editor = null;
            editorRevision = 0L;
            old.unbind();
            editorOverlay.removeView(old);
        }
        lastSession = null;
        artworkBitmap = null;
        artworkCoverUrl = "";
    }

    void dispatch(String commandsJson, byte[][] blobs) {
        if (closed || commandsJson == null || commandsJson.isEmpty()) return;
        JSONArray commands;
        try {
            commands = new JSONArray(commandsJson);
        } catch (JSONException bad) {
            Log.w(TAG, "Malformed HostCommandBatch JSON");
            return;
        }
        int count = commands.length();
        for (int i = 0; i < count; i++) {
            if (closed) return;
            JSONObject cmd = commands.optJSONObject(i);
            if (cmd == null) continue;
            String op = cmd.optString("op", "");
            try {
                dispatchOne(op, cmd, blobs);
            } catch (RuntimeException failure) {
                Log.w(TAG, "HostCommand failed for op=" + op, failure);
            }
        }
    }

    private void dispatchOne(String op, JSONObject cmd, byte[][] blobs) {
        switch (op) {
            case "present":
                handlePresent(cmd);
                break;
            case "editor":
                handleEditor(cmd);
                break;
            case "correctEditor":
                handleCorrectEditor(cmd);
                break;
            case "decorateComment":
                handleDecorateComment(cmd, blobs);
                break;
            case "mediaOpen":
                handleMediaOpen(cmd);
                break;
            case "mediaStop":
                handleMediaStop(cmd);
                break;
            case "mediaPaused":
                player.setPausedAsync(cmd.optLong("epoch", 0L), cmd.optBoolean("paused", false));
                break;
            case "mediaSeek":
                player.seekAsync(cmd.optLong("epoch", 0L), cmd.optLong("positionMs", 0L));
                break;
            case "mediaVolume":
                player.setVolumeAsync(cmd.optLong("epoch", 0L), (float) cmd.optDouble("volume", 1.0));
                break;
            case "mediaSpeed":
                player.setSpeedAsync(cmd.optLong("epoch", 0L), (float) cmd.optDouble("speed", 1.0));
                break;
            case "mediaAudioOnly":
                handleMediaAudioOnly(cmd);
                break;
            case "mediaTraceResolve":
                player.traceResolve(
                        cmd.optLong("queue", 0L),
                        cmd.optLong("settings", 0L),
                        cmd.optLong("history", 0L),
                        cmd.optLong("resolve", 0L),
                        cmd.optLong("poll", 0L));
                break;
            case "mediaSession":
                handleMediaSession(cmd);
                break;
            case "mediaStopped":
                handleMediaStopped();
                break;
            case "mediaArtwork":
                handleMediaArtwork(cmd, blobs);
                break;
            case "copyText":
                activity.copyText(cmd.optString("text", ""));
                break;
            case "openUrl":
                activity.openUrl(cmd.optString("url", ""));
                break;
            case "docOpen":
                handleDocOpen(cmd);
                break;
            case "docSave":
                handleDocSave(cmd);
                break;
            case "installApk":
                updater.installApk(cmd.optLong("id", 0L), cmd.optString("path", ""));
                break;
            case "extCmd":
                handleExtCmd(cmd);
                break;
            default:
                Log.w(TAG, "Unknown HostCommand op=" + op);
                break;
        }
    }

    private void handlePresent(JSONObject cmd) {
        activity.presentWindow(
                cmd.optBoolean("fullscreen", false),
                cmd.optBoolean("inStage", false),
                cmd.optBoolean("autoRotateFullscreen", false),
                cmd.optBoolean("portraitVideo", false),
                cmd.optBoolean("screenLocked", false),
                cmd.optBoolean("lightStatusBar", true),
                cmd.optBoolean("lightNavBar", true));
        activity.setCanBack(cmd.optBoolean("back", false));
        activity.setKeepScreenOnWanted(cmd.optBoolean("keepScreenOn", false));
        if (glView != null) {
            glView.setPointerHand(cmd.optBoolean("hand", false));
        }
    }

    @SuppressLint("ClickableViewAccessibility")
    private void handleEditor(JSONObject cmd) {
        if (glView == null) return;
        long id = cmd.optLong("id", 0L);
        String initial = cmd.isNull("initial") ? null : cmd.optString("initial", null);
        String hint = cmd.isNull("hint") ? null : cmd.optString("hint", null);
        JSONArray bounds = cmd.optJSONArray("bounds");
        float x = bounds != null ? (float) bounds.optDouble(0, 0.0) : 0f;
        float y = bounds != null ? (float) bounds.optDouble(1, 0.0) : 0f;
        float w = bounds != null ? (float) bounds.optDouble(2, 0.0) : 0f;
        float h = bounds != null ? (float) bounds.optDouble(3, 0.0) : 0f;
        float clipTop = (float) cmd.optDouble("top", 0.0);
        float alpha = (float) cmd.optDouble("alpha", 1.0);
        float textSize = (float) cmd.optDouble("size", 14.0);
        int ink = cmd.optInt("ink", 0xff000000);
        int muted = cmd.optInt("muted", 0xff888888);
        boolean active = cmd.optBoolean("active", false);
        boolean search = cmd.optBoolean("search", false);
        boolean multiline = cmd.optBoolean("multiline", false);
        boolean comment = cmd.optBoolean("comment", false);
        boolean grid = cmd.optBoolean("grid", false);
        boolean sending = cmd.optBoolean("sending", false);
        int caret = cmd.optInt("caret", -1);
        int selectionBase = cmd.optInt("selectionBase", caret);

        boolean wasGrid = commentGrid;
        commentGrid = grid;

        if (editor != null && id != editor.connection) {
            LimEditText old = editor;
            old.setVisibility(View.GONE);
            old.setAlpha(0f);
            old.unbind();
            editor = null;
            editorRevision = 0L;
            if (!active) {
                if (keyboard != null) {
                    keyboard.hideSoftInputFromWindow(editorOverlay.getWindowToken(), 0);
                }
                glView.requestFocus();
            }
            editorOverlay.removeView(old);
            editorOverlay.requestTransparentRegion(editorOverlay);
        }
        if (id == 0L) return;

        int width = Math.max(1, Math.round(w * density));
        int height = Math.max(1, Math.round(h * density));
        boolean created = editor == null;
        if (created) {
            editorRevision = 0L;
            editor = createEditor(
                    id,
                    initial == null ? "" : initial,
                    hint,
                    search,
                    multiline,
                    selectionBase,
                    caret);
            if (multiline || comment) {
                editor.setGravity(Gravity.START | Gravity.TOP);
                editor.setOnTouchListener((v, event) -> {
                    if (commentGrid && event.getActionMasked() == MotionEvent.ACTION_DOWN) {
                        glView.sendEditorFocus(id, true);
                    }
                    return false;
                });
            }
            editorOverlay.addView(editor, new FrameLayout.LayoutParams(width, height));
            editorOverlay.requestTransparentRegion(editorOverlay);
        }

        LimEditText field = editor;
        if (field.getVisibility() != View.VISIBLE) {
            field.setVisibility(View.VISIBLE);
        }
        field.setShowSoftInputOnFocus(!grid);
        if (grid && (!wasGrid || keyboardInsetPx > 0) && keyboard != null) {
            keyboard.hideSoftInputFromWindow(editorOverlay.getWindowToken(), 0);
        }
        if (comment) {
            field.setCursorVisible(!sending);
        }
        FrameLayout.LayoutParams layout = (FrameLayout.LayoutParams) field.getLayoutParams();
        if (layout.width != width || layout.height != height) {
            layout.width = width;
            layout.height = height;
            field.setLayoutParams(layout);
        }
        float prevAlpha = field.getAlpha();
        field.setAlpha(alpha);
        if (prevAlpha == 0f && alpha > 0f) {
            field.invalidate();
        }
        field.setTranslationX(x * density);
        field.setTranslationY(y * density);
        int top = Math.min(height, Math.max(0, Math.round((clipTop - y) * density)));
        if (top != 0) editorClip.set(0, top, width, height);
        field.setClipBounds(top == 0 ? null : editorClip);

        float pixels = textSize * density;
        if (field.getTextSize() != pixels) {
            field.setTextSize(TypedValue.COMPLEX_UNIT_PX, pixels);
        }
        if (created || editorInk != ink || editorMuted != muted) {
            editorInk = ink;
            editorMuted = muted;
            field.setTextColor(ink);
            field.setHintTextColor(muted);
            field.setHighlightColor((ink & 0x00ffffff) | 0x38000000);
        }

        if (active && (!field.hasFocus() || (wasGrid && !grid))) {
            field.requestFocus();
            if (grid) return;
            field.post(() -> {
                if (editor == field && !commentGrid && field.hasFocus() && !paused && !closed && keyboard != null) {
                    keyboard.showSoftInput(field, InputMethodManager.SHOW_IMPLICIT);
                }
            });
        } else if (!active && field.hasFocus()) {
            glView.requestFocus();
        }
    }

    private LimEditText createEditor(
            long id,
            String initial,
            String hint,
            boolean search,
            boolean multiline,
            int selectionBase,
            int caret) {
        LimEditText field = new LimEditText(activity, id);
        field.setBackground(null);
        field.setPadding(0, 0, 0, 0);
        field.setIncludeFontPadding(false);
        field.setGravity(Gravity.START | Gravity.CENTER_VERTICAL);
        field.setInputType(InputType.TYPE_CLASS_TEXT | (multiline ? InputType.TYPE_TEXT_FLAG_MULTI_LINE : 0));
        field.setSingleLine(!multiline);
        field.setFilters(new InputFilter[]{new InputFilter.LengthFilter(65536)});
        field.setImeOptions((search ? EditorInfo.IME_ACTION_SEARCH :
                multiline ? EditorInfo.IME_ACTION_NONE : EditorInfo.IME_ACTION_DONE)
                | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN);
        field.setHint(hint);
        field.setOnEditorActionListener((view, action, event) -> {
            if (multiline && (event != null || action == EditorInfo.IME_ACTION_NONE)) return false;
            if (editor == field && glView != null && (event == null || (event.getAction() == KeyEvent.ACTION_DOWN
                    && event.getRepeatCount() == 0))) {
                field.flush();
                glView.sendKey(KeyEvent.KEYCODE_ENTER, 0, 0, 0);
            }
            return true;
        });
        int len = initial.length();
        int clampedExtent = caret < 0 ? len : Math.max(0, Math.min(caret, len));
        int clampedBase = selectionBase < 0 ? clampedExtent : Math.max(0, Math.min(selectionBase, len));
        field.bind(initial, clampedBase, clampedExtent, edits);
        return field;
    }

    private void handleCorrectEditor(JSONObject cmd) {
        long id = cmd.optLong("id", 0L);
        long revision = cmd.optLong("revision", 0L);
        if (editor == null || id != editor.connection) return;
        // Guard against async round-trip clobbering subsequent user keystrokes.
        // revision == 0 allows host-initiated programmatic replacements (e.g. watch.emote / watch.erase).
        if (revision > 0L && revision != editorRevision) return;
        if (revision == 0L) {
            editorRevision++;
        }
        String text = cmd.optString("text", "");
        int len = text.length();
        int base = Math.max(0, Math.min(cmd.optInt("base", 0), len));
        int extent = Math.max(0, Math.min(cmd.optInt("extent", base), len));
        int rawCompStart = cmd.optInt("compStart", -1);
        int rawCompEnd = cmd.optInt("compEnd", -1);
        int compStart = -1;
        int compEnd = -1;
        if (rawCompStart >= 0 && rawCompEnd > rawCompStart) {
            compStart = Math.min(rawCompStart, len);
            compEnd = Math.min(rawCompEnd, len);
            if (compEnd <= compStart) {
                compStart = -1;
                compEnd = -1;
            }
        }
        editor.correct(text, base, extent, compStart, compEnd);
    }

    private void handleDecorateComment(JSONObject cmd, byte[][] blobs) {
        long id = cmd.optLong("id", 0L);
        if (editor == null || (id != 0L && id != editor.connection)) return;
        String token = cmd.optString("token", "");
        if (token.isEmpty()) return;
        byte[] png = blobAt(blobs, cmd.optInt("blob", -1));
        if (png == null || png.length == 0) return;
        Bitmap bitmap = BitmapFactory.decodeByteArray(png, 0, png.length);
        if (bitmap == null) return;
        Editable text = editor.getText();
        int side = Math.round(editor.getTextSize() * 1.25f);
        String value = text.toString();
        for (int i = value.indexOf(token); i >= 0; i = value.indexOf(token, i + token.length())) {
            int end = i + token.length();
            for (ImageSpan old : text.getSpans(i, end, ImageSpan.class)) {
                text.removeSpan(old);
            }
            BitmapDrawable icon = new BitmapDrawable(activity.getResources(), bitmap);
            icon.setBounds(0, 0, side, side);
            text.setSpan(new ImageSpan(icon, ImageSpan.ALIGN_BOTTOM), i, end,
                    Spanned.SPAN_EXCLUSIVE_EXCLUSIVE);
        }
    }

    private void handleMediaOpen(JSONObject cmd) {
        long epoch = cmd.optLong("epoch", 0L);
        String video = cmd.optString("video", "");
        String audio = cmd.optString("audio", "");
        boolean hls = cmd.optBoolean("hls", false);
        boolean live = cmd.optBoolean("live", false);
        long startMs = live ? -1L : cmd.optLong("startMs", 0L);
        boolean mediaPaused = cmd.optBoolean("paused", false);
        float volume = (float) cmd.optDouble("volume", 1.0);
        float speed = (float) cmd.optDouble("speed", 1.0);
        boolean audioOnly = cmd.optBoolean("audioOnly", false);
        player.openAsync(epoch, video, audio, hls, startMs, mediaPaused, volume, speed, audioOnly);
    }

    private void handleMediaStop(JSONObject cmd) {
        player.stopAsync(cmd.optLong("epoch", 0L));
    }

    private void handleMediaAudioOnly(JSONObject cmd) {
        boolean audioOnly = cmd.optBoolean("audioOnly", false);
        player.setAudioOnlyAsync(cmd.optLong("epoch", 0L), audioOnly);
    }

    private void handleMediaSession(JSONObject cmd) {
        if (glView == null) return;
        String title = cmd.optString("title", "");
        String artist = cmd.optString("artist", "");
        String cover = cmd.optString("cover", "");
        long positionMs = cmd.optLong("positionMs", 0L);
        long durationMs = cmd.optLong("durationMs", 0L);
        float speed = (float) cmd.optDouble("speed", 1.0);
        boolean playing = cmd.optBoolean("playing", false);
        boolean loading = cmd.optBoolean("loading", false);
        boolean live = cmd.optBoolean("live", false);
        boolean canPrev = cmd.optBoolean("canPrev", false);
        boolean canNext = cmd.optBoolean("canNext", false);

        if (!cover.equals(artworkCoverUrl)) {
            artworkCoverUrl = cover;
            artworkBitmap = null;
        }
        String appName = activity.getString(R.string.app_name);
        PendingSession session = new PendingSession(
                title.isEmpty() ? appName : title, artist.isEmpty() ? appName : artist,
                cover, positionMs, SystemClock.elapsedRealtime(),
                durationMs, speed, playing, loading, live, canPrev, canNext);
        lastSession = session;
        LimPlaybackService.sync(glView, session.toServiceState(artworkBitmap));
    }

    private void handleMediaStopped() {
        if (glView != null) {
            LimPlaybackService.detach(glView);
        }
        lastSession = null;
        artworkCoverUrl = "";
        artworkBitmap = null;
    }

    private void handleMediaArtwork(JSONObject cmd, byte[][] blobs) {
        String cover = cmd.optString("cover", "");
        byte[] png = blobAt(blobs, cmd.optInt("blob", -1));
        Bitmap decoded = (png != null && png.length > 0)
                ? BitmapFactory.decodeByteArray(png, 0, png.length) : null;
        artworkCoverUrl = cover;
        artworkBitmap = decoded;
        if (glView != null && lastSession != null && cover.equals(lastSession.cover)) {
            LimPlaybackService.sync(glView, lastSession.toServiceState(decoded));
        }
    }

    private void handleDocOpen(JSONObject cmd) {
        long id = cmd.optLong("id", 0L);
        String kind = cmd.optString("kind", "");
        String error = documents.open(id, kind);
        if (error != null && glView != null) {
            glView.sendDocumentResult(id, null, error);
        }
    }

    private void handleDocSave(JSONObject cmd) {
        long id = cmd.optLong("id", 0L);
        String path = cmd.optString("path", "");
        String name = cmd.optString("name", "");
        String error = documents.save(id, path, name);
        if (error != null && glView != null) {
            glView.sendDocumentResult(id, null, error);
        }
    }

    private void handleExtCmd(JSONObject cmd) {
        long seq = cmd.optLong("seq", 0L);
        String method = cmd.optString("method", "");
        Object rawPayload = cmd.opt("payload");
        String payload;
        if (rawPayload == null || rawPayload == JSONObject.NULL) {
            payload = "{}";
        } else if (rawPayload instanceof String) {
            payload = (String) rawPayload;
        } else {
            payload = rawPayload.toString();
        }
        extensions.handleAsyncCommand(seq, method, payload);
    }

    private static byte[] blobAt(byte[][] blobs, int index) {
        if (blobs == null || index < 0 || index >= blobs.length) return null;
        return blobs[index];
    }
}
