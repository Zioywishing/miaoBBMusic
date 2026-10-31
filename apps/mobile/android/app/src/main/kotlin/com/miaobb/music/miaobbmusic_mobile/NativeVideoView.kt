package com.miaobb.music.miaobbmusic_mobile

import android.content.Context
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import io.flutter.plugin.common.StandardMessageCodec
import io.flutter.plugin.platform.PlatformView
import io.flutter.plugin.platform.PlatformViewFactory

/** SurfaceView stays in the OS compositor, including HDR and hardware images. */
class NativeVideoViewFactory : PlatformViewFactory(StandardMessageCodec.INSTANCE) {
    override fun create(context: Context, viewId: Int, args: Any?): PlatformView = NativeVideoView(context)
}
private class NativeVideoView(context: Context) : PlatformView, SurfaceHolder.Callback {
    private val surface = SurfaceView(context).apply {
        setZOrderOnTop(false)
        holder.addCallback(this@NativeVideoView)
    }
    override fun getView(): View = surface
    override fun surfaceCreated(holder: SurfaceHolder) { MediaWorkerClient.attachSurface(holder.surface) }
    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {}
    override fun surfaceDestroyed(holder: SurfaceHolder) { MediaWorkerClient.detachSurface(holder.surface) }
    override fun dispose() { surface.holder.removeCallback(this); MediaWorkerClient.detachSurface(surface.holder.surface) }
}
