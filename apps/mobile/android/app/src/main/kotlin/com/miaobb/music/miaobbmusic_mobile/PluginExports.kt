package com.miaobb.music.miaobbmusic_mobile
import android.app.Activity
import android.content.Intent
import android.os.Handler
import android.os.Looper
import io.flutter.plugin.common.MethodChannel
import java.io.File
/** Standard file export UI; plugin business names never enter the shell. */
object PluginExports {
    private const val REQUEST = 8511
    private var pending: Pair<File, MethodChannel.Result>? = null
    fun pick(activity: Activity, path: String, name: String, result: MethodChannel.Result) {
        if (pending != null) { result.error("EXPORT_ALREADY_OPEN", "已有文件导出窗口", null); return }
        val file = File(path)
        if (!file.isFile) { result.error("EXPORT_SOURCE_MISSING", "待导出文件不存在", null); return }
        pending = file to result
        try { activity.startActivityForResult(Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE); type = "application/octet-stream"; putExtra(Intent.EXTRA_TITLE, name)
        }, REQUEST) } catch (error: Exception) { pending = null; result.error("EXPORT_PICKER_FAILED", error.message, null) }
    }
    fun onActivityResult(activity: Activity, request: Int, code: Int, data: Intent?): Boolean {
        if (request != REQUEST) return false
        val (file, result) = pending ?: return true; pending = null
        val uri = data?.data
        if (code != Activity.RESULT_OK || uri == null) { result.success(mapOf("exported" to false)); return true }
        val context = activity.applicationContext
        Thread {
            try {
                file.inputStream().use { input -> context.contentResolver.openOutputStream(uri, "wt").use { output -> requireNotNull(output) { "无法写入目标文件" }; input.copyTo(output, 64 * 1024) } }
                Handler(Looper.getMainLooper()).post { result.success(mapOf("exported" to true, "uri" to uri.toString())) }
            } catch (error: Exception) { Handler(Looper.getMainLooper()).post { result.error("EXPORT_WRITE_FAILED", error.message, null) } }
        }.start()
        return true
    }
}
