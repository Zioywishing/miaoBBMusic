package com.miaobili.lim;

import android.content.ClipData;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.pm.Signature;
import android.content.pm.SigningInfo;
import android.net.Uri;
import android.os.Build;
import android.os.Handler;
import android.os.Looper;
import android.provider.Settings;
import android.util.Log;

import java.io.File;
import java.io.IOException;
import java.lang.ref.WeakReference;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Arrays;
import java.util.List;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Verifies a locally downloaded update APK (path jail, package name, versionCode,
 * and signing certificate match) and hands it to the system package installer via
 * {@link LimUpdateProvider} ({@code ACTION_VIEW} + {@code FLAG_GRANT_READ_URI_PERMISSION}),
 * which works reliably across MIUI/HyperOS and stock AOSP.
 */
final class LimUpdater {
    private static final String TAG = "MiaoBiliUpdater";

    static final int STATUS_LAUNCHED = 0;
    static final int STATUS_NEEDS_PERMISSION = 1;
    static final int STATUS_FAILED = 3;

    private static final ExecutorService IO = Executors.newSingleThreadExecutor();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());

    private final WeakReference<MainActivity> owner;
    private volatile boolean closed;

    LimUpdater(MainActivity activity) {
        this.owner = new WeakReference<>(activity);
    }

    void close() {
        closed = true;
    }

    void installApk(long requestId, String path) {
        MainActivity activity = owner.get();
        if (closed || activity == null || activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        Context app = activity.getApplicationContext();
        PackageManager pm = app.getPackageManager();
        if (!pm.canRequestPackageInstalls()) {
            try {
                Intent intent = new Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:" + app.getPackageName()));
                activity.startActivity(intent);
                deliver(requestId, STATUS_NEEDS_PERMISSION, null);
            } catch (RuntimeException failure) {
                Log.w(TAG, "Failed to open unknown-sources settings", failure);
                deliver(requestId, STATUS_FAILED, "无法打开「安装未知应用」权限设置，请改用浏览器下载");
            }
            return;
        }
        IO.execute(() -> verifyAndLaunch(app, requestId, path));
    }

    private void verifyAndLaunch(Context app, long requestId, String rawPath) {
        try {
            File apk = validateLocalApk(app, rawPath);
            verifyPackageCompatibility(app, apk);
            Uri uri = LimUpdateProvider.uriFor(app, apk.getName());
            MAIN.post(() -> launchInstaller(requestId, uri));
        } catch (Rejected error) {
            deliver(requestId, STATUS_FAILED, error.getMessage());
        } catch (IOException | RuntimeException error) {
            Log.w(TAG, "Failed to prepare update APK for installation", error);
            deliver(requestId, STATUS_FAILED, "拉起系统安装失败，请改用浏览器下载");
        }
    }

    private void launchInstaller(long requestId, Uri apkUri) {
        MainActivity activity = owner.get();
        if (closed || activity == null || activity.isFinishing() || activity.isDestroyed()) {
            return;
        }
        try {
            Intent intent = new Intent(Intent.ACTION_VIEW);
            intent.setDataAndType(apkUri, LimUpdateProvider.MIME_APK);
            intent.setClipData(ClipData.newRawUri("apk", apkUri));
            intent.addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION);
            intent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
            // MIUI's InstallStart trampoline forwards to NewPackageInstallerActivity without
            // preserving FLAG_GRANT_READ_URI_PERMISSION, so grant explicitly to resolved installers.
            List<ResolveInfo> targets = activity.getPackageManager()
                    .queryIntentActivities(intent, PackageManager.MATCH_DEFAULT_ONLY);
            for (ResolveInfo info : targets) {
                if (info.activityInfo != null && info.activityInfo.packageName != null) {
                    activity.grantUriPermission(
                            info.activityInfo.packageName,
                            apkUri,
                            Intent.FLAG_GRANT_READ_URI_PERMISSION);
                }
            }
            activity.startActivity(intent);
            activity.deliverInstallApkResult(requestId, STATUS_LAUNCHED, null);
        } catch (RuntimeException failure) {
            Log.w(TAG, "Failed to launch system package installer", failure);
            activity.deliverInstallApkResult(
                    requestId, STATUS_FAILED, "无法打开系统安装界面，请改用浏览器下载");
        }
    }

    private static File validateLocalApk(Context app, String rawPath) throws IOException {
        if (rawPath == null || rawPath.isEmpty()) {
            throw new Rejected("安装包路径无效");
        }
        Path allowedRoot = app.getFilesDir().toPath().toRealPath()
                .resolve("native").resolve("updates");
        Path resolved = new File(rawPath).toPath().toRealPath();
        if (!resolved.startsWith(allowedRoot)
                || !Files.isRegularFile(resolved)
                || !resolved.getFileName().toString().endsWith(".apk")) {
            throw new Rejected("仅支持安装应用内已校验的更新包");
        }
        return resolved.toFile();
    }

    @SuppressWarnings("deprecation")
    private static void verifyPackageCompatibility(Context app, File apk) throws Rejected {
        PackageManager pm = app.getPackageManager();
        int flags = Build.VERSION.SDK_INT >= 28
                ? PackageManager.GET_SIGNING_CERTIFICATES
                : PackageManager.GET_SIGNATURES;
        PackageInfo archive = pm.getPackageArchiveInfo(apk.getAbsolutePath(), flags);
        if (archive == null) {
            throw new Rejected("无法解析安装包信息，请重新下载");
        }
        if (!app.getPackageName().equals(archive.packageName)) {
            throw new Rejected("安装包渠道与当前应用不一致，无法覆盖安装");
        }
        PackageInfo installed;
        try {
            installed = pm.getPackageInfo(app.getPackageName(), flags);
        } catch (PackageManager.NameNotFoundException missing) {
            throw new Rejected("无法读取当前应用签名信息");
        }
        long installedCode = versionCodeOf(installed);
        long archiveCode = versionCodeOf(archive);
        if (archiveCode < installedCode) {
            throw new Rejected("安装包版本低于当前版本，无法降级安装");
        }
        byte[] installedDigest = primaryCertSha256(installed);
        byte[] archiveDigest = primaryCertSha256(archive);
        if (installedDigest == null || archiveDigest == null
                || !Arrays.equals(installedDigest, archiveDigest)) {
            throw new Rejected("安装包签名与当前版本不一致，无法覆盖安装");
        }
    }

    @SuppressWarnings("deprecation")
    private static long versionCodeOf(PackageInfo info) {
        return Build.VERSION.SDK_INT >= 28 ? info.getLongVersionCode() : info.versionCode;
    }

    @SuppressWarnings("deprecation")
    private static byte[] primaryCertSha256(PackageInfo info) {
        Signature[] signatures = null;
        if (Build.VERSION.SDK_INT >= 28) {
            SigningInfo signing = info.signingInfo;
            if (signing != null) {
                signatures = signing.getApkContentsSigners();
                if (signatures == null || signatures.length == 0) {
                    signatures = signing.getSigningCertificateHistory();
                }
            }
        } else {
            signatures = info.signatures;
        }
        if (signatures == null || signatures.length == 0 || signatures[0] == null) {
            return null;
        }
        try {
            return MessageDigest.getInstance("SHA-256").digest(signatures[0].toByteArray());
        } catch (NoSuchAlgorithmException never) {
            return null;
        }
    }

    private void deliver(long requestId, int status, String message) {
        MAIN.post(() -> {
            MainActivity activity = owner.get();
            if (!closed && activity != null && !activity.isFinishing() && !activity.isDestroyed()) {
                activity.deliverInstallApkResult(requestId, status, message);
            }
        });
    }

    private static final class Rejected extends IOException {
        private static final long serialVersionUID = 1L;

        Rejected(String message) {
            super(message);
        }
    }
}
