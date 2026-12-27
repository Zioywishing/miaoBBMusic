package com.miaobili.lim;

import android.app.Activity;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.res.Configuration;
import android.graphics.Insets;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.util.Log;
import android.view.DisplayCutout;
import android.view.KeyEvent;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

import androidx.annotation.OptIn;
import androidx.media3.common.util.UnstableApi;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;

@OptIn(markerClass = UnstableApi.class)
public final class MainActivity extends Activity {
    // Read-only, on-demand test inspection. No production native entry point.
    private static native String nativeFixtureSnapshot();

    private boolean fixturePackage() {
        String name = getPackageName();
        return "com.miaobili.lim.fixtures".equals(name)
                || "com.miaobili.lim.mbxlab.fixtures".equals(name);
    }

    @Override
    public void dump(String prefix, java.io.FileDescriptor fd, java.io.PrintWriter output, String[] args) {
        if (fixturePackage() && lim != null
                && args != null && java.util.Arrays.asList(args).contains("lim-fixture-tree")) {
            output.println("LIM_FIXTURE " + nativeFixtureSnapshot());
            return;
        }
        super.dump(prefix, fd, output, args);
    }

    private final LimDocuments documents = new LimDocuments(this);

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        if (extensions != null && extensions.onActivityResult(code, result, data)) return;
        if (!documents.onActivityResult(code, result, data)) {
            super.onActivityResult(code, result, data);
        }
    }
    private LimExtensions extensions;
    private boolean traceExtensions;
    private LimPlayer player;
    private LimView lim;
    private OnBackInvokedCallback backCallback;
    private boolean keyboardVisible, playerFullscreen;
    private final Runnable restoreBars = this::immersive;

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        Window window = getWindow();
        FrameLayout root = new FrameLayout(this);
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false);
            window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING);
        }
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams attributes = window.getAttributes();
            attributes.layoutInDisplayCutoutMode = Build.VERSION.SDK_INT >= 30
                    ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                    : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            window.setAttributes(attributes);
        }
        // Keep the canvas and video edge-to-edge. Only the keyboard changes
        // the viewport. LIM positions controls inside the separate safe area.
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            int left = 0, top = 0, right = 0, bottom = 0, ime;
            if (Build.VERSION.SDK_INT >= 30) {
                Insets cutout = insets.getInsetsIgnoringVisibility(WindowInsets.Type.displayCutout());
                Insets gestures = insets.getInsetsIgnoringVisibility(WindowInsets.Type.mandatorySystemGestures());
                left = Math.max(cutout.left, gestures.left);
                // In immersive mode the status-bar swipe strip remains
                // reserved for gestures even on displays with no cutout.
                top = cutout.top;
                right = Math.max(cutout.right, gestures.right);
                bottom = Math.max(cutout.bottom, gestures.bottom);
                ime = insets.getInsets(WindowInsets.Type.ime()).bottom;
            } else {
                int visible = insets.getSystemWindowInsetBottom();
                ime = visible > insets.getStableInsetBottom() ? visible : 0;
                if (Build.VERSION.SDK_INT >= 28 && insets.getDisplayCutout() != null) {
                    DisplayCutout cutout = insets.getDisplayCutout();
                    left = cutout.getSafeInsetLeft();
                    top = cutout.getSafeInsetTop();
                    right = cutout.getSafeInsetRight();
                    bottom = cutout.getSafeInsetBottom();
                }
                if (Build.VERSION.SDK_INT >= 29) {
                    Insets gestures = insets.getMandatorySystemGestureInsets();
                    left = Math.max(left, gestures.left);
                    right = Math.max(right, gestures.right);
                    bottom = Math.max(bottom, gestures.bottom);
                }
            }
            // Resizing the root for the keyboard would detach both TextureViews
            // and discard the GPU snapshot underneath the search field.
            lim.viewportInsets(left, top, right, bottom, ime);
            if (keyboardVisible != (ime > 0)) {
                keyboardVisible = ime > 0;
                lim.removeCallbacks(restoreBars);
                // Android prevents changing bar visibility just after IME dismissal.
                if (!keyboardVisible) {
                    lim.onKeyboardHidden();
                    lim.postDelayed(restoreBars, 1100);
                }
            }
            return insets;
        });
        FrameLayout container = new FrameLayout(this);
        root.addView(container);
        player = new LimPlayer(this, container);
        extensions = new LimExtensions(this, player);
        traceExtensions = (getApplicationInfo().flags & android.content.pm.ApplicationInfo.FLAG_DEBUGGABLE) != 0
                && new File(getFilesDir(), "trace-extensions").isFile();
        lim = new LimView(this);
        root.addView(lim);
        setContentView(root);
        // Own initial focus so the first hardware D-pad event reaches the app.
        // The platform editor takes focus only after its field is activated.
        lim.requestFocus();
        immersive();
        lim.start();
    }

    // The extension API is scoped to audio controls. No generic Host RPC
    // or player credentials cross the Android package boundary.
    private String extensionCommand(String method, String payload) {
        String reply = extensions.command(method, payload);
        // Debug opt-in. Never log script, parameters, identifiers, audio or task results.
        if (traceExtensions && !"panel".equals(method) && !"controller".equals(method)) {
            try {
                org.json.JSONArray items = new org.json.JSONObject(reply).optJSONArray("items");
                boolean active = false;
                for (int i = 0; items != null && i < items.length(); ++i) {
                    org.json.JSONObject item = items.getJSONObject(i);
                    if (!item.optBoolean("enabled")) continue;
                    active = true;
                    android.util.Log.i("MiaoBiliExt", method + " connected=" + item.optBoolean("connected")
                            + " running=" + item.optBoolean("running") + " " + item.optJSONObject("stats"));
                }
                if (!active && !"state".equals(method)) android.util.Log.i("MiaoBiliExt", method + " inactive");
            } catch (org.json.JSONException ignored) {
                android.util.Log.w("MiaoBiliExt", "Missing counters");
            }
        }
        return reply;
    }

    void extensionsChanged() {
        if (lim != null) lim.extensionsChanged();
    }

    // Called by the Rust Media3 adapter during nativeCreate.
    LimPlayer getLimPlayer() {
        return player;
    }

    // Check the Rust feature against the installed variant before opening any store.
    private String dataDirectory(boolean fixtures) {
        if (fixtures ? !fixturePackage() : !"com.miaobili.lim".equals(getPackageName()))
            throw new IllegalStateException("Native build variant mismatch");
        File directory = new File(getFilesDir(), fixtures ? "fixtures" : "native");
        if (fixtures) {
            File media = new File(directory, "fixture-media.mp4");
            File apk = new File(getApplicationInfo().sourceDir);
            if (media.length() == 0 || media.lastModified() < apk.lastModified()) {
                try (InputStream source = getAssets().open(media.getName())) {
                    Files.createDirectories(directory.toPath());
                    File pending = new File(directory, "fixture-media.tmp");
                    Files.copy(source, pending.toPath(), StandardCopyOption.REPLACE_EXISTING);
                    Files.move(pending.toPath(), media.toPath(), StandardCopyOption.ATOMIC_MOVE,
                            StandardCopyOption.REPLACE_EXISTING);
                } catch (IOException error) {
                    throw new IllegalStateException("Cannot prepare fixture media", error);
                }
            }
        }
        return directory.getAbsolutePath();
    }

    // Called synchronously by Rust on this activity's looper.
    private String readClipboard() {
        if (!hasWindowFocus()) return null;
        ClipData clip = getSystemService(ClipboardManager.class).getPrimaryClip();
        if (clip == null || clip.getItemCount() == 0) return null;
        CharSequence text = clip.getItemAt(0).getText();
        return text == null ? null : text.toString();
    }

    private void copyText(String text) {
        getSystemService(ClipboardManager.class).setPrimaryClip(ClipData.newPlainText("MiaoBili", text));
    }

    private void openUrl(String url) {
        Uri target = Uri.parse(url);
        String host = target.getHost();
        // Reject any authority that Android interpreted differently from Rust.
        if (!"https".equals(target.getScheme()) || host == null
                || !host.equals(target.getEncodedAuthority())
                || !(host.equals("bilibili.com") || host.endsWith(".bilibili.com")
                    || host.equals("b23.tv") || host.equals("www.b23.tv"))) {
            throw new IllegalArgumentException("Unsupported link");
        }
        startActivity(new Intent(Intent.ACTION_VIEW, target).addCategory(Intent.CATEGORY_BROWSABLE));
    }

    void positionVideo(int x, int y, int width, int height) {
        player.setRect(x, y, width, height);
    }

    void playerFullscreen(boolean fullscreen) {
        if (playerFullscreen == fullscreen) return;
        playerFullscreen = fullscreen;
        // Respect rotation lock and portrait video. Rotate the same activity,
        // including reverse landscape, without recreating the decoder.
        setRequestedOrientation(fullscreen ? ActivityInfo.SCREEN_ORIENTATION_FULL_USER
                : ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
        immersive();
    }

    void showFailure(IllegalStateException failure) {
        Log.e("MiaoBiliLIM", "Native UI failed", failure);
        setCanBack(false);
        new AlertDialog.Builder(this)
                .setMessage("无法加载 MiaoBili 界面。")
                .setPositiveButton("重试", (dialog, which) -> recreate())
                .setNegativeButton("退出", (dialog, which) -> finish())
                .setOnCancelListener(dialog -> finish())
                .show();
    }

    private void immersive() {
        Window window = getWindow();
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                controller.setSystemBarsBehavior(
                        WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                controller.hide(WindowInsets.Type.systemBars());
            }
        } else {
            window.getDecorView().setSystemUiVisibility(
                    View.SYSTEM_UI_FLAG_LAYOUT_STABLE | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (focused) immersive();
    }

    @Override
    public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        immersive();
        lim.requestApplyInsets();
        lim.configure();
    }

    // On Android 13+, let the system own root-level predictive back.
    void setCanBack(boolean enabled) {
        if (Build.VERSION.SDK_INT < 33 || enabled == (backCallback != null)) return;
        if (enabled) {
            backCallback = this::onBackPressed;
            getOnBackInvokedDispatcher().registerOnBackInvokedCallback(
                    OnBackInvokedDispatcher.PRIORITY_DEFAULT, backCallback);
        } else {
            getOnBackInvokedDispatcher().unregisterOnBackInvokedCallback(backCallback);
            backCallback = null;
        }
    }

    @Override
    public void onBackPressed() {
        if (!lim.key(KeyEvent.KEYCODE_BACK, 0) && !moveTaskToBack(true)) super.onBackPressed();
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent event) {
        // Let Activity track BACK until key-up, including cancellation.
        if (code != KeyEvent.KEYCODE_BACK && lim.key(code, event.getMetaState())) return true;
        return super.onKeyDown(code, event);
    }

    @Override
    protected void onResume() {
        super.onResume();
        immersive();
        player.onResume();
        lim.resume();
        extensions.onResume();
    }

    @Override
    protected void onPause() {
        lim.removeCallbacks(restoreBars);
        player.onPause();
        lim.pause();
        super.onPause();
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (extensions != null && level != TRIM_MEMORY_UI_HIDDEN) {
            extensions.deviceChanged();
            extensionsChanged();
        }
        if (lim != null && level > 0) lim.imageMemory(level);
    }

    @Override
    public void onLowMemory() {
        super.onLowMemory();
        if (lim != null) lim.imageMemory(TRIM_MEMORY_RUNNING_CRITICAL);
    }

    @Override
    protected void onStop() {
        if (lim != null) lim.imageMemory(TRIM_MEMORY_UI_HIDDEN);
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        setCanBack(false);
        documents.close();
        extensions.close();
        lim.close();
        player.release();
        super.onDestroy();
    }
}
