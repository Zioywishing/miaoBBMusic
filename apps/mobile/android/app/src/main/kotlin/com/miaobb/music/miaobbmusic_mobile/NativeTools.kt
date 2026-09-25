package com.miaobb.music.miaobbmusic_mobile

import android.content.Context
import android.content.Intent
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
import java.io.File

object NativeTools {
    fun configure(context: Context, messenger: BinaryMessenger, foreground: Boolean) {
        MethodChannel(messenger, "miaobb/native-tools").setMethodCallHandler { call, result ->
            when (call.method) {
                "mediaExecutable" -> {
                    val executable = File(context.applicationInfo.nativeLibraryDir, "libmiaobb_ffmpeg.so")
                    if (executable.canExecute()) result.success(executable.absolutePath)
                    else result.error("MEDIA_TOOLCHAIN_MISSING", "Bundled media executable unavailable", null)
                }
                "scheduleSeparation" -> {
                    val enabled = call.arguments as? Boolean ?: false
                    result.success(SeparationJobService.schedule(context, enabled))
                }
                "startSeparationService" -> {
                    if (!foreground) result.error("FOREGROUND_REQUIRED", "Start processing from the app", null)
                    else {
                        val start = {
                            try {
                                context.startForegroundService(Intent(context, SeparationService::class.java))
                                result.success(true)
                            } catch (error: Exception) {
                                result.error("BACKGROUND_START_REJECTED", error.javaClass.simpleName, null)
                            }
                        }
                        if (context is MainActivity) context.withProcessingNotifications(start) else start()
                    }
                }
                else -> result.notImplemented()
            }
        }
    }
}
