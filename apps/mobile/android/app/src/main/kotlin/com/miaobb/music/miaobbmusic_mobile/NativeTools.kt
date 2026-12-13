package com.miaobb.music.miaobbmusic_mobile

import android.content.Context
import android.content.Intent
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel

object NativeTools {
    private val mainHandler = Handler(Looper.getMainLooper())
    private var channel: MethodChannel? = null

    fun command(command: String, position: Long? = null) {
        val dispatch = Runnable {
            channel?.invokeMethod(
                "playbackCommand",
                mapOf("command" to command, "positionMs" to position),
            )
        }
        if (Looper.myLooper() == Looper.getMainLooper()) {
            dispatch.run()
        } else {
            mainHandler.post(dispatch)
        }
    }

    fun configure(context: Context, messenger: BinaryMessenger, foreground: Boolean) {
        channel = MethodChannel(messenger, "miaobb/native-tools")
        channel!!.setMethodCallHandler { call, result ->
            when (call.method) {
                "pickPluginImport" ->
                    if (context is MainActivity) PluginImports.pick(context, result)
                    else result.error("FOREGROUND_REQUIRED", "从应用内导入", null)
                "finishPluginImport" -> {
                    PluginImports.finish(context, call.arguments as String)
                    result.success(true)
                }
                "exportPluginFile" -> {
                    val data = call.arguments as Map<*, *>
                    if (context is MainActivity) {
                        PluginExports.pick(
                            context,
                            data["path"] as String,
                            data["suggestedName"] as? String ?: "export.dat",
                            result,
                        )
                    } else {
                        result.error("FOREGROUND_REQUIRED", "从应用内导出", null)
                    }
                }
                "setPlayerFullscreen" -> {
                    if (context is MainActivity) context.applyImmersiveMode()
                    result.success(true)
                }
                "updatePlaybackState" -> {
                    val data = call.arguments as Map<*, *>
                    if (context is MainActivity) {
                        if (data["playing"] == true) {
                            context.window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                        } else {
                            context.window.clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
                        }
                    }
                    if (data["attached"] != true) {
                        context.stopService(Intent(context, WebPlaybackService::class.java))
                        result.success(true)
                    } else {
                        val update = Intent(context, WebPlaybackService::class.java)
                        for ((key, value) in data) {
                            val name = key as? String ?: continue
                            when (value) {
                                is Boolean -> update.putExtra(name, value)
                                is String -> update.putExtra(name, value)
                                is Float -> update.putExtra(name, value)
                                is Double -> update.putExtra(name, value.toFloat())
                                is Number -> update.putExtra(name, value.toLong())
                            }
                        }
                        val start = {
                            context.startForegroundService(update)
                            result.success(true)
                        }
                        if (context is MainActivity) context.withMediaNotifications(start) else start()
                    }
                }
                "backgroundApp" -> {
                    result.success((context as? MainActivity)?.moveTaskToBack(true) ?: false)
                }
                else -> result.notImplemented()
            }
        }
    }
}
