package com.miaobb.music.miaobbmusic_mobile
import android.app.*
import android.content.Intent
import android.media.MediaMetadata
import android.media.session.MediaSession
import android.media.session.PlaybackState
import android.os.IBinder
import android.os.PowerManager
/** OS media controls/priority only; decoding, processing and content time belong to Web. */
class WebPlaybackService: Service() {
    private lateinit var session: MediaSession
    private var wake: PowerManager.WakeLock? = null
    override fun onCreate() {
        super.onCreate()
        getSystemService(NotificationManager::class.java).createNotificationChannel(NotificationChannel("web-playback", "媒体播放", NotificationManager.IMPORTANCE_LOW))
        session = MediaSession(this, "miaoBBMusic Web").apply {
            setCallback(object: MediaSession.Callback() {
                override fun onPlay() { NativeTools.command("play") }
                override fun onPause() { NativeTools.command("pause") }
                override fun onStop() { NativeTools.command("stop") }
                override fun onSeekTo(pos: Long) { NativeTools.command("seek", pos) }
            }); isActive = true
        }
    }
    override fun onStartCommand(intent: Intent?, flags: Int, startId: Int): Int {
        if (intent?.getBooleanExtra("attached", false) != true) { stopSelf(); return START_NOT_STICKY }
        val playing=intent.getBooleanExtra("playing",false);val buffering=intent.getBooleanExtra("buffering",false)
        session.setMetadata(MediaMetadata.Builder().putString(MediaMetadata.METADATA_KEY_TITLE,intent.getStringExtra("title")).putString(MediaMetadata.METADATA_KEY_ARTIST,intent.getStringExtra("artist")).putLong(MediaMetadata.METADATA_KEY_DURATION,intent.getLongExtra("durationMs",0)).build())
        session.setPlaybackState(PlaybackState.Builder().setActions(PlaybackState.ACTION_PLAY or PlaybackState.ACTION_PAUSE or PlaybackState.ACTION_PLAY_PAUSE or PlaybackState.ACTION_STOP or PlaybackState.ACTION_SEEK_TO).setState(if(buffering)PlaybackState.STATE_BUFFERING else if(playing)PlaybackState.STATE_PLAYING else PlaybackState.STATE_PAUSED,intent.getLongExtra("positionMs",0),if(playing&&!buffering)1f else 0f).build())
        if(playing && wake==null){wake=(getSystemService(POWER_SERVICE) as PowerManager).newWakeLock(PowerManager.PARTIAL_WAKE_LOCK,"miaobb:web-playback").apply{acquire()}}
        if(!playing){wake?.release();wake=null}
        val open=PendingIntent.getActivity(this,0,Intent(this,MainActivity::class.java),PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT)
        startForeground(8301,Notification.Builder(this,"web-playback").setSmallIcon(android.R.drawable.ic_media_play).setContentTitle(intent.getStringExtra("title")?:"miaoBBMusic").setContentText(if(buffering)"缓冲中" else if(playing)"正在播放" else "已暂停").setContentIntent(open).setStyle(Notification.MediaStyle().setMediaSession(session.sessionToken)).setOngoing(playing).build())
        return START_NOT_STICKY
    }
    override fun onDestroy(){wake?.release();wake=null;session.release();super.onDestroy()}
    override fun onTaskRemoved(rootIntent:Intent?){stopSelf()}
    override fun onBind(intent:Intent?):IBinder?=null
}
