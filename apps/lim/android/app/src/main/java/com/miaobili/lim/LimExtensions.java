package com.miaobili.lim;

import android.annotation.TargetApi;
import android.app.Activity;
import android.content.BroadcastReceiver;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.IntentFilter;
import android.content.ServiceConnection;
import android.content.SharedPreferences;
import android.content.pm.ActivityInfo;
import android.content.pm.PackageManager;
import android.os.Build;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.RemoteException;

import androidx.annotation.OptIn;
import androidx.media3.common.util.UnstableApi;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.LinkedHashMap;
import java.util.Map;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Main-looper owner of the catalog snapshot, single grant and active binding.
 * Scanning runs off-thread. The audio endpoint owns all plugin transactions. */
@OptIn(markerClass = UnstableApi.class)
final class LimExtensions implements AutoCloseable {
    private static final String UNSUPPORTED = "外部音效插件需要 Android 8.1 或更高版本";
    private static final String STALE = "插件已移除或更新，请刷新并重新确认";
    private static final String GRANT = "active";
    private static final String ACTIVATION = "com.miaobili.extension.ActivationActivity";
    // Keep these request codes disjoint from LimDocuments (0x4000..0x7fff).
    private static int nextActivation;
    private final MainActivity activity;
    private final LimPlayer player;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService scanner = Executors.newSingleThreadExecutor();
    private final SharedPreferences prefs;
    private final Map<String, Item> items = new LinkedHashMap<>();
    private boolean closed, listening, loading, rescan;
    private String scanError = "";
    private Item enabled;
    private Link link;

    private static final class Item {
        final ExtensionCatalog.Entry entry;
        final float[] values;
        JSONObject task = new JSONObject();
        String error = "";
        boolean running;

        Item(ExtensionCatalog.Entry entry, SharedPreferences prefs) {
            this.entry = entry;
            float[] restored = entry.defaults.clone();
            String saved = prefs.getString("values." + entry.id, null);
            if (saved != null) {
                try {
                    JSONObject data = ExtensionCatalog.object(saved, 2048);
                    JSONArray array = data.getJSONArray("values");
                    if (entry.revision.equals(data.opt("revision")) && array.length() == restored.length) {
                        for (int i = 0; i < restored.length; i++) {
                            restored[i] = ExtensionCatalog.normalized(array.get(i));
                        }
                    }
                } catch (JSONException invalid) {
                    restored = entry.defaults.clone();
                }
            }
            values = restored;
        }
    }

    LimExtensions(MainActivity activity, LimPlayer player) {
        this.activity = activity;
        this.player = player;
        prefs = activity.getSharedPreferences("lim_audio_extensions_v1", Context.MODE_PRIVATE);
    }

    void onResume() {
        if (closed) return;
        if (Build.VERSION.SDK_INT < 27) {
            activity.extensionsChanged();
            return;
        }
        if (!listening) {
            IntentFilter filter = new IntentFilter();
            filter.addAction(Intent.ACTION_PACKAGE_ADDED);
            filter.addAction(Intent.ACTION_PACKAGE_REMOVED);
            filter.addAction(Intent.ACTION_PACKAGE_REPLACED);
            filter.addAction(Intent.ACTION_PACKAGE_CHANGED);
            filter.addDataScheme("package");
            if (Build.VERSION.SDK_INT >= 33) {
                activity.registerReceiver(packages, filter, Context.RECEIVER_NOT_EXPORTED);
            } else {
                activity.registerReceiver(packages, filter);
            }
            listening = true;
        }
        refresh();
        activity.extensionsChanged();
    }

    private final BroadcastReceiver packages = new BroadcastReceiver() {
        @Override public void onReceive(Context context, Intent intent) {
            if (closed || intent.getData() == null) return;
            String id = intent.getData().getSchemeSpecificPart();
            Item removed = items.remove(id);
            if (removed != null && removed == enabled) {
                disconnect();
                enabled = null;
            }
            if (Intent.ACTION_PACKAGE_REMOVED.equals(intent.getAction())
                    || Intent.ACTION_PACKAGE_REPLACED.equals(intent.getAction())) {
                SharedPreferences.Editor editor = prefs.edit().remove("values." + id);
                if (prefs.getString(GRANT, "").startsWith(id + "@")) editor.remove(GRANT);
                editor.apply();
            }
            refresh();
            activity.extensionsChanged();
        }
    };

    private void refresh() {
        if (loading) {
            rescan = true;
            return;
        }
        loading = true;
        Context context = activity.getApplicationContext();
        scanner.execute(() -> {
            ExtensionCatalog result = ExtensionCatalog.scan(context);
            main.post(() -> scanned(result));
        });
    }

    private void scanned(ExtensionCatalog result) {
        if (closed) return;
        loading = false;
        if (rescan) {
            // A package changed while the worker was reading its APK.
            rescan = false;
            refresh();
            return;
        }
        // During a foreground handoff the selection is provisional. A rescan
        // can invalidate it, but a process restart must not resume it.
        String grant = enabled != null ? enabled.entry.grant() : prefs.getString(GRANT, "");
        Item restored = null;
        Map<String, Item> next = new LinkedHashMap<>();
        for (ExtensionCatalog.Entry entry : result.entries) {
            Item item = items.get(entry.id);
            if (item == null || !item.entry.revision.equals(entry.revision)) item = new Item(entry, prefs);
            next.put(entry.id, item);
            if (entry.grant().equals(grant)) restored = item;
        }
        if (enabled != restored) disconnect();
        enabled = restored;
        items.clear();
        items.putAll(next);
        scanError = result.error;
        if (restored == null && !grant.isEmpty()) prefs.edit().remove(GRANT).apply();
        if (restored != null && link == null) connect(restored, false);
        activity.extensionsChanged();
    }

    @Override public void close() {
        if (closed) return;
        closed = true;
        loading = false;
        if (listening) activity.unregisterReceiver(packages);
        scanner.shutdownNow();
        disconnect();
        enabled = null;
        items.clear();
    }

    private void disconnect() {
        Link old = link;
        link = null; // Invalidate callbacks before cancellation, close or unbind.
        if (old != null) old.release();
    }

    private void revoke() {
        prefs.edit().remove(GRANT).apply();
        disconnect();
        enabled = null;
    }

    private void connect(Item item, boolean userEnable) {
        if (!ExtensionCatalog.current(activity, item.entry)) {
            if (enabled == item) revoke();
            item.error = STALE;
            return;
        }
        if (enabled != item) {
            disconnect();
            enabled = item;
        }
        item.error = "";
        Link next = new Link(item);
        link = next;
        next.bind(userEnable);
    }

    boolean onActivityResult(int code, int result) {
        Link pending = link;
        if (closed || pending == null || code == 0 || code != pending.activationCode
                || enabled != pending.item) return false;
        if (result != Activity.RESULT_OK || activity.isFinishing() || activity.isDestroyed()) {
            pending.failed("插件启动未完成");
        } else {
            // Consume the request, revalidate the installed revision in connect
            // and retry once with a fresh binding and no permission to launch.
            disconnect();
            connect(pending.item, false);
            activity.extensionsChanged();
        }
        return true;
    }

    private boolean authorized(Item item) {
        return enabled == item && (link == null || link.activationCode == 0);
    }

    private static String panelError(String error) {
        return "{\"error\":" + JSONObject.quote(error) + "}";
    }

    String command(String method, String payload) {
        boolean panel = "panel".equals(method);
        if (closed || Build.VERSION.SDK_INT < 27) {
            String reason = closed ? "插件管理已关闭" : UNSUPPORTED;
            return panel ? panelError(reason) : state(reason);
        }
        if ("state".equals(method)) return state("");
        if ("refresh".equals(method)) {
            refresh();
            return state("");
        }
        try {
            JSONObject args = ExtensionCatalog.object(payload, 2048);
            Item item = args.opt("id") instanceof String id ? items.get(id) : null;
            if (item == null || !item.entry.revision.equals(args.opt("revision"))) {
                return panel ? panelError(STALE) : state(STALE);
            }
            if (panel) {
                if (!authorized(item)) return panelError("请先确认启用插件");
                if (!ExtensionCatalog.current(activity, item.entry)) {
                    revoke();
                    activity.extensionsChanged();
                    return panelError(STALE);
                }
                return "{\"script\":" + JSONObject.quote(item.entry.script) + "}";
            }
            return state(apply(method, item, args));
        } catch (JSONException | RuntimeException invalid) {
            return panel ? panelError("无法读取插件面板") : state("插件请求无效");
        }
    }

    @TargetApi(27)
    private String apply(String method, Item item, JSONObject args) throws JSONException {
        if ("enable".equals(method)) {
            if (enabled == item && link != null) return "";
            connect(item, true);
            return enabled == item ? "" : item.error;
        }
        if ("disable".equals(method)) {
            if (enabled == item) revoke();
            item.error = "";
            return "";
        }
        if (!authorized(item)) return "请先确认启用插件";
        if ("set".equals(method)) {
            if (!(args.opt("index") instanceof Number n) || n.doubleValue() != n.intValue()
                    || n.intValue() < 0 || n.intValue() >= item.values.length) return "参数序号无效";
            float value = ExtensionCatalog.normalized(args.opt("value"));
            if (item.values[n.intValue()] == value) return "";
            item.values[n.intValue()] = value;
            String saved = new JSONObject().put("revision", item.entry.revision)
                    .put("values", new JSONArray(item.values)).toString();
            prefs.edit().putString("values." + item.entry.id, saved).apply();
            if (link != null && link.audio != null) link.audio.parameters(item.values.clone());
            return "";
        }
        if (link == null || link.audio == null) return "插件服务未连接";
        if ("cancel".equals(method)) {
            link.cancel();
            return "";
        }
        if (!"run".equals(method)) return "未知插件请求";
        if (item.running) return "已有任务正在运行";
        if (!(args.opt("task") instanceof String task) || !item.entry.tasks.contains(task)) return "任务不存在";
        link.start(task);
        return "";
    }

    private String state(String error) {
        try {
            JSONArray all = new JSONArray();
            JSONObject idle = new JSONObject().put("frames", 0).put("changed", 0)
                    .put("errors", 0).put("ready", false);
            for (Item item : items.values()) {
                boolean connected = link != null && link.item == item && link.audio != null;
                all.put(item.entry.metadata.put("values", new JSONArray(item.values))
                        .put("enabled", authorized(item)).put("connected", connected)
                        .put("running", item.running).put("task", item.task)
                        .put("stats", connected ? link.stats(idle) : idle).put("error", item.error));
            }
            return new JSONObject().put("items", all).put("loading", loading)
                    .put("error", error.isEmpty() ? scanError : error).toString();
        } catch (JSONException invalid) {
            return "{\"items\":[],\"loading\":false,\"error\":\"插件状态异常\"}";
        }
    }

    // Each bind gets a distinct callback object. Delayed Binder, audio and
    // task callbacks must match this exact generation even for the same APK.
    @TargetApi(27)
    private final class Link implements ServiceConnection, IBinder.DeathRecipient {
        final Item item;
        final Runnable timeout = () -> failed("插件服务连接超时");
        IBinder binder;
        ExtensionAudio audio;
        int activationCode;
        boolean binding;
        long job;

        Link(Item item) { this.item = item; }

        void bind(boolean userEnable) {
            Intent intent = new Intent(ExtensionCatalog.ACTION).setComponent(item.entry.service)
                    .addFlags(Intent.FLAG_INCLUDE_STOPPED_PACKAGES);
            try {
                binding = true;
                if (activity.bindService(intent, this, Context.BIND_AUTO_CREATE)) {
                    prefs.edit().putString(GRANT, item.entry.grant()).apply();
                    main.postDelayed(timeout, 10_000);
                } else {
                    unbind();
                    if (!userEnable || !activate()) failed("无法绑定插件服务");
                }
            } catch (RuntimeException denied) {
                failed("插件服务拒绝连接");
            }
        }

        private boolean activate() {
            if (link != this || !activity.hasWindowFocus() || activity.isFinishing()
                    || activity.isDestroyed() || !ExtensionCatalog.current(activity, item.entry)) return false;
            ComponentName target = new ComponentName(item.entry.id, ACTIVATION);
            try {
                ActivityInfo info = activity.getPackageManager().getActivityInfo(target, 0);
                if (!info.enabled || !info.exported || !target.getPackageName().equals(info.packageName)) {
                    return false;
                }
                prefs.edit().remove(GRANT).apply();
                activationCode = 0x8000 | (nextActivation++ & 0x3fff);
                activity.startActivityForResult(new Intent().setComponent(target), activationCode);
                return true;
            } catch (PackageManager.NameNotFoundException | RuntimeException unavailable) {
                return false;
            }
        }

        private void unbind() {
            if (!binding) return;
            binding = false;
            try { activity.unbindService(this); }
            catch (IllegalArgumentException ignored) { /* Failed before binding. */ }
        }

        @Override public void onServiceConnected(ComponentName name, IBinder remote) {
            if (link != this || !binding || binder != null) return;
            main.removeCallbacks(timeout);
            if (!item.entry.service.equals(name) || !ExtensionCatalog.current(activity, item.entry)) {
                revoke();
                item.error = STALE;
                activity.extensionsChanged();
                return;
            }
            try {
                binder = remote;
                binder.linkToDeath(this, 0);
                ExtensionAudio next = new ExtensionAudio(remote, item.values.clone(),
                        error -> activity.runOnUiThread(() -> failed(error)));
                if (link != this) { next.close(); return; }
                audio = next;
                player.setExtension(next);
                activity.extensionsChanged();
            } catch (RemoteException | RuntimeException unavailable) {
                failed("插件音频会话启动失败");
            }
        }

        @Override public void binderDied() { activity.runOnUiThread(() -> failed("插件服务已退出")); }
        @Override public void onServiceDisconnected(ComponentName name) { failed("插件服务已断开"); }
        @Override public void onBindingDied(ComponentName name) { failed("插件服务绑定已失效"); }
        @Override public void onNullBinding(ComponentName name) { failed("插件服务未提供连接"); }

        void failed(String error) {
            if (link != this) return;
            // A failed or dead processor must not be silently reconnected by
            // a rescan. Leave retry under the user's control, also after a stall.
            revoke();
            item.error = error == null || error.isEmpty() ? "插件服务异常"
                    : error.substring(0, Math.min(256, error.length()));
            item.error += "，请点“启用”重试";
            activity.extensionsChanged();
        }

        void start(String id) {
            long ticket = ++job;
            item.running = true;
            item.error = "";
            item.task = new JSONObject();
            try {
                audio.startTask(id, item.values.clone(), result -> activity.runOnUiThread(() -> {
                    if (link != this || job != ticket || !item.running) return;
                    item.running = false;
                    try {
                        item.task = ExtensionCatalog.object(result, 16 * 1024);
                        String error = item.task.optString("error", "");
                        item.error = error.substring(0, Math.min(256, error.length()));
                    } catch (JSONException malformed) {
                        item.error = "插件任务结果无效或过大";
                    }
                    activity.extensionsChanged();
                }));
            } catch (RuntimeException unavailable) {
                item.running = false;
                item.error = "无法启动插件任务";
            }
        }

        void cancel() {
            if (!item.running) return;
            ++job;
            item.running = false;
            try { audio.cancelTask(); }
            catch (RuntimeException failed) { item.error = "无法取消插件任务"; }
        }

        JSONObject stats(JSONObject idle) {
            try {
                return ExtensionCatalog.object(audio.stats(), 4096);
            } catch (JSONException | RuntimeException invalid) {
                return idle;
            }
        }

        void release() {
            main.removeCallbacks(timeout);
            if (binder != null) {
                try { binder.unlinkToDeath(this, 0); }
                catch (java.util.NoSuchElementException ignored) { /* Already dead. */ }
            }
            try {
                if (audio != null) {
                    cancel();
                    player.setExtension(null);
                    audio = null;
                }
            } finally {
                unbind();
            }
        }
    }
}
