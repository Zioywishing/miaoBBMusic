package com.miaobili.lim.imeprobe;

import android.app.Activity;
import android.app.Instrumentation;
import android.media.session.MediaController;
import android.media.session.MediaSessionManager;
import android.os.Bundle;

/** Control only a unique fixture session even if a real app uses the same session tag. */
public final class FixtureTransport extends Instrumentation {
    private static final String FIXTURE = "com.miaobili.lim.fixtures";
    private String operation;

    @Override public void onCreate(Bundle arguments) {
        super.onCreate(arguments);
        operation = arguments.getString("operation", "");
        start();
    }

    @Override public void onStart() {
        Bundle result = new Bundle();
        try {
            if (!"play".equals(operation) && !"pause".equals(operation)) {
                throw new IllegalArgumentException();
            }
            MediaSessionManager manager = getContext().getSystemService(MediaSessionManager.class);
            MediaController target = null;
            android.app.UiAutomation automation = getUiAutomation();
            automation.adoptShellPermissionIdentity("android.permission.MEDIA_CONTENT_CONTROL");
            try {
                for (MediaController controller : manager.getActiveSessions(null)) {
                    if (!FIXTURE.equals(controller.getPackageName())) continue;
                    if (target != null) throw new IllegalStateException("duplicate fixture");
                    target = controller;
                }
                if (target == null) throw new IllegalStateException("missing fixture");
                if ("pause".equals(operation)) target.getTransportControls().pause();
                else target.getTransportControls().play();
            } finally {
                automation.dropShellPermissionIdentity();
            }
            result.putString("stream", "LIM fixture " + operation + " dispatched\n");
            finish(Activity.RESULT_OK, result);
        } catch (Exception error) {
            result.putString("stream", "LIM fixture transport failed " + error.getClass().getSimpleName() + "\n");
            finish(Activity.RESULT_CANCELED, result);
        }
    }
}
