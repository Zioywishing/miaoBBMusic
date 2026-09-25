package com.miaobb.music.miaobbmusic_mobile
import android.content.Context
import android.content.ContextWrapper
import android.os.BatteryManager
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.net.ConnectivityManager
import android.net.NetworkCapabilities
import io.flutter.FlutterInjector
import io.flutter.embedding.engine.FlutterEngine
import io.flutter.embedding.engine.dart.DartExecutor
import io.flutter.plugin.common.MethodChannel

/** One platform-owned Native permit, shared by foreground and scheduled execution. */
class NativeSeparationSession(context: Context, private val onFinished: (Boolean) -> Unit) : ContextWrapper(context) {
    private var engine: FlutterEngine? = null
    private var channel: MethodChannel? = null
    private var nativeOwner = 0L
    private var stopped = false
    private external fun nativeStart(handle: Long): Boolean
    private external fun nativeRelease(handle: Long)
    private external fun nativeConditions(handle: Long, flags: Int)
    private val conditionHandler = Handler(Looper.getMainLooper())
    private val conditionUpdate = object : Runnable {
        override fun run() {
            if (stopped || nativeOwner == 0L) return
            val charging = (getSystemService(BATTERY_SERVICE) as BatteryManager).isCharging
            val connectivity = getSystemService(CONNECTIVITY_SERVICE) as ConnectivityManager
            val caps = connectivity.getNetworkCapabilities(connectivity.activeNetwork)
            val unmetered = caps?.hasCapability(NetworkCapabilities.NET_CAPABILITY_NOT_METERED) == true &&
                caps.hasCapability(NetworkCapabilities.NET_CAPABILITY_VALIDATED)
            // Scheduling idle means the user is not interacting; not a request to enter Doze.
            val idle = !(getSystemService(POWER_SERVICE) as PowerManager).isInteractive
            nativeConditions(nativeOwner, (if (charging) 1 else 0) or (if (unmetered) 2 else 0) or (if (idle) 4 else 0))
            conditionHandler.postDelayed(this, 1000L)
        }
    }

    fun start() {
        if (stopped) return
        activeSessions.add(this)
        try {
            System.loadLibrary("miaobb_native_host")
            val loader = FlutterInjector.instance().flutterLoader()
            loader.startInitialization(applicationContext)
            loader.ensureInitializationComplete(applicationContext, null)
            val background = FlutterEngine(this)
            engine = background
            NativeTools.configure(this, background.dartExecutor.binaryMessenger, false)
            channel = MethodChannel(background.dartExecutor.binaryMessenger, "miaobb/separation-service").also { bridge ->
                bridge.setMethodCallHandler { call, result ->
                    when (call.method) {
                        "adoptNativeOwner" -> {
                            val handle = (call.arguments as? Number)?.toLong() ?: 0L
                            if (handle == 0L) { result.success(false); onFinished(false) }
                            else if (stopped || nativeOwner != 0L) { nativeRelease(handle); result.success(false) }
                            else {
                                nativeOwner = handle
                                conditionUpdate.run()
                                val started = nativeStart(handle)
                                if (!started) { nativeRelease(handle); nativeOwner = 0; onFinished(false) }
                                result.success(started)
                            }
                        }
                        "idle", "failed" -> { result.success(null); onFinished(call.method == "idle") }
                        else -> result.notImplemented()
                    }
                }
            }
            background.dartExecutor.executeDartEntrypoint(DartExecutor.DartEntrypoint(loader.findAppBundlePath(), "separationBackgroundMain"))
        } catch (error: Exception) {
            android.util.Log.e("MiaoSeparation", "Background host initialization failed", error)
            onFinished(false)
        }
    }
    fun close() {
        if (stopped) return
        stopped = true
        activeSessions.remove(this)
        conditionHandler.removeCallbacks(conditionUpdate)
        // Revoke the Native permit synchronously before relying on Dart teardown.
        if (nativeOwner != 0L) { nativeRelease(nativeOwner); nativeOwner = 0L }
        val background = engine
        engine = null
        channel?.invokeMethod("stop", null, object : MethodChannel.Result {
            override fun success(result: Any?) { background?.destroy() }
            override fun error(code: String, message: String?, details: Any?) { background?.destroy() }
            override fun notImplemented() { background?.destroy() }
        }) ?: background?.destroy()
    }
    companion object {
        // All Service and MethodChannel lifecycle callbacks run on the main looper.
        private val activeSessions = mutableSetOf<NativeSeparationSession>()
        fun stopAll(context: Context) {
            check(Looper.myLooper() == Looper.getMainLooper())
            // An explicit notification stop also cancels future OS opportunities.
            // A later user request can start the foreground owner again.
            SeparationJobService.schedule(context, false)
            for (session in activeSessions.toList()) {
                session.close()
                session.onFinished(true)
            }
        }
    }

}
