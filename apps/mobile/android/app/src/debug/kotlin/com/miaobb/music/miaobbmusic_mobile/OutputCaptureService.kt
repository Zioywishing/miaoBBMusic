package com.miaobb.music.miaobbmusic_mobile

import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioPlaybackCaptureConfiguration
import android.media.AudioRecord
import android.media.AudioManager
import android.media.AudioTimestamp
import org.json.JSONArray
import org.json.JSONObject
import android.media.projection.MediaProjection
import android.media.projection.MediaProjectionManager
import android.os.Handler
import android.os.IBinder
import android.os.Looper
import android.os.Process
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean

/** Debug-only capture restricted to this app UID; unrelated apps and mic excluded. */
class OutputCaptureService : Service() {
    private val running = AtomicBoolean(false)
    private var projection: MediaProjection? = null
    private var recorder: AudioRecord? = null
    private var worker: Thread? = null
    private var previousCapturePolicy: Int? = null

    override fun onBind(intent: Intent?): IBinder? = null
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (running.get()) return START_NOT_STICKY
        val manager = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
        manager.createNotificationChannel(NotificationChannel("probe-capture", "Playback test capture", NotificationManager.IMPORTANCE_LOW))
        startForeground(81, Notification.Builder(this, "probe-capture").setContentTitle("miaoBBMusic playback output test")
            .setSmallIcon(android.R.drawable.ic_media_play).build())
        @Suppress("DEPRECATION")
        val data: Intent = intent?.getParcelableExtra("data") ?: run { stopSelf(); return START_NOT_STICKY }
        val projections = getSystemService(MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        val active = projections.getMediaProjection(intent.getIntExtra("resultCode", 0), data)
            ?: run { stopSelf(); return START_NOT_STICKY }
        projection = active
        // Chromium versions can set an app-wide SYSTEM-only policy on WebView
        // initialization. This debug probe temporarily permits its own output
        // capture after that initialization; restore the policy when stopped.
        val audioManager = getSystemService(AUDIO_SERVICE) as AudioManager
        previousCapturePolicy = audioManager.allowedCapturePolicy
        audioManager.setAllowedCapturePolicy(AudioAttributes.ALLOW_CAPTURE_BY_ALL)
        active.registerCallback(object : MediaProjection.Callback() {
            override fun onStop() { running.set(false); stopSelf() }
        }, Handler(Looper.getMainLooper()))
        val configuration = AudioPlaybackCaptureConfiguration.Builder(active)
            .addMatchingUsage(AudioAttributes.USAGE_MEDIA).addMatchingUid(Process.myUid()).build()
        val format = AudioFormat.Builder().setEncoding(AudioFormat.ENCODING_PCM_16BIT)
            .setSampleRate(48000).setChannelMask(AudioFormat.CHANNEL_IN_MONO).build()
        val size = maxOf(8192, AudioRecord.getMinBufferSize(48000, AudioFormat.CHANNEL_IN_MONO, AudioFormat.ENCODING_PCM_16BIT) * 4)
        @Suppress("MissingPermission")
        val audio = AudioRecord.Builder().setAudioFormat(format).setBufferSizeInBytes(size)
            .setAudioPlaybackCaptureConfig(configuration).build()
        recorder = audio
        running.set(true)
        worker = Thread {
            val timestamps = JSONArray()
            val timestamp = AudioTimestamp()
            var framesRead = 0L
            try {
                File(filesDir, "probe-output-error.txt").delete()
                File(filesDir, "probe-output.s16").outputStream().use { output ->
                    val bytes = ByteArray(4096)
                    audio.startRecording()
                    while (running.get()) {
                        val count = audio.read(bytes, 0, bytes.size, AudioRecord.READ_BLOCKING)
                        if (count < 0) error("AudioRecord error $count")
                        if (count > 0) {
                            output.write(bytes, 0, count)
                            framesRead += count / 2
                            if (audio.getTimestamp(timestamp, AudioTimestamp.TIMEBASE_MONOTONIC) == AudioRecord.SUCCESS) {
                                timestamps.put(JSONObject().put("framePosition", timestamp.framePosition)
                                    .put("nanoTime", timestamp.nanoTime).put("framesRead", framesRead)
                                    .put("wallOffsetMs", System.currentTimeMillis() - System.nanoTime() / 1e6))
                            }
                        }
                    }
                }
            } catch (error: Exception) {
                File(filesDir, "probe-output-error.txt").writeText(error.toString())
            } finally {
                File(filesDir, "probe-output-timing.json").writeText(JSONObject()
                    .put("sampleRate", 48000).put("timestamps", timestamps).toString())
                running.set(false)
            }
        }.also { it.start() }
        return START_NOT_STICKY
    }

    override fun onDestroy() {
        running.set(false)
        try { recorder?.stop() } catch (_: IllegalStateException) {}
        worker?.join(1500)
        recorder?.release()
        projection?.stop()
        previousCapturePolicy?.let {
            (getSystemService(AUDIO_SERVICE) as AudioManager).setAllowedCapturePolicy(it)
        }
        stopForeground(STOP_FOREGROUND_REMOVE)
        super.onDestroy()
    }
}
