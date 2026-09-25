package com.miaobb.music.miaobbmusic_mobile

import android.app.Activity
import android.content.Intent
import android.media.projection.MediaProjectionManager
import android.os.Bundle

/** Debug-only output measurement. Never requests a microphone source. */
class OutputCaptureActivity : Activity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        if (intent.getBooleanExtra("stop", false)) {
            stopService(Intent(this, OutputCaptureService::class.java))
            finish()
            return
        }
        val manager = getSystemService(MEDIA_PROJECTION_SERVICE) as MediaProjectionManager
        @Suppress("DEPRECATION")
        startActivityForResult(manager.createScreenCaptureIntent(), 81)
    }

    @Deprecated("Required for platform capture result")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == 81 && resultCode == RESULT_OK && data != null) {
            startForegroundService(Intent(this, OutputCaptureService::class.java)
                .putExtra("resultCode", resultCode).putExtra("data", data))
        }
        finish()
    }
}
