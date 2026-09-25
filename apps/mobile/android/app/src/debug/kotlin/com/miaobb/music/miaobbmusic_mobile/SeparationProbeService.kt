package com.miaobb.music.miaobbmusic_mobile

import android.app.Activity
import android.app.ActivityManager
import android.app.Notification
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.Service
import android.content.Intent
import android.content.pm.ServiceInfo
import android.os.Build
import android.os.Bundle
import android.os.IBinder
import android.os.PowerManager
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import org.json.JSONObject

/** Debug entry: starts a real durable native job, then closes all UI activities. */
class SeparationProbeActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (!intent.getBooleanExtra("close_ui_only", false)) {
            startForegroundService(Intent(this, SeparationProbeService::class.java))
        }
        // Remove only this isolated probe package's tasks; leave the foreground
        // service alive with no Flutter/WebView activity in the task stack.
        (getSystemService(ACTIVITY_SERVICE) as ActivityManager).appTasks.forEach { it.finishAndRemoveTask() }
    }
}

/** M0 background-host test; never included in release and never reads a player. */
class SeparationProbeService : Service() {
    private val running = AtomicBoolean(false)
    @Volatile private var process: Process? = null
    private var wakeLock: PowerManager.WakeLock? = null
    override fun onBind(intent: Intent?): IBinder? = null
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (!running.compareAndSet(false, true)) return START_NOT_STICKY
        val notifications = getSystemService(NOTIFICATION_SERVICE) as NotificationManager
        notifications.createNotificationChannel(NotificationChannel("probe-worker", "Separation background test", NotificationManager.IMPORTANCE_LOW))
        val notification = Notification.Builder(this, "probe-worker").setContentTitle("miaoBBMusic 人声分离后台测试")
            .setSmallIcon(android.R.drawable.ic_media_play).build()
        if (Build.VERSION.SDK_INT >= 29) {
            val type = if (Build.VERSION.SDK_INT >= 35) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING else ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC
            startForeground(82, notification, type)
        } else startForeground(82, notification)
        wakeLock = (getSystemService(POWER_SERVICE) as PowerManager).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK, "miaobb:separation-probe").also { it.acquire(600_000) }
        Thread {
            val started = System.currentTimeMillis()
            val directory = File(filesDir, "probe-job-$started")
            val status = File(filesDir, "probe-job-status.json")
            try {
                val native = applicationInfo.nativeLibraryDir
                val builder = ProcessBuilder(File(native, "libmiaobb_worker_probe.so").absolutePath,
                    File(filesDir, "probe-input.wav").absolutePath, File(filesDir, "UVR_MDXNET_KARA.onnx").absolutePath,
                    File(native, "libmiaobb_ffmpeg.so").absolutePath, directory.absolutePath)
                builder.environment()["LD_LIBRARY_PATH"] = native
                builder.redirectOutput(File(filesDir, "probe-job-output.json"))
                builder.redirectError(File(filesDir, "probe-job-error.log"))
                val child = builder.start()
                process = child
                status.writeText(JSONObject().put("state", "running").put("startedAt", started).put("directory", directory.absolutePath).toString())
                val exitCode = child.waitFor()
                status.writeText(JSONObject().put("state", if (exitCode == 0) "completed" else "failed")
                    .put("exitCode", exitCode).put("elapsedMs", System.currentTimeMillis() - started)
                    .put("directory", directory.absolutePath).toString())
            } catch (error: Exception) {
                status.writeText(JSONObject().put("state", "failed").put("error", error.toString()).toString())
            } finally {
                running.set(false)
                if (wakeLock?.isHeld == true) wakeLock?.release()
                stopSelf()
            }
        }.start()
        return START_NOT_STICKY
    }
    override fun onDestroy() {
        process?.destroy()
        if (wakeLock?.isHeld == true) wakeLock?.release()
        stopForeground(STOP_FOREGROUND_REMOVE)
        super.onDestroy()
    }
}
