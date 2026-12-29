package com.miaobili.lim;

import android.app.PendingIntent;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageInstaller;
import android.content.pm.PackageManager;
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
import java.io.InputStream;
import java.io.OutputStream;
import java.lang.ref.WeakReference;
import java.nio.file.Files;
import java.nio.file.Path;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.Arrays;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/**
 * Installs a locally verified APK via Android's native PackageInstaller.Session (API 26+),
 * requiring zero FileProvider or extra Gradle dependencies.
 */
final class LimUpdater {
    private static final String TAG = "MiaoBiliUpdater";

    static final int STATUS_LAUNCHED = 0;
    static final int STATUS_NEEDS_PERMISSION = 1;
    static final int STATUS_CANCELLED = 2;
    static final int STATUS_FAILED = 3;

    static final String EXTRA_REQUEST_ID = "com.miaobili.lim.update.REQUEST_ID";

    private static final ExecutorService IO = Executors.newSingleThreadExecutor();
    private static final Handler MAIN = new Handler(Looper.getMainLooper());
    private static volatile WeakReference<MainActivity> activeOwner = new WeakReference<>(null);

    private final WeakReference<MainActivity> owner;
    private volatile boolean closed;

    LimUpdater(MainActivity activity) {
        this.owner = new WeakReference<>(activity);
        activeOwner = new WeakReference<>(activity);
    }

    void close() {
        closed = true;
        MainActivity act = owner.get();
        MainActivity active = activeOwner.get();
        if (active == act) {
            activeOwner = new WeakReference<>(null);
        }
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
        IO.execute(() -> runSession(app, requestId, path));
    }

    private void runSession(Context app, long requestId, String rawPath) {
        PackageInstaller.Session session = null;
        try {
            File apk = validateLocalApk(app, rawPath);
            verifyPackageCompatibility(app, apk);

            PackageInstaller installer = app.getPackageManager().getPackageInstaller();
            PackageInstaller.SessionParams params =
                    new PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL);
            params.setAppPackageName(app.getPackageName());
            params.setSize(apk.length());
            if (Build.VERSION.SDK_INT >= 31) {
                params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_REQUIRED);
            }

            int sessionId = installer.createSession(params);
            session = installer.openSession(sessionId);
            byte[] buf = new byte[64 * 1024];
            try (InputStream in = Files.newInputStream(apk.toPath());
                 OutputStream out = session.openWrite("update.apk", 0, apk.length())) {
                int n;
                while ((n = in.read(buf)) >= 0) {
                    if (closed) {
                        session.abandon();
                        return;
                    }
                    if (n > 0) out.write(buf, 0, n);
                }
                session.fsync(out);
            }

            Intent callback = new Intent(app, LimInstallReceiver.class);
            callback.putExtra(EXTRA_REQUEST_ID, requestId);
            int flags = PendingIntent.FLAG_UPDATE_CURRENT;
            if (Build.VERSION.SDK_INT >= 31) {
                flags |= PendingIntent.FLAG_MUTABLE;
            }
            PendingIntent pending = PendingIntent.getBroadcast(
                    app, (int) (requestId & 0x7fffffffL), callback, flags);
            session.commit(pending.getIntentSender());
        } catch (Rejected error) {
            if (session != null) {
                try {
                    session.abandon();
                } catch (RuntimeException ignored) {
                }
            }
            deliver(requestId, STATUS_FAILED, error.getMessage());
        } catch (IOException | RuntimeException error) {
            Log.w(TAG, "PackageInstaller session failed", error);
            if (session != null) {
                try {
                    session.abandon();
                } catch (RuntimeException ignored) {
                }
            }
            deliver(requestId, STATUS_FAILED, "拉起系统安装失败，请改用浏览器下载");
        } finally {
            if (session != null) {
                try {
                    session.close();
                } catch (RuntimeException ignored) {
                }
            }
        }
    }

    private static File validateLocalApk(Context app, String rawPath) throws IOException {
        if (rawPath == null || rawPath.isEmpty()) {
            throw new Rejected("安装包路径无效");
        }
        Path allowedRoot = app.getFilesDir().toPath().toRealPath().resolve("native").resolve("updates");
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

    static void onInstallCallback(Context context, long requestId, int installerStatus, Intent confirmIntent) {
        MAIN.post(() -> {
            MainActivity activity = activeOwner.get();
            if (installerStatus == PackageInstaller.STATUS_PENDING_USER_ACTION) {
                if (confirmIntent == null) {
                    notifyOwner(activity, requestId, STATUS_FAILED, "系统未返回安装确认页面");
                    return;
                }
                try {
                    if (activity != null && !activity.isFinishing() && !activity.isDestroyed()) {
                        activity.startActivity(confirmIntent);
                    } else {
                        confirmIntent.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK);
                        context.startActivity(confirmIntent);
                    }
                    notifyOwner(activity, requestId, STATUS_LAUNCHED, null);
                } catch (RuntimeException failure) {
                    Log.w(TAG, "Failed to launch system package installer", failure);
                    notifyOwner(activity, requestId, STATUS_FAILED, "无法打开系统安装界面，请改用浏览器下载");
                }
                return;
            }
            if (installerStatus == PackageInstaller.STATUS_SUCCESS) {
                notifyOwner(activity, requestId, STATUS_LAUNCHED, null);
            } else if (installerStatus == PackageInstaller.STATUS_FAILURE_ABORTED) {
                notifyOwner(activity, requestId, STATUS_CANCELLED, null);
            } else if (installerStatus == PackageInstaller.STATUS_FAILURE_STORAGE) {
                notifyOwner(activity, requestId, STATUS_FAILED, "设备存储空间不足，请清理空间后重试");
            } else if (installerStatus == PackageInstaller.STATUS_FAILURE_INCOMPATIBLE
                    || installerStatus == PackageInstaller.STATUS_FAILURE_CONFLICT) {
                notifyOwner(activity, requestId, STATUS_FAILED, "安装包签名或版本冲突，请改用浏览器手动安装");
            } else {
                notifyOwner(activity, requestId, STATUS_FAILED, "系统安装失败，请改用浏览器下载");
            }
        });
    }

    private static void notifyOwner(MainActivity activity, long requestId, int status, String message) {
        if (activity != null && !activity.isFinishing() && !activity.isDestroyed()) {
            activity.deliverInstallApkResult(requestId, status, message);
        }
    }

    private static final class Rejected extends IOException {
        private static final long serialVersionUID = 1L;

        Rejected(String message) {
            super(message);
        }
    }
}
