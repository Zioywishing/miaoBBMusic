package com.miaobb.music.miaobbmusic_mobile

import android.app.Activity
import android.content.Intent
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.MethodChannel
import java.io.File
import java.util.UUID

/** Imports app data; never requests APK installation. */
object PluginImports {
    private const val REQUEST = 8510
    private var pending: MethodChannel.Result? = null
    fun finish(context: android.content.Context, path: String) {
        val file = File(path); val root = File(context.filesDir, "plugin-imports")
        if (file.parentFile?.canonicalPath == root.canonicalPath) file.delete()
    }
    fun pick(activity: Activity, result: MethodChannel.Result) {
        if (pending != null) { result.error("IMPORT_ALREADY_OPEN", "已有插件文件选择器", null); return }
        pending = result
        try {
            activity.startActivityForResult(Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
                addCategory(Intent.CATEGORY_OPENABLE); type = "*/*"
            }, REQUEST)
        } catch (error: Exception) {
            pending = null; result.error("IMPORT_PICKER_FAILED", error.message, null)
        }
    }
    fun onActivityResult(activity: Activity, request: Int, code: Int, data: Intent?): Boolean {
        if (request != REQUEST) return false
        val result = pending ?: return true
        pending = null
        val uri = data?.data
        if (code != Activity.RESULT_OK || uri == null) { result.success(null); return true }
        val context = activity.applicationContext
        Thread {
            var destination: File? = null
            try {
                val directory = File(context.filesDir, "plugin-imports").apply { mkdirs() }
                val file = File(directory, "${UUID.randomUUID()}.mbplugin")
                destination = file
                context.contentResolver.openInputStream(uri).use { input ->
                    requireNotNull(input) { "无法读取插件文件" }
                    file.outputStream().use { output -> input.copyTo(output, 64 * 1024) }
                }
                Handler(Looper.getMainLooper()).post { result.success(file.absolutePath) }
            } catch (error: Exception) {
                destination?.delete()
                Handler(Looper.getMainLooper()).post { result.error("IMPORT_READ_FAILED", error.message, null) }
            }
        }.start()
        return true
    }
}
