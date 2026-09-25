package com.miaobb.music.miaobbmusic_mobile

import android.os.Bundle
import android.view.WindowManager

/** Visible measurement host only; keeping it awake does not affect release. */
class ProbePlayerActivity : MainActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        window.addFlags(WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON)
    }
}
