package com.miaobb.music.miaobbmusic_mobile

import android.content.*
import android.os.*
import android.view.Surface
import io.flutter.plugin.common.MethodChannel
import org.json.JSONObject

/** UI-process control client; frames remain on the native SurfaceView. */
object MediaWorkerClient {
    private var context: Context? = null
    private var surface: Surface? = null
    private var service: Messenger? = null
    private var bound = false
    private var sequence = 0
    private var restarting: MethodChannel.Result? = null
    private val pending = mutableMapOf<Int, MethodChannel.Result>()
    private val queued = mutableListOf<Message>()
    private val incoming = Messenger(Handler(Looper.getMainLooper()) { message ->
        val result = pending.remove(message.arg1)
        if (message.what == 2) {
            val response = JSONObject(message.data.getString("response") ?: "{}")
            if (response.has("error")) result?.error("NATIVE_SURFACE_FAILED", response.optString("error"), null)
            else result?.success(mapOf("attached" to true))
        }
        else result?.success(message.data.getString("response"))
        true
    })
    private val connection = object : ServiceConnection {
        override fun onServiceConnected(name: ComponentName?, binder: IBinder?) {
            service = Messenger(binder)
            if (surface != null && queued.none { it.what == 2 }) {
                deliver(Message.obtain(null, 2).apply { replyTo = incoming; data = Bundle().apply { putParcelable("surface", surface) } })
            }
            val messages = queued.toList(); queued.clear(); messages.forEach { deliver(it) }
        }
        override fun onServiceDisconnected(name: ComponentName?) {
            service = null
            pending.values.forEach { it.error("MEDIA_WORKER_DISCONNECTED", "媒体进程已断开", null) }; pending.clear()
            queued.clear()
            val completed = restarting; restarting = null
            if (completed != null) { if (bound) context?.unbindService(this); bound = false; completed.success(true) }
        }
        override fun onBindingDied(name: ComponentName?) {
            onServiceDisconnected(name)
            if (bound) context?.unbindService(this)
            bound = false
        }
    }
    fun attach(context: Context) { this.context = context.applicationContext }
    private fun bind() {
        if (bound) return
        val owner = requireNotNull(context)
        val intent = Intent(owner, MediaWorkerService::class.java)
        owner.startForegroundService(intent)
        bound = owner.bindService(intent, connection, Context.BIND_AUTO_CREATE)
        check(bound) { "MEDIA_WORKER_BIND_FAILED" }
    }
    private fun deliver(message: Message) {
        try { service?.send(message) ?: queued.add(message) }
        catch (error: Exception) {
            pending.remove(message.arg1)?.error("MEDIA_WORKER_SEND_FAILED", error.message, null)
            if (message.what == 4) { val result = restarting; restarting = null; result?.error("MEDIA_RESTART_FAILED", error.message, null) }
        }
    }
    private fun send(what: Int, data: Bundle, result: MethodChannel.Result?) {
        bind()
        val id = ++sequence
        if (result != null) pending[id] = result
        deliver(Message.obtain(null, what).apply { arg1 = id; replyTo = incoming; this.data = data })
    }
    fun attachSurface(value: Surface) {
        surface = value
        send(2, Bundle().apply { putParcelable("surface", value) }, null)
    }
    fun detachSurface(value: Surface) {
        if (surface !== value) return
        surface = null
        send(1, Bundle().apply { putString("request", "{\"method\":\"nativePlayer.surfaceDetached\",\"payload\":{}}") }, null)
    }
    fun restart(result: MethodChannel.Result) {
        if (restarting != null) { result.error("MEDIA_RESTART_IN_PROGRESS", "媒体环境正在重启", null); return }
        restarting = result
        try { send(4, Bundle(), null) } catch (error: Exception) { restarting = null; result.error("MEDIA_RESTART_FAILED", error.message, null) }
    }
    fun request(json: String, result: MethodChannel.Result) { send(1, Bundle().apply { putString("request", json) }, result) }
    private var lastMetadata: Pair<String?, String?>? = null
    fun metadata(title: String?, artist: String?) {
        if (lastMetadata == (title to artist)) return
        lastMetadata = title to artist
        send(3, Bundle().apply { putString("title", title); putString("artist", artist) }, null)
    }
    fun detachUi() {
        if (bound) context?.unbindService(connection)
        bound = false; service = null; surface = null
    }
    fun close() {
        pending.values.forEach { it.error("MEDIA_WORKER_CLOSED", "媒体会话已关闭", null) }; pending.clear(); queued.clear()
        if (bound) context?.unbindService(connection)
        bound = false; service = null; lastMetadata = null
        context?.stopService(Intent(context, MediaWorkerService::class.java))
        surface = null
    }
}
