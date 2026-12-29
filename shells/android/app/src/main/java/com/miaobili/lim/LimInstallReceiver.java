package com.miaobili.lim;

import android.content.BroadcastReceiver;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInstaller;
import android.os.Build;

/**
 * Non-exported explicit receiver for PackageInstaller.Session commit callbacks (API 26–35).
 */
public final class LimInstallReceiver extends BroadcastReceiver {
    @Override
    @SuppressWarnings("deprecation")
    public void onReceive(Context context, Intent intent) {
        if (intent == null) return;
        long requestId = intent.getLongExtra(LimUpdater.EXTRA_REQUEST_ID, 0L);
        int status = intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE);
        Intent confirm = Build.VERSION.SDK_INT >= 33
                ? intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent.class)
                : intent.getParcelableExtra(Intent.EXTRA_INTENT);
        LimUpdater.onInstallCallback(context.getApplicationContext(), requestId, status, confirm);
    }
}
