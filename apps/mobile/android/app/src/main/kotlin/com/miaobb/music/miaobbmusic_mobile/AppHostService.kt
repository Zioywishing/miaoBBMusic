package com.miaobb.music.miaobbmusic_mobile

import android.app.*
import android.content.*
import android.content.pm.ServiceInfo
import android.net.*
import android.os.*
import androidx.core.content.ContextCompat
import io.flutter.plugin.common.MethodChannel
import org.json.JSONObject

/** Owns a pooled NativeHost reference independently of the Flutter UI. */
@androidx.annotation.Keep
class AppHostService : Service() {
    companion object {
        const val RUNTIME_ACTIVITY = "com.miaobb.music.RUNTIME_ACTIVITY"
        var appExiting = false
        private var current: AppHostService? = null
        private val waiters = mutableListOf<MethodChannel.Result>()
        fun acquire(context: Context, config: String, result: MethodChannel.Result) {
            waiters.add(result)
            context.startForegroundService(Intent(context, AppHostService::class.java).putExtra("config", config))
        }
        fun uiClosed(context: Context) { context.startService(Intent(context, AppHostService::class.java).setAction("ui-closed")) }
    }
    private external fun nativeAcquire(config: String): Long
    private external fun nativeRelease(handle: Long)
    private external fun nativeConditions(handle: Long, json: String)
    private external fun nativeActive(handle: Long): Boolean
    private val thread = HandlerThread("source-host")
    private lateinit var work: Handler
    private val main = Handler(Looper.getMainLooper())
    @Volatile private var handle = 0L
    private var configuration: String? = null
    private var uiOpen = true
    private var active = false
    private var tasks = 0
    private var closed = false
    private var battery: Intent? = null
    private lateinit var network: ConnectivityManager
    private val callback = object : ConnectivityManager.NetworkCallback() {
        override fun onCapabilitiesChanged(network: Network, capabilities: NetworkCapabilities) { main.post { publishConditions() } }
        override fun onLost(network: Network) { main.post { publishConditions() } }
    }
    private val receiver = object : BroadcastReceiver() {
        override fun onReceive(context: Context, intent: Intent) {
            if (intent.action == Intent.ACTION_BATTERY_CHANGED) battery = intent
            if (intent.action == RUNTIME_ACTIVITY) {
                active = intent.getBooleanExtra("active", false); tasks = intent.getIntExtra("tasks", 0)
                notification(); checkIdle()
            }
            publishConditions()
        }
    }
    override fun onCreate() {
        super.onCreate(); current = this; appExiting = false
        System.loadLibrary("miaobb_native_host")
        thread.start(); work = Handler(thread.looper)
        network = getSystemService(CONNECTIVITY_SERVICE) as ConnectivityManager
        battery = registerReceiver(null, IntentFilter(Intent.ACTION_BATTERY_CHANGED))
        ContextCompat.registerReceiver(this, receiver, IntentFilter().apply {
            addAction(Intent.ACTION_BATTERY_CHANGED); addAction(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED)
            addAction(PowerManager.ACTION_DEVICE_IDLE_MODE_CHANGED); addAction(Intent.ACTION_SCREEN_ON); addAction(Intent.ACTION_SCREEN_OFF); addAction(RUNTIME_ACTIVITY)
        }, ContextCompat.RECEIVER_NOT_EXPORTED)
        network.registerDefaultNetworkCallback(callback)
        (getSystemService(NOTIFICATION_SERVICE) as NotificationManager).createNotificationChannel(NotificationChannel("app-host", "应用运行", NotificationManager.IMPORTANCE_LOW))
        notification()
    }
    private fun publishConditions() {
        if (closed) return
        val power = getSystemService(POWER_SERVICE) as PowerManager
        val capabilities = network.getNetworkCapabilities(network.activeNetwork)
        val charging = battery?.getIntExtra(BatteryManager.EXTRA_STATUS, -1).let { it == BatteryManager.BATTERY_STATUS_CHARGING || it == BatteryManager.BATTERY_STATUS_FULL }
        val value = JSONObject().put("charging", charging).put("unmetered", capabilities?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) == true)
            .put("connected", capabilities?.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED) == true)
            .put("idle", !power.isInteractive || power.isDeviceIdleMode).put("interactive", power.isInteractive).put("deviceIdleMode", power.isDeviceIdleMode)
            .put("powerSave", power.isPowerSaveMode).put("batteryLevel", battery?.getIntExtra(BatteryManager.EXTRA_LEVEL, -1)).put("backgroundAllowed", true)
        val owner = handle; if (owner != 0L) work.post { nativeConditions(owner, value.toString()) }
    }
    private fun notification() {
        val open = PendingIntent.getActivity(this, 84, Intent(this, MainActivity::class.java).addFlags(Intent.FLAG_ACTIVITY_SINGLE_TOP), PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        val notification = Notification.Builder(this, "app-host").setContentTitle("miaoBBMusic").setContentText(if (tasks > 0) "后台任务运行中" else "媒体服务已就绪")
            .setSmallIcon(android.R.drawable.ic_media_play).setContentIntent(open).setOnlyAlertOnce(true).setOngoing(true).build()
        if (Build.VERSION.SDK_INT >= 29) {
            val type = if (tasks > 0) { if (Build.VERSION.SDK_INT >= 35) ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PROCESSING else ServiceInfo.FOREGROUND_SERVICE_TYPE_DATA_SYNC } else ServiceInfo.FOREGROUND_SERVICE_TYPE_MEDIA_PLAYBACK
            startForeground(84, notification, type)
        } else startForeground(84, notification)
    }
    private fun checkIdle() {
        if (uiOpen || active || closed) return
        work.post {
            val busy = handle != 0L && nativeActive(handle)
            main.post { if (!uiOpen && !active && !busy && !closed) { MediaWorkerClient.close(); stopSelf() } }
        }
    }
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.action == "ui-closed") { uiOpen = false; checkIdle() }
        val config = intent?.getStringExtra("config")
        if (config != null) {
            uiOpen = true; val replies = waiters.toList(); waiters.clear()
            work.post {
                val acquired = if (configuration == config && handle != 0L) handle else nativeAcquire(config)
                if (acquired != 0L && acquired != handle) { val previous = handle; handle = acquired; configuration = config; if (previous != 0L) nativeRelease(previous) }
                main.post { publishConditions(); replies.forEach { if (acquired == 0L) it.error("NATIVE_HOST_RETAIN_FAILED", "无法保留应用运行环境", null) else it.success(true) } }
            }
        }
        return START_NOT_STICKY
    }
    override fun onBind(intent: Intent?): IBinder? = null
    override fun onTaskRemoved(rootIntent: Intent?) { uiOpen = false; checkIdle(); super.onTaskRemoved(rootIntent) }
    override fun onTimeout(startId: Int, fgsType: Int) { stopForeground(STOP_FOREGROUND_REMOVE); stopSelf() }
    override fun onDestroy() {
        closed = true; current = null
        network.unregisterNetworkCallback(callback); unregisterReceiver(receiver)
        work.post { val owner = handle; handle = 0; if (owner != 0L) nativeRelease(owner); thread.quitSafely() }
        stopForeground(STOP_FOREGROUND_REMOVE); super.onDestroy()
    }
}
