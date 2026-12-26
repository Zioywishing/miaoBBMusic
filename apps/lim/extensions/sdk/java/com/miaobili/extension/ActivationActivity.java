package com.miaobili.extension;

import android.app.Activity;
import android.os.Bundle;

/**
 * Optional foreground handoff for devices which decline a cross-package bind
 * before the user first opens an installed plugin. No data is accepted, and
 * this activity has no authority to start audio or to grant a host session.
 */
public final class ActivationActivity extends Activity {
    @Override protected void onCreate(Bundle savedInstanceState) {
        super.onCreate(savedInstanceState);
        setResult(RESULT_OK);
        finish();
    }
}
