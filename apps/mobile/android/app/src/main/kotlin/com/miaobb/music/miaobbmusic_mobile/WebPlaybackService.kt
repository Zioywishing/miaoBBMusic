package com.miaobb.music.miaobbmusic_mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.app.Service
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.drawable.Icon
import android.media.AudioManager
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.PowerManager
import java.io.ByteArrayOutputStream
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicLong

/** OS media controls/priority only; decoding, processing and content time belong to Web. */
class WebPlaybackService : Service() {
    companion object {
        private const val CHANNEL_ID = "web-playback"
        private const val NOTIFICATION_ID = 8301
        private const val MAX_COVER_BYTES = 2 * 1024 * 1024
        private const val COVER_TARGET_PX = 256
        private const val COVER_TIMEOUT_MS = 4000
        private const val ACTION_CMD_PREV = "com.miaobb.music.miaobbmusic_mobile.action.PREV"
        private const val ACTION_CMD_PLAY = "com.miaobb.music.miaobbmusic_mobile.action.PLAY"
        private const val ACTION_CMD_PAUSE = "com.miaobb.music.miaobbmusic_mobile.action.PAUSE"
        private const val ACTION_CMD_NEXT = "com.miaobb.music.miaobbmusic_mobile.action.NEXT"

        @Volatile
        private var activeService: WebPlaybackService? = null

        @Volatile
        private var foregroundActive = false

        @Volatile
        private var startDispatched = false

        @Volatile
        private var pendingDetach = false

        @Volatile
        private var latestState: Map<String, Any?>? = null

        fun isAlreadyStarted(): Boolean = foregroundActive || startDispatched

        fun requestDetach() {
            latestState = null
            val svc = activeService
            if (svc != null && foregroundActive && !startDispatched) {
                pendingDetach = false
                svc.detachAndStop()
            } else if (startDispatched) {
                // Never call Context.stopService() while a startForegroundService() is in flight!
                // Let onStartCommand() satisfy Android 12+ startForeground() first, then stop cleanly.
                pendingDetach = true
            } else if (svc != null) {
                pendingDetach = true
                svc.detachAndStop()
            }
        }

        fun syncAttachedState(appContext: Context, raw: Map<*, *>) {
            val snapshot = HashMap<String, Any?>(raw.size)
            for ((k, v) in raw) {
                if (k is String) snapshot[k] = v
            }
            if (snapshot["attached"] != true) {
                requestDetach()
                return
            }
            pendingDetach = false
            latestState = snapshot

            val svc = activeService
            if (svc != null && foregroundActive) {
                svc.applyStateSnapshot(snapshot, promoteForeground = false)
                return
            }
            if (startDispatched) {
                // Pending onStartCommand will pick up latestState automatically.
                return
            }
            val update = Intent(appContext, WebPlaybackService::class.java).apply {
                putExtra("attached", true)
            }
            startDispatched = true
            try {
                appContext.startForegroundService(update)
            } catch (_: Throwable) {
                startDispatched = false
            }
        }
    }

    private lateinit var session: MediaSession
    private var notificationManager: NotificationManager? = null
    private var wake: PowerManager.WakeLock? = null

    private val mainHandler = Handler(Looper.getMainLooper())
    private val coverExecutor = Executors.newSingleThreadExecutor()
    private val coverGeneration = AtomicLong(0L)

    @Volatile
    private var destroyed = false

    private var noisyRegistered = false
    private val noisyReceiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context?, intent: Intent?) {
            if (intent?.action == AudioManager.ACTION_AUDIO_BECOMING_NOISY && currentPlaying) {
                NativeTools.command("pauseNoisy")
            }
        }
    }

    private var currentAttached = false
    private var currentPlaying = false
    private var currentBuffering = false
    private var currentTitle = "MiaoBili"
    private var currentArtist = "MiaoBili"
    private var currentPositionMs = 0L
    private var currentDurationMs = 0L
    private var currentPlaybackRate = 1f
    private var currentCanPrev = false
    private var currentCanNext = false
    private var currentCoverUrl = ""
    private var cachedCoverBitmap: Bitmap? = null

    override fun onCreate() {
        super.onCreate()
        destroyed = false
        activeService = this
        notificationManager = getSystemService(NotificationManager::class.java)
        notificationManager?.createNotificationChannel(
            NotificationChannel(CHANNEL_ID, "媒体播放", NotificationManager.IMPORTANCE_LOW).apply {
                setShowBadge(false)
            },
        )
        session = MediaSession(this, "MiaoBili Web").apply {
            setCallback(object : MediaSession.Callback() {
                override fun onPlay() {
                    NativeTools.command("play")
                }

                override fun onPause() {
                    NativeTools.command("pause")
                }

                override fun onStop() {
                    NativeTools.command("stop")
                }

                override fun onSeekTo(pos: Long) {
                    NativeTools.command("seek", pos)
                }

                override fun onSkipToNext() {
                    NativeTools.command("next")
                }

                override fun onSkipToPrevious() {
                    NativeTools.command("prev")
                }
            })
            isActive = true
        }
    }

    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        when (intent?.action) {
            ACTION_CMD_PREV -> {
                NativeTools.command("prev")
                return START_NOT_STICKY
            }
            ACTION_CMD_PLAY -> {
                NativeTools.command("play")
                return START_NOT_STICKY
            }
            ACTION_CMD_PAUSE -> {
                NativeTools.command("pause")
                return START_NOT_STICKY
            }
            ACTION_CMD_NEXT -> {
                NativeTools.command("next")
                return START_NOT_STICKY
            }
        }

        val state = latestState
        val shouldDetach = pendingDetach || state == null || intent?.getBooleanExtra("attached", false) != true
        if (shouldDetach) {
            // Always satisfy Android 12+ startForegroundService() contract before stopping.
            if (startDispatched || !foregroundActive) {
                runCatching { startForeground(NOTIFICATION_ID, buildNotification()) }
                foregroundActive = true
            }
            startDispatched = false
            pendingDetach = false
            detachAndStop()
            return START_NOT_STICKY
        }

        applyStateSnapshot(state, promoteForeground = true)
        return START_NOT_STICKY
    }

    private fun detachAndStop() {
        currentAttached = false
        currentPlaying = false
        setNoisyListening(false)
        releaseWakeLock()
        if (foregroundActive) {
            foregroundActive = false
            runCatching { stopForeground(STOP_FOREGROUND_REMOVE) }
        }
        stopSelf()
    }

    private fun applyStateSnapshot(state: Map<String, Any?>, promoteForeground: Boolean) {
        if (destroyed) return
        currentAttached = true
        currentPlaying = state["playing"] == true
        currentBuffering = state["buffering"] == true
        currentTitle = (state["title"] as? String)?.trim().orEmpty().ifEmpty { "MiaoBili" }
        currentArtist = (state["artist"] as? String)?.trim().orEmpty().ifEmpty { "MiaoBili" }
        currentPositionMs = ((state["positionMs"] as? Number)?.toLong() ?: 0L).coerceAtLeast(0L)
        currentDurationMs = ((state["durationMs"] as? Number)?.toLong() ?: 0L).coerceAtLeast(0L)
        val rawRate = (state["playbackRate"] as? Number)?.toFloat() ?: 1f
        currentPlaybackRate = if (rawRate.isFinite()) rawRate.coerceIn(0.25f, 4.0f) else 1f
        currentCanPrev = state["canPrev"] == true
        currentCanNext = state["canNext"] == true

        val nextCoverUrl = (state["coverUrl"] as? String)?.trim().orEmpty()
        if (nextCoverUrl != currentCoverUrl) {
            currentCoverUrl = nextCoverUrl
            cachedCoverBitmap = null
            val gen = coverGeneration.incrementAndGet()
            if (isAllowedCoverUrl(nextCoverUrl)) {
                loadCoverAsync(nextCoverUrl, gen)
            }
        }

        applyMediaSessionMetadata()
        applyPlaybackState()

        if (currentPlaying) {
            acquireWakeLock()
            setNoisyListening(true)
        } else {
            setNoisyListening(false)
            releaseWakeLock()
        }

        val notification = buildNotification()
        if (promoteForeground || !foregroundActive || startDispatched) {
            startForeground(NOTIFICATION_ID, notification)
            foregroundActive = true
            startDispatched = false
        } else {
            notificationManager?.notify(NOTIFICATION_ID, notification)
        }
    }

    private fun applyMediaSessionMetadata() {
        val builder = MediaMetadata.Builder()
            .putString(MediaMetadata.METADATA_KEY_TITLE, currentTitle)
            .putString(MediaMetadata.METADATA_KEY_ARTIST, currentArtist)
            .putLong(MediaMetadata.METADATA_KEY_DURATION, currentDurationMs)
        cachedCoverBitmap?.let { bitmap ->
            builder.putBitmap(MediaMetadata.METADATA_KEY_ALBUM_ART, bitmap)
        }
        session.setMetadata(builder.build())
    }

    private fun applyPlaybackState() {
        var actions =
            PlaybackState.ACTION_PLAY or
                PlaybackState.ACTION_PAUSE or
                PlaybackState.ACTION_PLAY_PAUSE or
                PlaybackState.ACTION_STOP or
                PlaybackState.ACTION_SEEK_TO
        if (currentCanPrev) actions = actions or PlaybackState.ACTION_SKIP_TO_PREVIOUS
        if (currentCanNext) actions = actions or PlaybackState.ACTION_SKIP_TO_NEXT

        val stateCode = when {
            currentBuffering -> PlaybackState.STATE_BUFFERING
            currentPlaying -> PlaybackState.STATE_PLAYING
            else -> PlaybackState.STATE_PAUSED
        }
        val speed = if (currentPlaying && !currentBuffering) currentPlaybackRate else 0f
        session.setPlaybackState(
            PlaybackState.Builder()
                .setActions(actions)
                .setState(stateCode, currentPositionMs, speed)
                .build(),
        )
    }

    private fun serviceActionIntent(action: String, requestCode: Int): PendingIntent {
        val cmdIntent = Intent(this, WebPlaybackService::class.java).apply {
            this.action = action
        }
        return PendingIntent.getService(
            this,
            requestCode,
            cmdIntent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )
    }

    private fun buildNotification(): Notification {
        val launchIntent = Intent(this, MainActivity::class.java).apply {
            flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
        }
        val open = PendingIntent.getActivity(
            this,
            0,
            launchIntent,
            PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
        )

        val smallIcon = if (currentPlaying) {
            android.R.drawable.ic_media_play
        } else {
            android.R.drawable.ic_media_pause
        }

        val builder = Notification.Builder(this, CHANNEL_ID)
            .setSmallIcon(smallIcon)
            .setContentTitle(currentTitle)
            .setContentText(currentArtist)
            .setSubText(if (currentBuffering) "缓冲中" else null)
            .setContentIntent(open)
            .setVisibility(Notification.VISIBILITY_PUBLIC)
            .setOnlyAlertOnce(true)
            .setOngoing(currentPlaying)

        cachedCoverBitmap?.let { bitmap ->
            builder.setLargeIcon(bitmap)
        }

        val compactIndices = mutableListOf<Int>()
        var actionIndex = 0

        if (currentCanPrev) {
            builder.addAction(
                Notification.Action.Builder(
                    Icon.createWithResource(this, android.R.drawable.ic_media_previous),
                    "上一首",
                    serviceActionIntent(ACTION_CMD_PREV, 101),
                ).build(),
            )
            compactIndices.add(actionIndex++)
        }

        val toggleIcon = if (currentPlaying) {
            android.R.drawable.ic_media_pause
        } else {
            android.R.drawable.ic_media_play
        }
        val toggleLabel = if (currentPlaying) "暂停" else "播放"
        val toggleAction = if (currentPlaying) ACTION_CMD_PAUSE else ACTION_CMD_PLAY
        builder.addAction(
            Notification.Action.Builder(
                Icon.createWithResource(this, toggleIcon),
                toggleLabel,
                serviceActionIntent(toggleAction, if (currentPlaying) 102 else 103),
            ).build(),
        )
        compactIndices.add(actionIndex++)

        if (currentCanNext) {
            builder.addAction(
                Notification.Action.Builder(
                    Icon.createWithResource(this, android.R.drawable.ic_media_next),
                    "下一首",
                    serviceActionIntent(ACTION_CMD_NEXT, 104),
                ).build(),
            )
            compactIndices.add(actionIndex++)
        }

        builder.setStyle(
            Notification.MediaStyle()
                .setMediaSession(session.sessionToken)
                .setShowActionsInCompactView(*compactIndices.toIntArray()),
        )
        return builder.build()
    }

    private fun isAllowedCoverUrl(raw: String): Boolean {
        if (raw.isEmpty() || raw.length > 2048) return false
        val uri = runCatching { Uri.parse(raw) }.getOrNull() ?: return false
        val scheme = uri.scheme?.lowercase() ?: return false
        val host = uri.host?.lowercase() ?: return false
        if (scheme == "https") return host.isNotEmpty()
        if (scheme == "http") return host == "127.0.0.1" || host == "localhost"
        return false
    }

    private fun loadCoverAsync(urlString: String, generation: Long) {
        runCatching {
            coverExecutor.execute {
                if (destroyed || generation != coverGeneration.get()) return@execute
                val bitmap = fetchSquareCoverBitmap(urlString) ?: return@execute
                mainHandler.post {
                    if (destroyed || generation != coverGeneration.get() || !currentAttached) {
                        return@post
                    }
                    cachedCoverBitmap = bitmap
                    applyMediaSessionMetadata()
                    notificationManager?.notify(NOTIFICATION_ID, buildNotification())
                }
            }
        }
    }

    private fun fetchSquareCoverBitmap(urlString: String): Bitmap? {
        var connection: HttpURLConnection? = null
        return try {
            connection = (URL(urlString).openConnection() as HttpURLConnection).apply {
                connectTimeout = COVER_TIMEOUT_MS
                readTimeout = COVER_TIMEOUT_MS
                instanceFollowRedirects = false
                setRequestProperty("User-Agent", "MiaoBili/1.0")
            }
            if (connection.responseCode !in 200..299) return null
            if (connection.contentLength > MAX_COVER_BYTES) return null

            val bytes = connection.inputStream.use { input ->
                val out = ByteArrayOutputStream()
                val buf = ByteArray(8192)
                var total = 0
                while (true) {
                    val read = input.read(buf)
                    if (read < 0) break
                    total += read
                    if (total > MAX_COVER_BYTES) return null
                    out.write(buf, 0, read)
                }
                out.toByteArray()
            }
            if (bytes.isEmpty()) return null

            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            BitmapFactory.decodeByteArray(bytes, 0, bytes.size, bounds)
            val width = bounds.outWidth
            val height = bounds.outHeight
            if (width <= 0 || height <= 0) return null

            val minDim = minOf(width, height)
            var sampleSize = 1
            while (minDim / (sampleSize * 2) >= COVER_TARGET_PX) {
                sampleSize *= 2
            }

            val decodeOpts = BitmapFactory.Options().apply {
                inSampleSize = sampleSize
                inPreferredConfig = Bitmap.Config.ARGB_8888
            }
            val decoded = BitmapFactory.decodeByteArray(bytes, 0, bytes.size, decodeOpts) ?: return null
            val side = minOf(decoded.width, decoded.height)
            if (side <= 0) {
                decoded.recycle()
                return null
            }
            val cropX = (decoded.width - side) / 2
            val cropY = (decoded.height - side) / 2
            val cropped = Bitmap.createBitmap(decoded, cropX, cropY, side, side)
            if (cropped !== decoded) decoded.recycle()

            if (cropped.width == COVER_TARGET_PX && cropped.height == COVER_TARGET_PX) {
                if (cropped.config == Bitmap.Config.ARGB_8888) {
                    cropped
                } else {
                    val copied = cropped.copy(Bitmap.Config.ARGB_8888, false)
                    cropped.recycle()
                    copied
                }
            } else {
                val scaled = Bitmap.createScaledBitmap(cropped, COVER_TARGET_PX, COVER_TARGET_PX, true)
                if (scaled !== cropped) cropped.recycle()
                if (scaled.config == Bitmap.Config.ARGB_8888) {
                    scaled
                } else {
                    val copied = scaled.copy(Bitmap.Config.ARGB_8888, false)
                    scaled.recycle()
                    copied
                }
            }
        } catch (_: Throwable) {
            null
        } finally {
            connection?.disconnect()
        }
    }

    private fun acquireWakeLock() {
        if (wake == null) {
            wake = (getSystemService(POWER_SERVICE) as PowerManager)
                .newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "miaobb:web-playback")
                .apply {
                    setReferenceCounted(false)
                    acquire()
                }
        } else if (wake?.isHeld != true) {
            wake?.acquire()
        }
    }

    private fun releaseWakeLock() {
        wake?.let {
            if (it.isHeld) runCatching { it.release() }
        }
        wake = null
    }

    private fun setNoisyListening(listening: Boolean) {
        if (listening && !noisyRegistered) {
            val filter = IntentFilter(AudioManager.ACTION_AUDIO_BECOMING_NOISY)
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                registerReceiver(noisyReceiver, filter, Context.RECEIVER_NOT_EXPORTED)
            } else {
                @Suppress("DEPRECATION")
                registerReceiver(noisyReceiver, filter)
            }
            noisyRegistered = true
        } else if (!listening && noisyRegistered) {
            runCatching { unregisterReceiver(noisyReceiver) }
            noisyRegistered = false
        }
    }

    override fun onDestroy() {
        destroyed = true
        if (activeService === this) {
            activeService = null
        }
        foregroundActive = false
        startDispatched = false
        pendingDetach = false
        currentAttached = false
        currentPlaying = false
        coverGeneration.incrementAndGet()
        coverExecutor.shutdownNow()
        setNoisyListening(false)
        releaseWakeLock()
        cachedCoverBitmap = null
        session.isActive = false
        session.release()
        super.onDestroy()
    }

    override fun onTaskRemoved(rootIntent: Intent?) {
        stopSelf()
    }

    override fun onBind(intent: Intent?): IBinder? = null
}
