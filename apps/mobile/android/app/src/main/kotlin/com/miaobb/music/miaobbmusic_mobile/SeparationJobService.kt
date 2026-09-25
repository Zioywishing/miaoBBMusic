package com.miaobb.music.miaobbmusic_mobile

import android.app.job.JobInfo
import android.app.job.JobParameters
import android.app.job.JobScheduler
import android.app.job.JobService
import android.content.ComponentName
import android.content.Context
import android.os.Handler
import android.os.Looper

/** OS opportunity window, independent of any activity or foreground service. */
class SeparationJobService : JobService() {
    private var session: NativeSeparationSession? = null
    private var active: JobParameters? = null
    private val handler = Handler(Looper.getMainLooper())
    private val deadline = Runnable { finish(true) }
    override fun onStartJob(params: JobParameters): Boolean {
        active = params
        session = NativeSeparationSession(this) { success -> finish(!success) }
        session!!.start()
        handler.postDelayed(deadline, 8 * 60 * 1000L)
        return true
    }
    private fun finish(retry: Boolean) {
        val params = active ?: return
        active = null
        handler.removeCallbacks(deadline)
        session?.close(); session = null
        jobFinished(params, retry)
    }
    override fun onStopJob(params: JobParameters): Boolean {
        active = null
        handler.removeCallbacks(deadline)
        session?.close(); session = null
        return true
    }
    override fun onDestroy() {
        handler.removeCallbacks(deadline)
        session?.close(); session = null
        super.onDestroy()
    }
    companion object {
        const val JOB_ID = 8401
        fun schedule(context: Context, enabled: Boolean): Boolean {
            val scheduler = context.getSystemService(Context.JOB_SCHEDULER_SERVICE) as JobScheduler
            if (!enabled) { scheduler.cancel(JOB_ID); return true }
            if (scheduler.getPendingJob(JOB_ID) != null) return true
            return scheduler.schedule(JobInfo.Builder(JOB_ID, ComponentName(context, SeparationJobService::class.java))
                .setPeriodic(15 * 60 * 1000L).setPersisted(true)
                .setRequiredNetworkType(JobInfo.NETWORK_TYPE_ANY).build()) == JobScheduler.RESULT_SUCCESS
        }
    }
}
