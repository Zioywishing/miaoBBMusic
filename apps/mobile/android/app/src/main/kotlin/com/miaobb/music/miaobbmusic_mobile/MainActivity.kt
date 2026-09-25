package com.miaobb.music.miaobbmusic_mobile

import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine

open class MainActivity : FlutterActivity() {
    private val notificationWaiters = mutableListOf<() -> Unit>()
    /** Ask on the first explicit processing action; denial must not prompt on every task. */
    fun withProcessingNotifications(ready: () -> Unit) {
        if (notificationWaiters.isNotEmpty()) { notificationWaiters.add(ready); return }
        if (android.os.Build.VERSION.SDK_INT < 33 ||
            checkSelfPermission(android.Manifest.permission.POST_NOTIFICATIONS) == android.content.pm.PackageManager.PERMISSION_GRANTED) { ready(); return }
        val preferences = getSharedPreferences("processing-notifications", MODE_PRIVATE)
        if (preferences.getBoolean("requested", false)) { ready(); return }
        preferences.edit().putBoolean("requested", true).apply()
        notificationWaiters.add(ready)
        requestPermissions(arrayOf(android.Manifest.permission.POST_NOTIFICATIONS), 8402)
    }

    override fun onRequestPermissionsResult(requestCode: Int, permissions: Array<out String>, grantResults: IntArray) {
        super.onRequestPermissionsResult(requestCode, permissions, grantResults)
        if (requestCode == 8402) {
            val waiters = notificationWaiters.toList()
            notificationWaiters.clear()
            // FGS execution is allowed even if notifications were denied. The app still exposes task controls.
            waiters.forEach { it() }
        }
    }

    override fun configureFlutterEngine(flutterEngine: FlutterEngine) {
        super.configureFlutterEngine(flutterEngine)
        NativeTools.configure(this, flutterEngine.dartExecutor.binaryMessenger, true)
    }
}
