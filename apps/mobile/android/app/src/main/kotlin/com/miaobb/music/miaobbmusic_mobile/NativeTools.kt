package com.miaobb.music.miaobbmusic_mobile
import android.content.Context
import android.content.Intent
import io.flutter.plugin.common.BinaryMessenger
import io.flutter.plugin.common.MethodChannel
object NativeTools {
    private var channel: MethodChannel? = null
    fun command(command:String,position:Long?=null){channel?.invokeMethod("playbackCommand",mapOf("command" to command,"positionMs" to position))}
    fun configure(context:Context,messenger:BinaryMessenger,foreground:Boolean){
        channel=MethodChannel(messenger,"miaobb/native-tools")
        channel!!.setMethodCallHandler{call,result->when(call.method){
            "pickPluginImport"->if(context is MainActivity)PluginImports.pick(context,result) else result.error("FOREGROUND_REQUIRED","从应用内导入",null)
            "finishPluginImport"->{PluginImports.finish(context,call.arguments as String);result.success(true)}
            "exportPluginFile"->{val data=call.arguments as Map<*,*>;if(context is MainActivity)PluginExports.pick(context,data["path"] as String,data["suggestedName"] as? String?:"export.dat",result) else result.error("FOREGROUND_REQUIRED","从应用内导出",null)}
            "setPlayerFullscreen"->{if(context is MainActivity)context.setPlayerFullscreen(call.arguments==true);result.success(true)}
            "updatePlaybackState"->{val data=call.arguments as Map<*,*>;if(context is MainActivity){if(data["playing"]==true)context.window.addFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)else context.window.clearFlags(android.view.WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)};if(data["attached"]!=true){context.stopService(Intent(context,WebPlaybackService::class.java));result.success(true)}else{val update=Intent(context,WebPlaybackService::class.java);for((key,value)in data){when(value){is Boolean->update.putExtra(key as String,value);is String->update.putExtra(key as String,value);is Number->update.putExtra(key as String,value.toLong())}};val start={context.startForegroundService(update);result.success(true)};if(context is MainActivity)context.withMediaNotifications(start)else start()}}
            "backgroundApp"->{result.success((context as? MainActivity)?.moveTaskToBack(true)?:false)}
            else->result.notImplemented()
        }}
    }
}
