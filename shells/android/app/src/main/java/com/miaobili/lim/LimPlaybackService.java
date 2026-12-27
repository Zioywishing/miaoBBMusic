package com.miaobili.lim;

import android.annotation.SuppressLint;
import android.app.Notification;
import android.app.NotificationChannel;
import android.app.NotificationManager;
import android.app.PendingIntent;
import android.app.Service;
import android.content.Context;
import android.content.Intent;
import android.graphics.Bitmap;
import android.graphics.drawable.Icon;
import android.media.MediaMetadata;
import android.media.session.MediaSession;
import android.media.session.PlaybackState;
import android.os.IBinder;
import android.util.Log;

import java.lang.ref.WeakReference;

/**
 * System playback controls, sharing the Activity's main looper. The Rust host
 * owns the queue and Media3 clock. No URLs, cookies or decoder handles leave it.
 */
public final class LimPlaybackService extends Service {
    private static final String CHANNEL = "lim-playback";
    private static final int ID = 8301;
    private static final int IMMUTABLE = PendingIntent.FLAG_IMMUTABLE | PendingIntent.FLAG_UPDATE_CURRENT;

    static final class State {
        final String title, artist;
        final long position, duration;
        final float speed;
        final boolean playing, loading, live, previous, next;
        final Bitmap cover;

        State(String title, String artist, long position, long duration, float speed, boolean playing,
              boolean loading, boolean live, boolean previous, boolean next, Bitmap cover) {
            this.title = title.isEmpty() ? "MiaoBili" : title;
            this.artist = artist.isEmpty() ? "MiaoBili" : artist;
            this.position = position;
            this.duration = duration;
            this.speed = speed;
            this.playing = playing;
            this.loading = loading;
            this.live = live;
            this.previous = previous;
            this.next = next;
            this.cover = cover;
        }

        boolean sameMetadata(State other) {
            return other != null && title.equals(other.title) && artist.equals(other.artist)
                    && cover == other.cover && duration == other.duration && live == other.live;
        }
    }

    private static WeakReference<LimGlView> owner = new WeakReference<>(null);
    private static State latest;
    private static LimPlaybackService service;
    private static boolean starting, startDenied;
    private boolean foreground;
    private MediaSession session;
    private PendingIntent launch;
    private NotificationManager notifications;
    private State published;

    static void onAppResumed() {
        // A background start may be denied. Retry once the app is visible.
        startDenied = false;
    }

    private static void startFailed(RuntimeException error) {
        starting = false;
        startDenied = true;
        Log.w("MiaoBiliLIM", "Cannot start background playback", error);
    }

    static void sync(LimGlView view, State state) {
        if (owner.get() != view) owner = new WeakReference<>(view);
        latest = state;
        if (service != null && service.foreground) {
            service.publish(state);
        } else if (!starting && !startDenied) {
            Context app = view.getContext().getApplicationContext();
            starting = true;
            try {
                app.startForegroundService(new Intent(app, LimPlaybackService.class));
            } catch (IllegalStateException | SecurityException denied) {
                startFailed(denied);
            }
        }
    }

    static void detach(LimGlView view) {
        if (owner.get() != view) return;
        owner.clear();
        latest = null;
        startDenied = false;
        // If a start is still in flight, onStartCommand must promote first.
        if (service != null && service.foreground && !starting) service.finishPlayback();
    }

    private static void command(String action, long position) {
        LimGlView view = owner.get();
        if (view != null) view.sendMediaCommand(action, position);
    }

    @Override
    public void onCreate() {
        super.onCreate();
        service = this;
        notifications = getSystemService(NotificationManager.class);
        NotificationChannel channel = new NotificationChannel(CHANNEL, "媒体播放",
                NotificationManager.IMPORTANCE_LOW);
        channel.setShowBadge(false);
        notifications.createNotificationChannel(channel);
        launch = PendingIntent.getActivity(this, 0, new Intent(this, MainActivity.class)
                .addFlags(Intent.FLAG_ACTIVITY_CLEAR_TOP | Intent.FLAG_ACTIVITY_SINGLE_TOP), IMMUTABLE);
        session = new MediaSession(this, "MiaoBili LIM");
        session.setSessionActivity(launch);
        session.setCallback(new MediaSession.Callback() {
            @Override public void onPlay() { command("play", 0); }
            @Override public void onPause() { command("pause", 0); }
            @Override public void onSeekTo(long ms) { command("seek", ms); }
            @Override public void onSkipToPrevious() { command("prev", 0); }
            @Override public void onSkipToNext() { command("next", 0); }
            @Override public void onStop() { command("stop", 0); }
        });
    }

    @Override
    public int onStartCommand(Intent intent, int flags, int startId) {
        String action = intent == null ? null : intent.getAction();
        if (action != null) {
            command(action, 0);
            if (latest == null && !starting) stopSelfResult(startId);
            return START_NOT_STICKY;
        }
        starting = false;
        try {
            // A rapid close can arrive between startForegroundService and here.
            if (latest == null || owner.get() == null) {
                startForeground(ID, baseNotification().build());
                finishPlayback();
            } else {
                session.setActive(true);
                publish(latest);
            }
        } catch (IllegalStateException | SecurityException denied) {
            startFailed(denied);
            finishPlayback();
        }
        return START_NOT_STICKY;
    }

    // This channel only posts MediaStyle notifications with an active
    // MediaSession token, exempt from the Android 13 notification prompt.
    @SuppressLint({"MissingPermission", "NotificationPermission"})
    private void publish(State state) {
        boolean metadata = !state.sameMetadata(published);
        boolean transport = metadata || state.playing != published.playing
                || state.loading != published.loading || state.previous != published.previous
                || state.next != published.next;
        if (metadata) {
            MediaMetadata.Builder builder = new MediaMetadata.Builder()
                    .putString(MediaMetadata.METADATA_KEY_TITLE, state.title)
                    .putString(MediaMetadata.METADATA_KEY_ARTIST, state.artist);
            if (!state.live) builder.putLong(MediaMetadata.METADATA_KEY_DURATION, state.duration);
            if (state.cover != null) builder.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, state.cover);
            session.setMetadata(builder.build());
        }
        if (transport || state.position != published.position || state.speed != published.speed) {
            long actions = PlaybackState.ACTION_PLAY_PAUSE | PlaybackState.ACTION_PLAY
                    | PlaybackState.ACTION_PAUSE | PlaybackState.ACTION_STOP;
            if (!state.live) actions |= PlaybackState.ACTION_SEEK_TO;
            if (state.previous) actions |= PlaybackState.ACTION_SKIP_TO_PREVIOUS;
            if (state.next) actions |= PlaybackState.ACTION_SKIP_TO_NEXT;
            int mode = !state.playing ? PlaybackState.STATE_PAUSED
                    : state.loading ? PlaybackState.STATE_BUFFERING : PlaybackState.STATE_PLAYING;
            session.setPlaybackState(new PlaybackState.Builder().setActions(actions)
                    .setState(mode, state.position, mode == PlaybackState.STATE_PLAYING ? state.speed : 0)
                    .build());
        }
        if (!foreground) {
            startForeground(ID, notification(state));
            foreground = true;
        } else if (transport) {
            notifications.notify(ID, notification(state));
        }
        published = state;
    }

    private PendingIntent control(String action) {
        return PendingIntent.getService(this, 0,
                new Intent(this, LimPlaybackService.class).setAction(action), IMMUTABLE);
    }

    private Notification.Action button(int icon, String label, String action) {
        return new Notification.Action.Builder(Icon.createWithResource(this, icon),
                label, control(action)).build();
    }

    private Notification.Builder baseNotification() {
        return new Notification.Builder(this, CHANNEL)
                .setSmallIcon(android.R.drawable.ic_media_play)
                .setCategory(Notification.CATEGORY_TRANSPORT)
                .setContentIntent(launch).setOnlyAlertOnce(true).setShowWhen(false)
                .setVisibility(Notification.VISIBILITY_PUBLIC);
    }

    private Notification notification(State state) {
        Notification.Builder builder = baseNotification().setContentTitle(state.title)
                .setContentText(state.artist).setLargeIcon(state.cover)
                .setOngoing(state.playing).setDeleteIntent(control("stop"));
        if (state.loading) builder.setSubText("缓冲中");
        if (state.previous) builder.addAction(button(android.R.drawable.ic_media_previous, "上一首", "prev"));
        builder.addAction(state.playing ? button(android.R.drawable.ic_media_pause, "暂停", "pause")
                : button(android.R.drawable.ic_media_play, "播放", "play"));
        if (state.next) builder.addAction(button(android.R.drawable.ic_media_next, "下一首", "next"));
        int[] compact = state.previous && state.next ? new int[]{0, 1, 2}
                : state.previous || state.next ? new int[]{0, 1} : new int[]{0};
        return builder.setStyle(new Notification.MediaStyle().setMediaSession(session.getSessionToken())
                .setShowActionsInCompactView(compact)).build();
    }

    private void finishPlayback() {
        session.setActive(false);
        stopForeground(STOP_FOREGROUND_REMOVE);
        foreground = false;
        published = null;
        stopSelf();
    }

    @Override
    public void onTaskRemoved(Intent rootIntent) {
        command("stop", 0);
        if (foreground) finishPlayback();
    }

    @Override
    public void onDestroy() {
        if (service == this) service = null;
        session.release();
        super.onDestroy();
    }

    @Override
    public IBinder onBind(Intent intent) { return null; }
}
