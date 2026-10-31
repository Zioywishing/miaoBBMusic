package com.miaobb.music.miaobbmusic_mobile

import android.content.Context
import android.content.Intent
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel

object NativeTools {
    fun configure(context: Context, messenger: BinaryMessenger, foreground: Boolean) {
        val channel = MethodChannel(messenger, "miaobb/native-tools")
        if (foreground) {
            AppHostService.appExiting = false
            context.startForegroundService(Intent(context, AppHostService::class.java))
        }
        channel.setMethodCallHandler { call, result ->
            when (call.method) {
                "restartMediaRuntime" -> MediaWorkerClient.restart(result)
                "retainNativeHost" -> AppHostService.acquire(context, call.arguments as String, result)
                "requestMediaNotifications" -> {
                    if (context is MainActivity) context.withMediaNotifications { result.success(true) } else result.success(true)
                }
                "nativePlayerCommand" -> {
                    val request = call.arguments as? String ?: "{}"
                    val method = org.json.JSONObject(request).optString("method")
                    if (context is MainActivity && (method == "nativePlayer.open" || method == "nativePlayer.play")) context.withMediaNotifications { MediaWorkerClient.request(request, result) }
                    else MediaWorkerClient.request(request, result)
                }
                "nativePlayerMetadata" -> {
                    val data = call.arguments as? Map<*, *>
                    MediaWorkerClient.metadata(data?.get("title") as? String, data?.get("artist") as? String)
                    result.success(true)
                }
                "exportPluginFile" -> {
                    val data = call.arguments as? Map<*, *>
                    if (foreground && context is MainActivity && data != null) PluginExports.pick(context, data["path"] as String, data["suggestedName"] as? String ?: "export.dat", result)
                    else result.error("FOREGROUND_REQUIRED", "从应用内导出文件", null)
                }
                "finishPluginImport" -> { PluginImports.finish(context, call.arguments as String); result.success(true) }
                "pickPluginImport" -> {
                    if (foreground && context is MainActivity) PluginImports.pick(context, result)
                    else result.error("FOREGROUND_REQUIRED", "从应用内导入插件", null)
                }
                "setPlayerFullscreen" -> {
                    if (foreground && context is MainActivity && call.arguments is Boolean) {
                        context.setPlayerFullscreen(call.arguments as Boolean)
                        result.success(true)
                    } else result.error("FOREGROUND_REQUIRED", "Fullscreen requires the player activity", null)
                }
                "updatePlaybackState" -> {
                    if (!foreground) {
                        result.error("FOREGROUND_REQUIRED", "Playback belongs to the player engine", null)
                        return@setMethodCallHandler
                    }
                    val state = call.arguments as? Map<*, *>
                    if (state == null) { result.error("INVALID_PLAYBACK_STATE", "Missing playback state", null); return@setMethodCallHandler }
                    if (AppHostService.appExiting) { result.success(false); return@setMethodCallHandler }
                    // Metadata is display information. The native session is the sole
                    // playback authority and is never overwritten from a WebView poll.
                    if (state["attached"] == true) MediaWorkerClient.metadata(state["title"] as? String, state["artist"] as? String)
                    result.success(true)
                }
                "backgroundApp" -> {
                    if (foreground && context is MainActivity) result.success(context.moveTaskToBack(true))
                    else result.error("FOREGROUND_REQUIRED", "No foreground activity", null)
                }
                else -> result.notImplemented()
            }
        }
    }
}
