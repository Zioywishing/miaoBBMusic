package com.miaobb.music.miaobbmusic_mobile

import android.app.*
import android.content.Intent
import android.content.pm.ServiceInfo
import android.media.MediaMetadata
import android.media.AudioManager
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.*
import android.view.Surface
import org.json.JSONObject

/** Generic media execution process and authoritative system playback session. */
@androidx.annotation.Keep
class MediaWorkerService : Service() {
    private external fun nativeCreate(): Long
    private external fun nativeRequest(handle: Long, request: String): String
    private external fun nativeAttachSurface(handle: Long, surface: Surface)
    private external fun nativeClose(handle: Long)
    private val thread = HandlerThread("media-control")
    private lateinit var control: Handler
    private lateinit var messenger: Messenger
    private lateinit var session: MediaSession
    private lateinit var wake: PowerManager.WakeLock
    private var handle = 0L
    private var title = "miaoBBMusic"
    private var artist = ""
    private var lastNotification = ""
    @Volatile private var closing = false
    private lateinit var audioManager: AudioManager
    private lateinit var focusRequest: AudioFocusRequest
    private var focused = false
    private var uiBound = false
    private var runtimeActivity = ""
    private var resumeOnGain = false
    private var resumeRevision = -1L
    private var focusRequested = false

    override fun onCreate() {
        super.onCreate()
        System.loadLibrary("miaobb_media_worker")
        handle = nativeCreate()
        thread.start()
        control = Handler(thread.looper) { message ->
            try {
                when (message.what) {
                    1 -> {
                        val request = message.data.getString("request") ?: "{}"
                        val method = JSONObject(request).optString("method")
                        if (method == "nativePlayer.pause" || method == "nativePlayer.stop" || method == "nativePlayer.open") resumeOnGain = false
                        val text = nativeRequest(handle, request)
                        reply(message, text)
                        publish()
                    }
                    2 -> {
                        @Suppress("DEPRECATION") val surface = message.data.getParcelable<Surface>("surface")
                        if (surface == null) throw IllegalArgumentException("MISSING_VIDEO_SURFACE")
                        try { nativeAttachSurface(handle, surface) } finally { surface.release() }
                        reply(message, "{\"result\":{\"attached\":true}}")
                    }
                    4 -> {
                        closing = true; handle = 0L
                        android.os.Process.killProcess(android.os.Process.myPid())
                    }
                    3 -> { title = message.data.getString("title") ?: title; artist = message.data.getString("artist") ?: artist; publish() }
                }
            } catch (error: Exception) { reply(message, JSONObject().put("error", error.toString()).toString()) }
            true
        }
        messenger = Messenger(control)
        audioManager = getSystemService(AUDIO_SERVICE) as AudioManager
        focusRequest = AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN)
            .setAudioAttributes(AudioAttributes.Builder().setUsage(AudioAttributes.USAGE_MEDIA).setContentType(AudioAttributes.CONTENT_TYPE_MUSIC).build())
            .setOnAudioFocusChangeListener({ change ->
                if (!closing) when (change) {
                    AudioManager.AUDIOFOCUS_GAIN -> {
                        focused = true
                        nativeRequest(handle, "{\"method\":\"nativePlayer.audioFocus\",\"payload\":{\"allowed\":true}}")
                        if (resumeOnGain) {
                            resumeOnGain = false
                            nativeRequest(handle, JSONObject().put("method", "nativePlayer.restoreIntent").put("payload", JSONObject().put("playing", true).put("expectedRevision", resumeRevision)).toString())
                        }
                        publish()
                    }
                    AudioManager.AUDIOFOCUS_LOSS, AudioManager.AUDIOFOCUS_LOSS_TRANSIENT, AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
                        val current = JSONObject(nativeRequest(handle, "{\"method\":\"nativePlayer.snapshot\"}")).optJSONObject("result")
                        focused = false
                        nativeRequest(handle, "{\"method\":\"nativePlayer.audioFocus\",\"payload\":{\"allowed\":false}}")
                        val paused = JSONObject(nativeRequest(handle, JSONObject().put("method", "nativePlayer.restoreIntent").put("payload", JSONObject().put("playing", false).put("expectedRevision", current?.optLong("intentRevision") ?: -1)).toString())).optJSONObject("result")
                        resumeOnGain = change != AudioManager.AUDIOFOCUS_LOSS && current?.optString("desired") == "playing" && paused?.optBoolean("applied") == true
                        resumeRevision = paused?.optLong("appliedRevision", -1) ?: -1
                        publish()
                    }
                }
            }, control).build()
        wake = (getSystemService(POWER_SERVICE) as PowerManager).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "miaobb:media-worker").also { it.setReferenceCounted(false) }
        val manager = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
        manager.createNotificationChannel(NotificationChannel("native-media", "媒体播放", NotificationManager.IMPORTANCE_LOW))
        session = MediaSession(this, "miaoBBMusic native").apply {
            isActive = true
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() { command("nativePlayer.play") }
                override fun onPause() { command("nativePlayer.pause") }
                override fun onStop() { command("nativePlayer.stop") }
                override fun onSeekTo(pos: Long) { command("nativePlayer.seek", JSONObject().put("positionMs", pos)) }
            }, control)
        }
        publish()

    }
    @Suppress("unused")
    @androidx.annotation.Keep
    private fun onRuntimeChanged() { if (!closing && ::control.isInitialized) control.post { publish() } }
    private fun command(method: String, payload: JSONObject = JSONObject()) {
        if (method == "nativePlayer.pause" || method == "nativePlayer.stop") resumeOnGain = false
        nativeRequest(handle, JSONObject().put("method", method).put("payload", payload).toString()); publish()
    }
    private fun reply(request: Message, response: String) {
        request.replyTo?.send(Message.obtain(null, request.what).apply { arg1 = request.arg1; data = Bundle().apply { putString("response", response) } })
    }
    private fun publish() {
        if (closing || handle == 0L) return
        val snapshot = JSONObject(nativeRequest(handle, "{\"method\":\"nativePlayer.snapshot\",\"payload\":{}}")).optJSONObject("result") ?: return
        val state = snapshot.optString("state")
        val wanted = snapshot.optString("desired") == "playing"
        if (resumeOnGain && snapshot.optLong("intentRevision") != resumeRevision) resumeOnGain = false
        if (wanted && !focused && !resumeOnGain) {
            focusRequested = true; focused = audioManager.requestAudioFocus(focusRequest) == AudioManager.AUDIOFOCUS_REQUEST_GRANTED
            nativeRequest(handle, "{\"method\":\"nativePlayer.audioFocus\",\"payload\":{\"allowed\":$focused}}")
            if (!focused) { nativeRequest(handle, "{\"method\":\"nativePlayer.pause\"}"); publish(); return }
        } else if (!wanted && !resumeOnGain && focusRequested) { audioManager.abandonAudioFocusRequest(focusRequest); focused = false; focusRequested = false; nativeRequest(handle, "{\"method\":\"nativePlayer.audioFocus\",\"payload\":{\"allowed\":false}}") }
        val tasks = JSONObject(nativeRequest(handle, "{\"method\":\"nativeTasks.summary\",\"payload\":{}}" )).optJSONObject("result")?.optInt("active") ?: 0
        val sessionActive = state != "idle" && state != "ended"
        session.isActive = sessionActive
        val activity = "$sessionActive|$tasks"
        if (runtimeActivity != activity) {
            runtimeActivity = activity
            sendBroadcast(Intent(AppHostService.RUNTIME_ACTIVITY).setPackage(packageName).putExtra("active", sessionActive || tasks > 0).putExtra("tasks", tasks))
        }
        val playing = state == "playing"
        val buffering = state == "buffering" || state == "preparing" || state == "seeking"
        if (wanted || tasks > 0) { if (!wake.isHeld) wake.acquire() } else if (wake.isHeld) wake.release()
        session.setMetadata(MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE, title).putString(MediaMetadata.METADATA_KEY_ARTIST, artist)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, snapshot.optDouble("durationMs").toLong()).build())
        session.setPlaybackState(PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_STOP or PlaybackState.ACTION_SEEK_TO)
            .setState(when { state == "error" -> PlaybackState.STATE_ERROR; buffering -> PlaybackState.STATE_BUFFERING; playing -> PlaybackState.STATE_PLAYING; state == "idle" || state == "ended" -> PlaybackState.STATE_STOPPED; else -> PlaybackState.STATE_PAUSED },
                snapshot.optDouble("positionMs").toLong(), if (playing) snapshot.optDouble("rate", 1.0).toFloat() else 0f, SystemClock.elapsedRealtime()).build())
        val key = "$title|$artist|$wanted|$state|$tasks"
        if (key != lastNotification) {
            lastNotification = key
            val open = PendingIntent.getActivity(this, 86, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val action = if (wanted) "pause" else "play"
            val controlIntent = PendingIntent.getService(this, 87, Intent(this, MediaWorkerService::class.java).setAction(action), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
            val notification = Notification.Builder(this, "native-media").setContentTitle(title).setContentText(artist).setSmallIcon(android.R.drawable.ic_media_play)
                .setContentIntent(open).setOnlyAlertOnce(true).setOngoing(true)
                .addAction(Notification.Action.Builder(android.graphics.drawable.Icon.createWithResource(this, if (wanted) android.R.drawable.ic_media_pause else android.R.drawable.ic_media_play), if (wanted) "暂停" else "播放", controlIntent).build())
                .setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken).setShowActionsInCompactView(0)).build()
            if (Build.VERSION.SDK_INT >= 29) {
                var types = if (wanted || tasks == 0) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK else 0
                if (tasks > 0) types = types or if (Build.VERSION.SDK_INT >= 35) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING else ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
                startForeground(86, notification, types)
            } else startForeground(86, notification)
        }
    }
    override fun onBind(intent: Intent?): IBinder { uiBound = true; return messenger.binder }
    override fun onUnbind(intent: Intent?): Boolean { uiBound = false; return true }
    override fun onRebind(intent: Intent?) { uiBound = true; super.onRebind(intent) }
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == "play" || intent?.action == "pause") control.post { command("nativePlayer.${intent.action}") }
        return START_NOT_STICKY
    }
    override fun onTaskRemoved(rootIntent: Intent?) { super.onTaskRemoved(rootIntent) }
    override fun onTimeout(startId: Int, fgsType: Int) {
        nativeRequest(handle, "{\"method\":\"nativeTasks.cancelAll\",\"payload\":{}}")
        stopForeground(STOP_FOREGROUND_REMOVE); stopSelf()
    }
    override fun onDestroy() {
        closing = true
        control.removeCallbacksAndMessages(null)
        // Serialize close after any in-flight JNI request on the control thread.
        control.post { handle = 0; thread.quitSafely() }
        if (wake.isHeld) wake.release()
        audioManager.abandonAudioFocusRequest(focusRequest)
        session.release(); stopForeground(STOP_FOREGROUND_REMOVE)
        super.onDestroy()
    }
}
