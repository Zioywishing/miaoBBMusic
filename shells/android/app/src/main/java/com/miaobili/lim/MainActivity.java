package com.miaobili.lim;

import android.animation.ValueAnimator;
import android.app.Activity;
import android.app.ActivityManager;
import android.app.AlertDialog;
import android.content.ClipData;
import android.content.ClipboardManager;
import android.content.ComponentCallbacks2;
import android.content.Intent;
import android.content.pm.ActivityInfo;
import android.content.pm.ApplicationInfo;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.res.Configuration;
import android.graphics.Color;
import android.graphics.Insets;
import android.graphics.Region;
import android.hardware.SensorManager;
import android.net.Uri;
import android.os.Build;
import android.os.Bundle;
import android.os.Handler;
import android.os.Looper;
import android.os.SystemClock;
import android.provider.Settings;
import android.util.Log;
import android.view.Display;
import android.view.DisplayCutout;
import android.view.KeyEvent;
import android.view.OrientationEventListener;
import android.view.Surface;
import android.view.View;
import android.view.Window;
import android.view.WindowInsets;
import android.view.WindowInsetsAnimation;
import android.view.WindowInsetsController;
import android.view.WindowManager;
import android.widget.FrameLayout;
import android.window.OnBackInvokedCallback;
import android.window.OnBackInvokedDispatcher;

import androidx.annotation.NonNull;
import androidx.annotation.OptIn;
import androidx.media3.common.util.UnstableApi;

import java.io.File;
import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.StandardCopyOption;
import java.util.List;
import java.util.concurrent.atomic.AtomicBoolean;
import java.util.concurrent.atomic.AtomicLong;

@OptIn(markerClass = UnstableApi.class)
public final class MainActivity extends Activity {
    private static final int IMAGE_NORMAL = 0;
    private static final int IMAGE_REDUCED = 1;
    private static final int IMAGE_BACKGROUND = 2;
    private static final int IMAGE_CRITICAL = 3;

    private static final int OVERRIDE_NONE = 0;
    private static final int OVERRIDE_FORCE_FULLSCREEN = 1;
    private static final int OVERRIDE_FORCE_INLINE = 2;
    private static final int BUCKET_UNKNOWN = 0;
    private static final int BUCKET_PORTRAIT = 1;
    private static final int BUCKET_LANDSCAPE = 2;
    private static final long ORIENTATION_DEBOUNCE_MS = 300L;

    private final LimDocuments documents = new LimDocuments(this);
    private final LimUpdater updater = new LimUpdater(this);
    private final Handler mainHandler = new Handler(Looper.getMainLooper());
    private final Runnable restoreBars = this::applySystemBars;

    private FrameLayout root;
    private LimGlView glView;
    private FrameLayout editorOverlay;
    private VsyncClock vsyncClock;
    private LimPlayer player;
    private LimExtensions extensions;
    private HostCommandDispatcher dispatcher;
    private NetworkMonitor networkMonitor;
    private OrientationEventListener orientationListener;

    private OnBackInvokedCallback backCallback;
    private boolean keyboardVisible;
    private boolean imeAnimating;
    private boolean playerFullscreen;
    private boolean inStage;
    private boolean autoRotateFullscreen;
    private boolean portraitVideo;
    private boolean screenLocked;
    private boolean lightStatusBar;
    private boolean lightNavBar;
    private int manualOverride = OVERRIDE_NONE;
    private int pendingAutoFullscreen = -1;
    private int pendingOrientationBucket = BUCKET_UNKNOWN;
    private int stableOrientationBucket = BUCKET_UNKNOWN;
    private boolean keepScreenOnWanted;
    private boolean traceFrames;
    private volatile boolean paused;
    private volatile boolean closed;

    private final Runnable commitOrientationBucket = () -> {
        if (paused || closed) return;
        int bucket = pendingOrientationBucket;
        if (bucket == BUCKET_UNKNOWN || bucket == stableOrientationBucket) return;
        stableOrientationBucket = bucket;
        onStableOrientationChanged(bucket == BUCKET_LANDSCAPE);
    };

    private final Runnable recheckMemory = () -> {
        if (!paused && !closed) reportImageMemory(0);
    };

    // Coalesced worker wakeup and scheduled async timer wakeup.
    private final AtomicBoolean workerWakePending = new AtomicBoolean(false);
    private final Runnable workerWakeRunnable = () -> {
        workerWakePending.set(false);
        if (!closed && glView != null) {
            glView.enqueueAsyncTick();
        }
    };

    private final AtomicLong desiredWakeupDelayMs = new AtomicLong(-1L);
    private final AtomicBoolean wakeupReschedulePosted = new AtomicBoolean(false);
    private final Runnable wakeupTick = () -> {
        if (!closed && glView != null) {
            glView.enqueueAsyncTick();
        }
    };
    private final Runnable applyWakeupSchedule = () -> {
        wakeupReschedulePosted.set(false);
        mainHandler.removeCallbacks(wakeupTick);
        long delay = desiredWakeupDelayMs.get();
        if (!closed && delay >= 0L) {
            boolean backgroundAudio = (glView != null && glView.isPlaying())
                    || (player != null && player.isActive());
            if (!paused || backgroundAudio) {
                mainHandler.postDelayed(wakeupTick, delay);
            }
        }
    };

    // Window-local high-refresh hint with debounce (never overrides display mode policy).
    private volatile boolean highRefresh;
    private final AtomicLong lastMotionUptimeMs = new AtomicLong(0L);
    private final Runnable enableHighRefresh = this::preferHighRefreshOnUi;
    private final Runnable clearRefresh = new Runnable() {
        @Override
        public void run() {
            mainHandler.removeCallbacks(this);
            if (!highRefresh) return;
            long left = lastMotionUptimeMs.get() + 750L - SystemClock.uptimeMillis();
            if (!paused && !closed && left > 0L) {
                mainHandler.postDelayed(this, left);
                return;
            }
            highRefresh = false;
            setRefreshHint(0f, 0);
        }
    };

    @SuppressWarnings("deprecation")
    private static long readVersionCode(PackageInfo info) {
        return Build.VERSION.SDK_INT >= 28 ? info.getLongVersionCode() : info.versionCode;
    }

    private boolean fixturePackage() {
        String name = getPackageName();
        return "com.miaobili.lim.fixtures".equals(name)
                || "com.miaobili.lim.mbxlab.fixtures".equals(name);
    }

    @Override
    public void dump(String prefix, java.io.FileDescriptor fd, java.io.PrintWriter output, String[] args) {
        if (fixturePackage() && glView != null
                && args != null && java.util.Arrays.asList(args).contains("lim-fixture-tree")) {
            output.println("LIM_FIXTURE " + glView.captureFixtureSnapshot());
            return;
        }
        super.dump(prefix, fd, output, args);
    }

    @Override
    protected void onActivityResult(int code, int result, Intent data) {
        if (extensions != null && extensions.onActivityResult(code, result, data)) return;
        if (!documents.onActivityResult(code, result, data)) {
            super.onActivityResult(code, result, data);
        }
    }

    @Override
    protected void onCreate(Bundle state) {
        super.onCreate(state);
        Window window = getWindow();
        if (Build.VERSION.SDK_INT >= 30) {
            window.setDecorFitsSystemWindows(false);
        }
        window.addFlags(WindowManager.LayoutParams.FLAG_DRAWS_SYSTEM_BAR_BACKGROUNDS);
        window.setStatusBarColor(Color.TRANSPARENT);
        window.setNavigationBarColor(Color.TRANSPARENT);
        if (Build.VERSION.SDK_INT >= 29) {
            window.setStatusBarContrastEnforced(false);
            window.setNavigationBarContrastEnforced(false);
        }
        boolean initDark = (getResources().getConfiguration().uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        lightStatusBar = !initDark;
        lightNavBar = !initDark;
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_NOTHING);
        if (Build.VERSION.SDK_INT >= 28) {
            WindowManager.LayoutParams attributes = window.getAttributes();
            attributes.layoutInDisplayCutoutMode = Build.VERSION.SDK_INT >= 30
                    ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                    : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            window.setAttributes(attributes);
        }
        initOrientationListener();

        boolean debuggable = (getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) != 0;
        traceFrames = debuggable && new File(getFilesDir(), "trace-frames").isFile();
        boolean traceExtensions = debuggable && new File(getFilesDir(), "trace-extensions").isFile();

        boolean fixtures = fixturePackage();
        String dataDir;
        try {
            dataDir = prepareDataDirectory(fixtures);
        } catch (IllegalStateException failure) {
            showFailure(failure);
            return;
        }

        root = new FrameLayout(this);
        root.setBackground(null);

        editorOverlay = new FrameLayout(this) {
            @Override
            public boolean gatherTransparentRegion(Region region) {
                if (region != null && getChildCount() > 0) {
                    // LimEditText moves via setTranslationX/Y during search flight
                    // and IME animations without triggering per-frame layout passes.
                    // Clear SurfaceView's transparentRegionHint while an editor is
                    // mounted so SurfaceFlinger never clips the translated editor
                    // against a stale initial bounding rect.
                    region.setEmpty();
                    return true;
                }
                return super.gatherTransparentRegion(region);
            }
        };
        editorOverlay.setBackground(null);
        editorOverlay.setClipChildren(false);

        vsyncClock = new VsyncClock(() -> {
            LimGlView view = glView;
            if (view != null && !closed) {
                view.requestRender();
            }
        });

        player = new LimPlayer(this, new LimPlayer.SnapshotListener() {
            @Override
            public void onPlayerSnapshot(long epoch, long basePosMs, long baseElapsedMs, long durationMs,
                                         float speed, int flags, int errorCode, int videoW, int videoH,
                                         String streamInfoJson) {
                if (glView != null && !closed) {
                    glView.sendMediaSnapshot(epoch, basePosMs, baseElapsedMs, durationMs,
                            speed, flags, errorCode, videoW, videoH, streamInfoJson);
                }
            }

            @Override
            public void onVideoSizeChanged(int width, int height) {
                if (glView != null && !closed) {
                    glView.setVideoSize(width, height);
                }
            }

            @Override
            public void onVideoColorMatrix(float[] matrix20OrNull) {
                if (glView != null && !closed) {
                    glView.sendVideoColorMatrix(matrix20OrNull);
                }
            }

            @Override
            public void onVideoFrameCleared() {
                if (glView != null && !closed) {
                    glView.clearVideoFrame();
                }
            }
        });

        extensions = new LimExtensions(this, player);
        dispatcher = new HostCommandDispatcher(this, editorOverlay, player, extensions, documents, updater);

        LimHostBridge bridge = new LimHostBridge() {
            @Override
            public void wakeFromWorker() {
                if (closed) return;
                if (workerWakePending.compareAndSet(false, true)) {
                    mainHandler.post(workerWakeRunnable);
                }
            }

            @Override
            public void postCommands(String commandsJson, byte[][] blobs) {
                if (closed || commandsJson == null || commandsJson.isEmpty()) return;
                mainHandler.post(() -> {
                    if (!closed && dispatcher != null) {
                        dispatcher.dispatch(commandsJson, blobs);
                    }
                });
            }
        };

        LimGlView.HostCallbacks glCallbacks = new LimGlView.HostCallbacks() {
            @Override
            public void onFlushEditor() {
                if (dispatcher != null) dispatcher.flushEditor();
            }

            @Override
            public void onRequestHighRefresh() {
                requestHighRefresh();
            }

            @Override
            public void onScheduleWakeup(long delayMs) {
                scheduleWakeup(delayMs);
            }

            @Override
            public void onVideoSurfaceReady(Surface surface, int surfaceGen) {
                mainHandler.post(() -> {
                    if (!closed && player != null) {
                        player.attachVideoSurface(surface, surfaceGen);
                    }
                });
            }

            @Override
            public void onNativeFailure(IllegalStateException failure) {
                mainHandler.post(() -> {
                    if (!closed) {
                        showFailure(failure);
                    }
                });
            }
        };

        String appVersionName = "";
        long appVersionCode = 0L;
        try {
            PackageInfo pkgInfo = getPackageManager().getPackageInfo(getPackageName(), 0);
            if (pkgInfo.versionName != null) appVersionName = pkgInfo.versionName;
            appVersionCode = readVersionCode(pkgInfo);
        } catch (PackageManager.NameNotFoundException ignored) {
        }

        glView = new LimGlView(this, dataDir, fixtures, traceFrames,
                getPackageName(), appVersionName, appVersionCode, debuggable,
                bridge, vsyncClock, glCallbacks);
        dispatcher.attachGlView(glView);
        extensions.attachGlView(glView, traceExtensions);
        if (!fixtures) {
            networkMonitor = new NetworkMonitor(this, (available, unmetered, initial) -> {
                if (!closed && glView != null) {
                    glView.sendNetworkChanged(available, unmetered, initial);
                }
            });
            networkMonitor.start();
        }
        pushSettingsAndRefreshRate();

        // Keep canvas edge-to-edge; report logical dp safe area and IME occlusion to Rust.
        root.setOnApplyWindowInsetsListener((view, insets) -> {
            applyWindowInsets(insets, false);
            return insets;
        });
        if (Build.VERSION.SDK_INT >= 30) {
            root.setWindowInsetsAnimationCallback(new WindowInsetsAnimation.Callback(
                    WindowInsetsAnimation.Callback.DISPATCH_MODE_CONTINUE_ON_SUBTREE) {
                @Override
                public void onPrepare(@NonNull WindowInsetsAnimation animation) {
                    if ((animation.getTypeMask() & WindowInsets.Type.ime()) != 0) {
                        imeAnimating = true;
                    }
                }

                @NonNull
                @Override
                public WindowInsets onProgress(
                        @NonNull WindowInsets insets,
                        @NonNull List<WindowInsetsAnimation> runningAnimations) {
                    applyWindowInsets(insets, true);
                    return insets;
                }

                @Override
                public void onEnd(@NonNull WindowInsetsAnimation animation) {
                    if ((animation.getTypeMask() & WindowInsets.Type.ime()) != 0) {
                        imeAnimating = false;
                        if (!closed && root != null) {
                            WindowInsets current = root.getRootWindowInsets();
                            if (current != null) {
                                applyWindowInsets(current, false);
                            }
                        }
                        if (!keyboardVisible && !paused && !closed) {
                            applySystemBars();
                        }
                    }
                }
            });
        }

        // Root FrameLayout has strictly two children:
        // Child 0: LimGlView (GLSurfaceView, default Z = -2, PixelFormat.OPAQUE)
        // Child 1: Transparent editorOverlay (Z = 0, hosts only active LimEditText)
        root.addView(glView, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));
        root.addView(editorOverlay, new FrameLayout.LayoutParams(
                FrameLayout.LayoutParams.MATCH_PARENT, FrameLayout.LayoutParams.MATCH_PARENT));
        setContentView(root);

        // Own initial focus so the first hardware D-pad event reaches the app.
        glView.requestFocus();
        applySystemBars();
        root.requestApplyInsets();
    }

    @SuppressWarnings("deprecation")
    private void applyWindowInsets(WindowInsets insets, boolean fromAnimation) {
        if (closed || glView == null || dispatcher == null) return;
        int left = 0, top = 0, right = 0, bottom = 0, ime;
        int gestLeft = 0, gestTop = 0, gestRight = 0, gestBottom = 0;
        if (Build.VERSION.SDK_INT >= 30) {
            Insets cutout = insets.getInsetsIgnoringVisibility(WindowInsets.Type.displayCutout());
            Insets status = insets.getInsetsIgnoringVisibility(WindowInsets.Type.statusBars());
            Insets nav = insets.getInsetsIgnoringVisibility(WindowInsets.Type.navigationBars());
            Insets mandatory = insets.getInsetsIgnoringVisibility(WindowInsets.Type.mandatorySystemGestures());
            Insets sysGest = insets.getInsetsIgnoringVisibility(WindowInsets.Type.systemGestures());
            if (playerFullscreen) {
                left = Math.max(cutout.left, mandatory.left);
                top = cutout.top;
                right = Math.max(cutout.right, mandatory.right);
                bottom = Math.max(cutout.bottom, mandatory.bottom);
            } else {
                left = Math.max(cutout.left, Math.max(nav.left, mandatory.left));
                top = Math.max(cutout.top, status.top);
                right = Math.max(cutout.right, Math.max(nav.right, mandatory.right));
                bottom = Math.max(cutout.bottom, Math.max(nav.bottom, mandatory.bottom));
            }
            gestTop = Math.max(status.top, Math.max(sysGest.top, mandatory.top));
            gestRight = Math.max(sysGest.right, mandatory.right);
            gestBottom = Math.max(nav.bottom, Math.max(sysGest.bottom, mandatory.bottom));
            gestLeft = Math.max(sysGest.left, mandatory.left);
            ime = insets.getInsets(WindowInsets.Type.ime()).bottom;
        } else {
            int visible = insets.getSystemWindowInsetBottom();
            int stableBottom = insets.getStableInsetBottom();
            ime = visible > stableBottom ? visible : 0;
            int stableTop = insets.getStableInsetTop();
            int stableLeft = insets.getStableInsetLeft();
            int stableRight = insets.getStableInsetRight();
            if (Build.VERSION.SDK_INT >= 28 && insets.getDisplayCutout() != null) {
                DisplayCutout cutout = insets.getDisplayCutout();
                left = cutout.getSafeInsetLeft();
                top = cutout.getSafeInsetTop();
                right = cutout.getSafeInsetRight();
                bottom = cutout.getSafeInsetBottom();
            }
            if (!playerFullscreen) {
                left = Math.max(left, stableLeft);
                top = Math.max(top, stableTop);
                right = Math.max(right, stableRight);
                bottom = Math.max(bottom, stableBottom);
            }
            gestTop = stableTop;
            gestBottom = stableBottom;
            if (Build.VERSION.SDK_INT >= 29) {
                Insets mandatory = insets.getMandatorySystemGestureInsets();
                Insets sysGest = insets.getSystemGestureInsets();
                left = Math.max(left, mandatory.left);
                right = Math.max(right, mandatory.right);
                bottom = Math.max(bottom, mandatory.bottom);
                gestTop = Math.max(gestTop, Math.max(sysGest.top, mandatory.top));
                gestRight = Math.max(sysGest.right, mandatory.right);
                gestBottom = Math.max(gestBottom, Math.max(sysGest.bottom, mandatory.bottom));
                gestLeft = Math.max(sysGest.left, mandatory.left);
            }
        }
        float dpr = getResources().getDisplayMetrics().density;
        if (dpr <= 0f || !Float.isFinite(dpr)) dpr = 1f;
        float gestTopDp = Math.max(gestTop / dpr, 24f);
        float gestRightDp = Math.max(gestRight / dpr, 24f);
        float gestBottomDp = Math.max(gestBottom / dpr, 20f);
        float gestLeftDp = Math.max(gestLeft / dpr, 24f);
        if (fromAnimation) {
            glView.updateImeInset(ime / dpr);
            dispatcher.setKeyboardInsetPx(ime);
        } else if (imeAnimating) {
            glView.updateSafeArea(top / dpr, right / dpr, bottom / dpr, left / dpr,
                    gestTopDp, gestRightDp, gestBottomDp, gestLeftDp);
        } else {
            glView.updateInsets(top / dpr, right / dpr, bottom / dpr, left / dpr, ime / dpr,
                    gestTopDp, gestRightDp, gestBottomDp, gestLeftDp);
            dispatcher.setKeyboardInsetPx(ime);
        }
        if (!fromAnimation && keyboardVisible != (ime > 0)) {
            keyboardVisible = ime > 0;
            mainHandler.removeCallbacks(restoreBars);
            if (!keyboardVisible) {
                dispatcher.onKeyboardHidden();
                applySystemBars();
                mainHandler.postDelayed(restoreBars, 160L);
            }
        }
    }

    private String prepareDataDirectory(boolean fixtures) {
        String pkg = getPackageName();
        if (fixtures ? !fixturePackage()
                : !("com.miaobili.lim".equals(pkg) || "com.miaobili.lim.beta".equals(pkg))) {
            throw new IllegalStateException("Native build variant mismatch");
        }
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

    void extensionsChanged() {
        if (extensions != null) extensions.pushStateAsync();
    }

    boolean deliverDocumentResult(long requestId, String pathOrNull, String errorOrNull) {
        return !closed && glView != null && glView.sendDocumentResult(requestId, pathOrNull, errorOrNull);
    }

    void deliverInstallApkResult(long requestId, int status, String messageOrNull) {
        if (!closed && glView != null) {
            glView.sendInstallApkResult(requestId, status, messageOrNull);
        }
    }

    void copyText(String text) {
        try {
            ClipboardManager manager = getSystemService(ClipboardManager.class);
            if (manager != null) {
                manager.setPrimaryClip(ClipData.newPlainText(getString(R.string.app_name), text));
            }
        } catch (RuntimeException failure) {
            Log.w("MiaoBiliLIM", "Clipboard write failed", failure);
        }
    }

    void openUrl(String url) {
        Uri target = Uri.parse(url);
        String host = target.getHost();
        String path = target.getPath();
        boolean allowedBilibili = host != null
                && (host.equals("bilibili.com") || host.endsWith(".bilibili.com")
                    || host.equals("b23.tv") || host.equals("www.b23.tv"));
        boolean allowedRelease = "github.com".equals(host) && path != null
                && (path.equals("/Zioywishing/miaoBBMusic/releases")
                    || path.startsWith("/Zioywishing/miaoBBMusic/releases/"))
                && !path.contains("..");
        // Reject any authority that Android interpreted differently from Rust.
        if (!"https".equals(target.getScheme()) || host == null
                || !host.equals(target.getEncodedAuthority())
                || !(allowedBilibili || allowedRelease)) {
            throw new IllegalArgumentException("Unsupported link");
        }
        startActivity(new Intent(Intent.ACTION_VIEW, target).addCategory(Intent.CATEGORY_BROWSABLE));
    }

    private boolean isPhoneFormFactor() {
        return getResources().getConfiguration().smallestScreenWidthDp < 600
                && !isInMultiWindowMode();
    }

    private boolean isSystemAutoRotateEnabled() {
        return Settings.System.getInt(getContentResolver(),
                Settings.System.ACCELEROMETER_ROTATION, 0) == 1;
    }

    private void initOrientationListener() {
        orientationListener = new OrientationEventListener(this, SensorManager.SENSOR_DELAY_UI) {
            @Override
            public void onOrientationChanged(int orientation) {
                if (paused || closed) return;
                if (orientation == OrientationEventListener.ORIENTATION_UNKNOWN) {
                    mainHandler.removeCallbacks(commitOrientationBucket);
                    pendingOrientationBucket = BUCKET_UNKNOWN;
                    return;
                }
                int bucket = BUCKET_UNKNOWN;
                if (orientation <= 20 || orientation >= 340) {
                    bucket = BUCKET_PORTRAIT;
                } else if ((orientation >= 70 && orientation <= 110)
                        || (orientation >= 250 && orientation <= 290)) {
                    bucket = BUCKET_LANDSCAPE;
                }
                if (bucket == BUCKET_UNKNOWN) {
                    mainHandler.removeCallbacks(commitOrientationBucket);
                    pendingOrientationBucket = BUCKET_UNKNOWN;
                    return;
                }
                if (bucket == pendingOrientationBucket) return;
                pendingOrientationBucket = bucket;
                mainHandler.removeCallbacks(commitOrientationBucket);
                mainHandler.postDelayed(commitOrientationBucket, ORIENTATION_DEBOUNCE_MS);
            }
        };
    }

    private void updateOrientationListenerState() {
        if (orientationListener == null) return;
        boolean want = !paused && !closed && isPhoneFormFactor() && inStage
                && !screenLocked && !portraitVideo && orientationListener.canDetectOrientation();
        if (want) {
            orientationListener.enable();
        } else {
            orientationListener.disable();
            mainHandler.removeCallbacks(commitOrientationBucket);
            pendingOrientationBucket = BUCKET_UNKNOWN;
            stableOrientationBucket = BUCKET_UNKNOWN;
        }
    }

    private void onStableOrientationChanged(boolean landscape) {
        if (!isPhoneFormFactor() || !inStage || !autoRotateFullscreen || portraitVideo
                || screenLocked || !isSystemAutoRotateEnabled() || glView == null) {
            return;
        }
        if (manualOverride == OVERRIDE_FORCE_FULLSCREEN) {
            if (landscape) {
                manualOverride = OVERRIDE_NONE;
            }
            return;
        }
        if (manualOverride == OVERRIDE_FORCE_INLINE) {
            if (!landscape) {
                manualOverride = OVERRIDE_NONE;
            }
            return;
        }
        if (landscape && !playerFullscreen) {
            pendingAutoFullscreen = 1;
            setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
            glView.sendAutoFullscreen(true);
        } else if (!landscape && playerFullscreen) {
            pendingAutoFullscreen = 0;
            setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_USER_PORTRAIT);
            glView.sendAutoFullscreen(false);
        }
    }

    private void syncRequestedOrientation() {
        if (!isPhoneFormFactor()) {
            if (playerFullscreen) {
                setRequestedOrientation(screenLocked
                        ? ActivityInfo.SCREEN_ORIENTATION_LOCKED
                        : ActivityInfo.SCREEN_ORIENTATION_FULL_USER);
            } else {
                setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
            }
            return;
        }
        if (playerFullscreen) {
            if (screenLocked) {
                setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_LOCKED);
            } else if (portraitVideo) {
                setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_USER_PORTRAIT);
            } else {
                setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE);
            }
        } else if (inStage && !portraitVideo
                && (autoRotateFullscreen || manualOverride == OVERRIDE_FORCE_INLINE)) {
            setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_USER_PORTRAIT);
        } else {
            setRequestedOrientation(ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED);
        }
    }

    void presentWindow(boolean fullscreen, boolean inStage, boolean autoRotateFullscreen,
                       boolean portraitVideo, boolean screenLocked,
                       boolean lightStatusBar, boolean lightNavBar) {
        boolean fullscreenChanged = this.playerFullscreen != fullscreen;
        boolean stageChanged = this.inStage != inStage;
        boolean barsChanged = fullscreenChanged
                || this.lightStatusBar != lightStatusBar
                || this.lightNavBar != lightNavBar;
        boolean orientationChanged = fullscreenChanged
                || stageChanged
                || this.autoRotateFullscreen != autoRotateFullscreen
                || this.portraitVideo != portraitVideo
                || this.screenLocked != screenLocked;

        if (fullscreenChanged) {
            if (pendingAutoFullscreen == (fullscreen ? 1 : 0)) {
                pendingAutoFullscreen = -1;
            } else if (isPhoneFormFactor() && inStage && !portraitVideo) {
                manualOverride = fullscreen ? OVERRIDE_FORCE_FULLSCREEN : OVERRIDE_FORCE_INLINE;
            }
        }
        if (!inStage) {
            manualOverride = OVERRIDE_NONE;
            pendingAutoFullscreen = -1;
        }

        this.playerFullscreen = fullscreen;
        this.inStage = inStage;
        this.autoRotateFullscreen = autoRotateFullscreen;
        this.portraitVideo = portraitVideo;
        this.screenLocked = screenLocked;
        this.lightStatusBar = lightStatusBar;
        this.lightNavBar = lightNavBar;

        if (orientationChanged) {
            syncRequestedOrientation();
            updateOrientationListenerState();
        }
        if (barsChanged) {
            applySystemBars();
            if (fullscreenChanged && root != null) {
                WindowInsets current = root.getRootWindowInsets();
                if (current != null) {
                    applyWindowInsets(current, false);
                }
                root.requestApplyInsets();
            }
        }
    }

    void setKeepScreenOnWanted(boolean wanted) {
        keepScreenOnWanted = wanted;
        if (glView != null) {
            glView.setKeepScreenOn(wanted && !paused);
        }
    }

    private void scheduleWakeup(long delayMs) {
        long prev = desiredWakeupDelayMs.getAndSet(delayMs);
        if (delayMs < 0L && prev < 0L) return;
        if (wakeupReschedulePosted.compareAndSet(false, true)) {
            mainHandler.post(applyWakeupSchedule);
        }
    }

    private void requestHighRefresh() {
        if (paused || closed) return;
        lastMotionUptimeMs.set(SystemClock.uptimeMillis());
        if (!highRefresh) {
            mainHandler.post(enableHighRefresh);
        }
    }

    private void preferHighRefreshOnUi() {
        if (paused || closed || highRefresh) return;
        Display display = getActiveDisplay();
        if (display == null) return;
        Display.Mode current = display.getMode();
        float hz = current.getRefreshRate();
        int modeId = current.getModeId();
        for (Display.Mode m : display.getSupportedModes()) {
            if (m.getPhysicalWidth() == current.getPhysicalWidth()
                    && m.getPhysicalHeight() == current.getPhysicalHeight()) {
                if (m.getRefreshRate() > hz) {
                    hz = m.getRefreshRate();
                    modeId = m.getModeId();
                }
            }
        }
        highRefresh = true;
        if (hz > 60.5f) {
            boolean seamless = current.getModeId() == modeId;
            if (Build.VERSION.SDK_INT >= 31) {
                for (float alternate : current.getAlternativeRefreshRates()) {
                    if (Math.abs(alternate - hz) < 0.1f) seamless = true;
                }
            }
            setRefreshHint(hz, seamless ? modeId : 0);
        }
        mainHandler.removeCallbacks(clearRefresh);
        mainHandler.postDelayed(clearRefresh, 750L);
    }

    private void setRefreshHint(float hz, int modeId) {
        Window window = getWindow();
        WindowManager.LayoutParams p = window.getAttributes();
        if (p.preferredRefreshRate != hz || p.preferredDisplayModeId != modeId) {
            p.preferredDisplayModeId = modeId;
            p.preferredRefreshRate = hz;
            window.setAttributes(p);
        }
    }

    private void clearRefreshHintNow() {
        mainHandler.removeCallbacks(enableHighRefresh);
        mainHandler.removeCallbacks(clearRefresh);
        if (highRefresh) {
            highRefresh = false;
            setRefreshHint(0f, 0);
        }
    }

    @SuppressWarnings("deprecation")
    private Display getActiveDisplay() {
        if (Build.VERSION.SDK_INT >= 30) {
            Display d = getDisplay();
            if (d != null) return d;
        }
        if (glView != null && glView.getDisplay() != null) {
            return glView.getDisplay();
        }
        WindowManager wm = getWindowManager();
        return wm != null ? wm.getDefaultDisplay() : null;
    }

    private void pushSettingsAndRefreshRate() {
        if (glView == null) return;
        Configuration config = getResources().getConfiguration();
        boolean dark = (config.uiMode & Configuration.UI_MODE_NIGHT_MASK)
                == Configuration.UI_MODE_NIGHT_YES;
        boolean reduced = !ValueAnimator.areAnimatorsEnabled();
        glView.refreshInputMetrics();
        glView.updateSettings(dark, reduced);
        if (dispatcher != null) dispatcher.updateDensity();
        Display display = getActiveDisplay();
        if (display != null && player != null) {
            player.setDisplayRefreshRate(display.getRefreshRate());
        }
    }

    private void reportImageMemory(int trim) {
        if (closed || glView == null) return;
        mainHandler.removeCallbacks(recheckMemory);
        ActivityManager manager = getSystemService(ActivityManager.class);
        if (manager == null) return;
        ActivityManager.MemoryInfo info = new ActivityManager.MemoryInfo();
        manager.getMemoryInfo(info);
        int pressure;
        if (info.lowMemory || info.availMem <= info.threshold
                || trim >= ComponentCallbacks2.TRIM_MEMORY_MODERATE
                || (trim >= ComponentCallbacks2.TRIM_MEMORY_RUNNING_CRITICAL
                    && trim < ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN)) {
            pressure = IMAGE_CRITICAL;
        } else if (trim >= ComponentCallbacks2.TRIM_MEMORY_UI_HIDDEN) {
            pressure = IMAGE_BACKGROUND;
        } else if (manager.isLowRamDevice() || trim > 0) {
            if (trim == 0) glView.sendImageMemory(IMAGE_NORMAL);
            pressure = IMAGE_REDUCED;
        } else {
            pressure = IMAGE_NORMAL;
        }
        glView.sendImageMemory(pressure);
        if (traceFrames) {
            Log.i("MiaoBiliLIM", "image_pressure=" + pressure + " trim=" + trim
                    + " total_mib=" + (info.totalMem >> 20)
                    + " available_mib=" + (info.availMem >> 20)
                    + " threshold_mib=" + (info.threshold >> 20));
        }
        if (!paused && (trim > 0 || pressure == IMAGE_CRITICAL)) {
            mainHandler.postDelayed(recheckMemory, 60_000L);
        }
    }

    void showFailure(IllegalStateException failure) {
        Log.e("MiaoBiliLIM", "Native UI failed", failure);
        setCanBack(false);
        if (isFinishing() || isDestroyed()) return;
        new AlertDialog.Builder(this)
                .setMessage("无法加载 " + getString(R.string.app_name) + " 界面。")
                .setPositiveButton("重试", (dialog, which) -> recreate())
                .setNegativeButton("退出", (dialog, which) -> finish())
                .setOnCancelListener(dialog -> finish())
                .show();
    }

    @SuppressWarnings("deprecation")
    private void applySystemBars() {
        Window window = getWindow();
        if (Build.VERSION.SDK_INT >= 30) {
            WindowInsetsController controller = window.getInsetsController();
            if (controller != null) {
                if (playerFullscreen) {
                    controller.setSystemBarsBehavior(
                            WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE);
                    controller.hide(WindowInsets.Type.systemBars());
                } else {
                    controller.show(WindowInsets.Type.systemBars());
                    int mask = WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS
                            | WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS;
                    int appearance = (lightStatusBar
                            ? WindowInsetsController.APPEARANCE_LIGHT_STATUS_BARS : 0)
                            | (lightNavBar
                            ? WindowInsetsController.APPEARANCE_LIGHT_NAVIGATION_BARS : 0);
                    controller.setSystemBarsAppearance(appearance, mask);
                }
            }
        } else {
            int flags = View.SYSTEM_UI_FLAG_LAYOUT_STABLE
                    | View.SYSTEM_UI_FLAG_LAYOUT_FULLSCREEN
                    | View.SYSTEM_UI_FLAG_LAYOUT_HIDE_NAVIGATION;
            if (playerFullscreen) {
                flags |= View.SYSTEM_UI_FLAG_FULLSCREEN
                        | View.SYSTEM_UI_FLAG_HIDE_NAVIGATION
                        | View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY;
            } else {
                if (Build.VERSION.SDK_INT >= 23 && lightStatusBar) {
                    flags |= View.SYSTEM_UI_FLAG_LIGHT_STATUS_BAR;
                }
                if (Build.VERSION.SDK_INT >= 26 && lightNavBar) {
                    flags |= View.SYSTEM_UI_FLAG_LIGHT_NAVIGATION_BAR;
                }
            }
            window.getDecorView().setSystemUiVisibility(flags);
        }
    }

    @Override
    public void onWindowFocusChanged(boolean focused) {
        super.onWindowFocusChanged(focused);
        if (glView != null) {
            glView.sendWindowFocusChanged(focused);
        }
        if (focused) applySystemBars();
    }

    @Override
    public void onConfigurationChanged(Configuration config) {
        super.onConfigurationChanged(config);
        applySystemBars();
        syncRequestedOrientation();
        updateOrientationListenerState();
        pushSettingsAndRefreshRate();
        if (root != null) root.requestApplyInsets();
    }

    @Override
    public void onMultiWindowModeChanged(boolean isInMultiWindowMode, Configuration newConfig) {
        super.onMultiWindowModeChanged(isInMultiWindowMode, newConfig);
        if (isInMultiWindowMode) {
            manualOverride = OVERRIDE_NONE;
            pendingAutoFullscreen = -1;
        }
        syncRequestedOrientation();
        updateOrientationListenerState();
    }

    // On Android 13+, let the system own root-level predictive back when the app does not consume back.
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

    @SuppressWarnings("deprecation")
    @Override
    public void onBackPressed() {
        if (glView != null && glView.appOwnsBack()) {
            if (dispatcher != null) dispatcher.flushEditor();
            glView.sendBackRequested();
            return;
        }
        if (!moveTaskToBack(true)) {
            super.onBackPressed();
        }
    }

    private static boolean isAppKey(int code, KeyEvent event) {
        switch (code) {
            case KeyEvent.KEYCODE_DPAD_CENTER:
            case KeyEvent.KEYCODE_ENTER:
            case KeyEvent.KEYCODE_NUMPAD_ENTER:
            case KeyEvent.KEYCODE_SEARCH:
            case KeyEvent.KEYCODE_REFRESH:
            case KeyEvent.KEYCODE_F5:
            case KeyEvent.KEYCODE_F11:
            case KeyEvent.KEYCODE_ESCAPE:
            case KeyEvent.KEYCODE_SPACE:
            case KeyEvent.KEYCODE_TAB:
            case KeyEvent.KEYCODE_DEL:
            case KeyEvent.KEYCODE_FORWARD_DEL:
            case KeyEvent.KEYCODE_DPAD_LEFT:
            case KeyEvent.KEYCODE_DPAD_RIGHT:
            case KeyEvent.KEYCODE_DPAD_UP:
            case KeyEvent.KEYCODE_DPAD_DOWN:
            case KeyEvent.KEYCODE_MOVE_HOME:
            case KeyEvent.KEYCODE_MOVE_END:
            case KeyEvent.KEYCODE_PAGE_UP:
            case KeyEvent.KEYCODE_PAGE_DOWN:
                return true;
            case KeyEvent.KEYCODE_F:
            case KeyEvent.KEYCODE_R:
            case KeyEvent.KEYCODE_A:
                return event.isCtrlPressed();
            default:
                return false;
        }
    }

    @Override
    public boolean onKeyDown(int code, KeyEvent event) {
        // Let Activity track BACK until key-up (including cancellation).
        if (code != KeyEvent.KEYCODE_BACK && glView != null && isAppKey(code, event)) {
            int action = event.getRepeatCount() > 0 ? 2 : 0;
            glView.sendKey(code, action, LimGlView.extractModifiers(event), event.getUnicodeChar());
            return true;
        }
        return super.onKeyDown(code, event);
    }

    @Override
    public boolean onKeyUp(int code, KeyEvent event) {
        if (code != KeyEvent.KEYCODE_BACK && glView != null && isAppKey(code, event)) {
            glView.sendKey(code, 1, LimGlView.extractModifiers(event), event.getUnicodeChar());
            return true;
        }
        return super.onKeyUp(code, event);
    }

    @Override
    protected void onResume() {
        super.onResume();
        paused = false;
        if (dispatcher != null) dispatcher.setPaused(false);
        applySystemBars();
        updateOrientationListenerState();
        LimPlaybackService.onAppResumed();
        pushSettingsAndRefreshRate();
        if (glView != null) {
            glView.setKeepScreenOn(keepScreenOnWanted);
            glView.onResume();
        }
        if (vsyncClock != null) vsyncClock.start();
        if (player != null) player.onResume();
        if (extensions != null) extensions.onResume();
        if (networkMonitor != null) networkMonitor.recheckOnResume();
        reportImageMemory(0);
    }

    @Override
    protected void onPause() {
        paused = true;
        mainHandler.removeCallbacks(restoreBars);
        mainHandler.removeCallbacks(recheckMemory);
        mainHandler.removeCallbacks(commitOrientationBucket);
        updateOrientationListenerState();
        clearRefreshHintNow();

        // Strict pause order:
        // 1. Flush active LimEditText so pending IME edits precede pause in GL queue.
        if (dispatcher != null) {
            dispatcher.setPaused(true);
            dispatcher.flushEditor();
        }
        // 2. Stop dedicated Choreographer Vsync pacer.
        if (vsyncClock != null) {
            vsyncClock.stop();
        }
        // 3. Detach Media3 video surface immediately on UI thread (audio continues uninterrupted).
        if (glView != null) {
            glView.setKeepScreenOn(false);
        }
        if (player != null) {
            player.onPause();
        }
        // 4. Pause GLSurfaceView (queues videoImporter.releaseOnGlThread + nativeOnPause before EGL teardown).
        if (glView != null) {
            glView.onPause();
        }
        // 5. If audio is playing, kick off an async tick & background wakeup so LimPlaybackService stays active.
        if (glView != null && (glView.isPlaying() || (player != null && player.isActive()))) {
            glView.enqueueAsyncTick();
            scheduleWakeup(250L);
        }
        super.onPause();
    }

    @Override
    public void onTrimMemory(int level) {
        super.onTrimMemory(level);
        if (extensions != null && level != TRIM_MEMORY_UI_HIDDEN) {
            extensions.deviceChanged();
            extensionsChanged();
        }
        if (glView != null && level > 0) {
            reportImageMemory(level);
        }
    }

    @Override
    public void onLowMemory() {
        super.onLowMemory();
        if (glView != null) {
            reportImageMemory(TRIM_MEMORY_RUNNING_CRITICAL);
        }
    }

    @Override
    protected void onStop() {
        if (glView != null) {
            reportImageMemory(TRIM_MEMORY_UI_HIDDEN);
        }
        super.onStop();
    }

    @Override
    protected void onDestroy() {
        closed = true;
        setCanBack(false);
        if (orientationListener != null) orientationListener.disable();
        mainHandler.removeCallbacksAndMessages(null);
        if (vsyncClock != null) vsyncClock.close();
        if (networkMonitor != null) networkMonitor.close();
        if (dispatcher != null) dispatcher.close();
        documents.close();
        updater.close();
        if (extensions != null) extensions.close();
        if (glView != null) LimPlaybackService.detach(glView);
        if (player != null) player.release();
        if (glView != null) glView.close();
        super.onDestroy();
    }
}
