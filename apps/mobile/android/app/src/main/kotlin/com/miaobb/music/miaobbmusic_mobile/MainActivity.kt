package com.miaobb.music.miaobbmusic_mobile

import io.flutter.embedding.android.FlutterActivity
import io.flutter.embedding.engine.FlutterEngine
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

open class MainActivity : FlutterActivity() {
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: android.content.Intent?) {
        if (!PluginImports.onActivityResult(this, requestCode, resultCode, data) && !PluginExports.onActivityResult(this, requestCode, resultCode, data)) super.onActivityResult(requestCode, resultCode, data)
    }
    private var playerFullscreen = false

    fun setPlayerFullscreen(enabled: Boolean) {
        playerFullscreen = enabled
        applyPlayerFullscreen()
    }

    private fun applyPlayerFullscreen() {
        val controller = WindowCompat.getInsetsController(window, window.decorView)
        if (playerFullscreen) {
            controller.systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.hide(WindowInsetsCompat.Type.systemBars())
        } else {
            controller.show(WindowInsetsCompat.Type.systemBars())
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus && playerFullscreen) applyPlayerFullscreen()
    }

    private val notificationWaiters = mutableListOf<() -> Unit>()
    /** Ask on the first explicit playback action; denial must not prompt on every task. */
    fun withMediaNotifications(ready: () -> Unit) {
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
        MediaWorkerClient.attach(this)
        flutterEngine.platformViewsController.registry.registerViewFactory("miaobb/native-video", NativeVideoViewFactory())
        NativeTools.configure(this, flutterEngine.dartExecutor.binaryMessenger, true)
    }

    override fun cleanUpFlutterEngine(flutterEngine: FlutterEngine) {
        if (isFinishing) {
            MediaWorkerClient.detachUi()
            AppHostService.uiClosed(this)
        }
        super.cleanUpFlutterEngine(flutterEngine)
    }
}
