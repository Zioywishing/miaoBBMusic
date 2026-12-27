package com.miaobili.lim;

import android.annotation.TargetApi;
import android.app.Activity;
import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.ServiceConnection;
import android.content.SharedPreferences;
import android.net.Uri;
import android.os.Build;
import android.os.CancellationSignal;
import android.os.Handler;
import android.os.IBinder;
import android.os.Looper;
import android.os.RemoteException;

import androidx.annotation.OptIn;
import androidx.media3.common.util.UnstableApi;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.util.ArrayList;
import java.util.Collections;
import java.util.LinkedHashMap;
import java.util.Map;
import java.util.UUID;
import java.util.concurrent.ExecutorService;
import java.util.concurrent.Executors;

/** Activity-owned view of installed revisions. Disk work runs on the catalog executor.
 * Each binding owns its own callback generation and unlink/close lifecycle. */
@OptIn(markerClass = UnstableApi.class)
final class LimExtensions implements AutoCloseable {
    private static final int PICK_MBX = 0x2001, PICK_MODEL = 0x2002;
    private final ExecutorService transfers = Executors.newSingleThreadExecutor();
    private Item pickingModel;
    private static final String STALE = "插件已移除或更新，请刷新并重新确认";
    private final MainActivity activity;
    private final LimPlayer player;
    private final MbxApplication store;
    private final Handler main = new Handler(Looper.getMainLooper());
    private final ExecutorService scanner = Executors.newSingleThreadExecutor();
    private final SharedPreferences prefs;
    private final Map<String, Item> items = new LinkedHashMap<>();
    private final ArrayList<String> order = new ArrayList<>();
    private boolean closed, loading, rescan, scanned, picking, complete;
    private String scanError = "";
    private JSONObject device = new JSONObject();
    private JSONArray unavailable = new JSONArray();
    private long lastMemoryRead;

    // Refresh on lifecycle/OS hints, not from the audio loop or every slider move.
    void deviceChanged() {
        if (closed) return;
        try {
            android.app.ActivityManager mgr = activity.getSystemService(android.app.ActivityManager.class);
            if (mgr == null) return;
            android.app.ActivityManager.MemoryInfo info = new android.app.ActivityManager.MemoryInfo();
            mgr.getMemoryInfo(info);
            boolean supported = Build.VERSION.SDK_INT >= 27;
            device = new JSONObject().put("sdk",Build.VERSION.SDK_INT).put("abis",new JSONArray(Build.SUPPORTED_ABIS))
                    .put("lowRam",mgr.isLowRamDevice()).put("memoryClassMiB",mgr.getMemoryClass())
                    .put("availableMiB",info.availMem >> 20).put("pressure",info.lowMemory)
                    .put("glesVersion",mgr.getDeviceConfigurationInfo().getGlEsVersion())
                    .put("hardwareBuffer",supported).put("pcm16",supported).put("windowF32",supported)
                    .put("videoMatrix",supported).put("providers",supported ?
                            new JSONArray().put("controller-v1").put("pcm-v1").put("ports-v1")
                                    .put("stereo-stem-v1").put("task-v1").put("video-v1") : new JSONArray());
            lastMemoryRead = android.os.SystemClock.elapsedRealtime();
        } catch (JSONException | RuntimeException unavailable) { /* Keep the last valid snapshot. */ }
    }
    private MbxApplication.Preview preview;
    // Only accessed on scanner, including when the Activity closes mid-import.
    private MbxApplication.Preview staged;
    private Uri candidate;

    private final class Item {
        final ExtensionCatalog.Entry entry;
        final float[] values;
        JSONObject task = new JSONObject();
        String error = "";
        boolean running, enabled, pendingNative, pendingController;
        String modelState = "", selectedModel = "";
        CancellationSignal transfer;
        int modelProgress;
        boolean importing;
        Link link;
        final boolean worker, stem, pcm, video;
        final String key;
        final MbxRouting routing;

        Item(ExtensionCatalog.Entry entry) {
            this.entry = entry;
            JSONArray models = entry.metadata.optJSONArray("models");
            if (models != null && models.length() > 0) {
                selectedModel = prefs.getString("model." + entry.id, "");
                if (MbxModels.find(entry, selectedModel) == null)
                    selectedModel = models.optJSONObject(0).optString("id");
            }
            String provider = entry.metadata.optString("provider");
            video = entry.metadata.optBoolean("video");
            worker = !video && entry.metadata.optBoolean("native", !provider.equals("controller-v1"));
            stem = entry.metadata.optBoolean("window");
            pcm = entry.metadata.optBoolean("pcm");
            routing = stem ? new MbxRouting(prefs,entry) : null;
            boolean pending = entry.metadata.optBoolean("rollback") &&
                    entry.revision.equals(prefs.getString("checking."+entry.id, ""));
            pendingController = pending && !entry.controller.isEmpty();
            pendingNative = pending && (worker || video);
            key = "values." + entry.grant();
            values = entry.defaults.clone();
            // Exact version for rollback, ID map for migrations. Never map by list position.
            String saved = prefs.getString(key, prefs.getString("last." + entry.id, null));
            if (saved == null) return;
            try {
                JSONObject data = ExtensionCatalog.object(saved, 8192);
                for (int i = 0; i < values.length; i++) {
                    String name = paramId(i);
                    if (data.has(name)) values[i] = ExtensionCatalog.normalized(data.get(name));
                }
            } catch (JSONException invalid) {
                System.arraycopy(entry.defaults, 0, values, 0, values.length);
            }
        }
        String paramId(int i) throws JSONException {
            return entry.metadata.getJSONArray("parameters").getJSONObject(i).getString("id");
        }
        void save() throws JSONException {
            JSONObject data = new JSONObject();
            for (int i = 0; i < values.length; i++) data.put(paramId(i), values[i]);
            prefs.edit().putString(key, data.toString()).putString("last." + entry.id, data.toString()).apply();
        }
        boolean connected() { return enabled && (video ? player.video.error().isEmpty() :
                !worker || link != null && link.audio != null); }
        void checked(boolean controller, boolean ok) {
            if (closed || !enabled || items.get(entry.id) != this ||
                    !(controller ? pendingController : pendingNative)) return;
            if (!ok) {
                disable();
                error = "新版插件未通过启动检查";
                if (loading || picking || preview != null) {
                    error += "，请手动回退版本";
                } else {
                    change("recover",this,null,null);
                }
                return;
            }
            if (controller) pendingController=false; else pendingNative=false;
            if (!pendingNative && !pendingController) {
                prefs.edit().remove("checking."+entry.id)
                        .putString("active."+entry.id,entry.revision).apply();
            }
        }
        void cancelModel() {
            if (transfer != null) transfer.cancel();
            transfer = null;
        }
        void acquireModel(JSONObject model, Uri file, boolean activate) {
            CancellationSignal signal = new CancellationSignal();
            transfer = signal;
            modelProgress = 0;
            importing = file != null;
            error = "";
            transfers.execute(() -> {
                try {
                    signal.throwIfCanceled();
                    MbxModels.install(activity, MbxModels.directory(activity, entry.id, model),
                            model, file, signal, percent -> main.post(() -> {
                                if (transfer != signal) return;
                                modelProgress = percent;
                                activity.extensionsChanged();
                            }));
                    main.post(() -> {
                        if (transfer != signal || closed || items.get(entry.id) != this) return;
                        transfer = null;
                        try { model.put("local", true); } catch (JSONException impossible) { return; }
                        if (activate && store.current(entry)) enable(true);
                        activity.extensionsChanged();
                    });
                } catch (Exception failure) {
                    main.post(() -> {
                        if (transfer != signal) return;
                        transfer = null;
                        error = file != null ? "导入失败，请选择原版 " + model.optString("filename")
                                : "下载失败，请检查网络和空间后重试，或导入本地 ONNX 文件。";
                        activity.extensionsChanged();
                    });
                }
            });
        }
        void stop() {
            cancelModel();
            if (video && enabled) player.video.set(null,null);
            enabled = false;
            modelState = "";
            Link old = link;
            link = null;
            if (old != null) old.release();
        }
        void disable() {
            prefs.edit().remove("active." + entry.id).apply();
            stop();
        }
        void enable(boolean user) {
            if (enabled || transfer != null || !store.current(entry)) return;
            JSONObject model = MbxModels.find(entry, selectedModel);
            if (model != null && !model.optBoolean("local")) {
                // Autostart must never consume data or start a provider without its model.
                if (user) acquireModel(model, null, true);
                else prefs.edit().remove("active." + entry.id).apply();
                return;
            }
            if (stem || video) for (Item other : items.values()) {
                if (other != this && other.enabled && (stem && other.stem || video && other.video)) other.disable();
            }
            enabled = true;
            error = "";
            if (worker) {
                link = new Link(this, user);
                link.bind();
            } else {
                if (video) player.video.set(entry,values.clone());
                if (!pendingNative && !pendingController)
                    prefs.edit().putString("active." + entry.id, entry.revision).apply();
            }
        }
    }

    LimExtensions(MainActivity activity, LimPlayer player) {
        this.activity = activity;
        this.player = player;
        player.video.onChanged(() -> {
            if (closed) return;
            for (Item item:items.values()) if (item.enabled && item.video && item.pendingNative) {
                if (!player.video.error().isEmpty()) item.checked(false,false);
                else if (!player.video.status().isEmpty() && !player.video.status().startsWith("正在"))
                    item.checked(false,true);
            }
            activity.extensionsChanged();
        });
        store = (MbxApplication) activity.getApplicationContext();
        prefs = activity.getSharedPreferences("mbx_session_v1", Context.MODE_PRIVATE);
        try {
            JSONArray ids = new JSONArray(prefs.getString("order", "[]"));
            for (int i = 0; i < ids.length(); i++) {
                String id = ids.getString(i);
                if (!order.contains(id)) order.add(id);
            }
        } catch (JSONException bad) { order.clear(); }
    }

    void onResume() {
        if (closed) return;
        deviceChanged();
        if (Build.VERSION.SDK_INT >= 27 && !loading && !picking && preview == null) refresh();
        activity.extensionsChanged();
    }

    @Override public void close() {
        if (closed) return;
        closed = true;
        scanner.execute(() -> {
            try { store.discardPreview(staged); } catch (IOException ignored) { }
        });
        scanner.shutdown();
        transfers.shutdownNow();
        for (Item item : items.values()) item.stop();
        items.clear();
    }

    private void refresh() {
        if (loading) { rescan = true; return; }
        loading = true;
        scanner.execute(() -> {
            ExtensionCatalog result = store.discover();
            main.post(() -> receive(result));
        });
    }

    private void receive(ExtensionCatalog result) {
        if (closed) return;
        loading = false;
        scanError = result.error;
        complete = result.complete;
        unavailable = new JSONArray(result.unavailable);
        Map<String, Item> next = new LinkedHashMap<>();
        for (ExtensionCatalog.Entry entry : result.entries) {
            Item previous = items.get(entry.id);
            if (previous != null && previous.entry.revision.equals(entry.revision)) {
                next.put(entry.id, previous);
            } else next.put(entry.id, new Item(entry));
        }
        for (Item old : items.values()) if (next.get(old.entry.id) != old) old.stop();
        items.clear();
        items.putAll(next);
        order.retainAll(items.keySet());
        for (Item item : items.values()) {
            if (item.pcm && !order.contains(item.entry.id)) order.add(item.entry.id);
            if (item.entry.revision.equals(prefs.getString("active." + item.entry.id, ""))) item.enable(false);
        }
        scanned = true;
        publish();
        if (rescan) { rescan = false; refresh(); }
        activity.extensionsChanged();
    }

    private void publish() {
        ExtensionAudio stem = null;
        ArrayList<ExtensionAudio> pcm = new ArrayList<>();
        for (Item v : items.values()) if (v.stem && v.connected()) stem = v.link.audio;
        for (String id : order) {
            Item v = items.get(id);
            if (v != null && v.pcm && v.connected()) pcm.add(v.link.audio);
        }
        player.setExtensions(stem, pcm.toArray(new ExtensionAudio[0]));
    }

    boolean onActivityResult(int code, int result, Intent data) {
        if (code == PICK_MODEL && pickingModel != null) {
            Item item = pickingModel;
            pickingModel = null;
            picking = false;
            if (closed || result != Activity.RESULT_OK || items.get(item.entry.id) != item) return true;
            Uri file = data == null ? null : data.getData();
            JSONObject model = MbxModels.find(item.entry, item.selectedModel);
            if (model != null && file != null && "content".equals(file.getScheme()))
                item.acquireModel(model, file, false);
            else item.error = "请选择本地 ONNX 文件";
            activity.extensionsChanged();
            return true;
        }
        if (code != PICK_MBX || !picking) return false;
        picking = false;
        if (closed || result != Activity.RESULT_OK) return true;
        Uri uri = data == null ? null : data.getData();
        if (uri == null || !"content".equals(uri.getScheme())) {
            scanError = "请选择本地 .mbx 文件";
        } else {
            loading = true;
            scanError = "";
            scanner.execute(() -> {
                try {
                    MbxApplication.Preview next = store.inspect(uri);
                    staged = next;
                    main.post(() -> {
                        if (closed) return;
                        loading = false;
                        preview = next;
                        candidate = uri;
                        activity.extensionsChanged();
                    });
                } catch (Exception invalid) {
                    main.post(() -> {
                        if (closed) return;
                        loading = false;
                        scanError = "无法导入，请检查文件格式、签名和剩余空间。已有版本未改变。";
                        activity.extensionsChanged();
                    });
                }
            });
        }
        activity.extensionsChanged();
        return true;
    }

    private String install(String method, JSONObject args) throws JSONException {
        if (loading || picking) return "正在处理其他插件操作";
        if ("import".equals(method)) {
            if (preview != null) return "请先确认或取消待导入的插件";
            Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                    .setType("*/*").putExtra(Intent.EXTRA_LOCAL_ONLY, true);
            activity.startActivityForResult(pick, PICK_MBX);
            picking = true;
            return "";
        }
        if (preview == null || !preview.revision.equals(args.optString("revision"))) return STALE;
        MbxApplication.Preview file = preview;
        Uri uri = candidate;
        preview = null;
        candidate = null;
        if ("discard".equals(method)) {
            scanner.execute(() -> { try { store.discardPreview(file); } catch (Exception ignored) {} });
            return "";
        }
        return change("install", items.get(file.metadata.getString("id")), uri, file);
    }

    private String change(String op, Item previous, Uri uri, MbxApplication.Preview file) {
        if (loading || picking || preview != null) return "请先完成当前插件操作";
        loading = true;
        boolean resume = previous != null && previous.enabled;
        if (previous != null) {
            previous.disable();
            // Invalidate the controller before allowing its files to be replaced.
            activity.extensionsChanged();
        }
        scanner.execute(() -> {
            boolean success = false;
            try {
                if (file != null) store.install(uri, file.revision, file.signerChanged);
                else if (op.equals("rollback") || op.equals("recover")) store.rollback(previous.entry);
                else store.remove(previous.entry);
                success = true;
            } catch (Exception failure) {
                // Provider URIs, internal paths and exception details do not cross the bridge.
            }
            ExtensionCatalog result = store.discover();
            boolean applied = success;
            main.post(() -> {
                if (closed) return;
                if (applied && previous != null) {
                    String key = "checking."+previous.entry.id;
                    if (file != null && !file.revision.equals(previous.entry.revision)) {
                        prefs.edit().putString(key,file.revision).apply();
                    } else if (file == null) prefs.edit().remove(key).apply();
                }
                if (applied && op.equals("remove")) {
                    String id = previous.entry.id;
                    SharedPreferences.Editor edit = prefs.edit().remove("last." + id).remove("scenes." + id).remove("checking." + id);
                    for (String k : prefs.getAll().keySet())
                        if (k.startsWith("values." + id + "@")) edit.remove(k);
                    edit.apply();
                }
                if (applied && op.equals("recover")) result.error = "新版本启动失败，已回退。请重新确认启用。";
                if (!applied) {
                    result.error = "插件变更未完成，保留原版本";
                    if (resume) prefs.edit().putString("active." + previous.entry.id,
                            previous.entry.revision).apply();
                }
                rescan = false;
                receive(result);
            });
        });
        return "";
    }

    private static String fail(String why) { return "{\"error\":" + JSONObject.quote(why) + "}"; }

    String command(String method, String payload) {
        boolean script = method.equals("panel") || method.equals("controller");
        if (closed || Build.VERSION.SDK_INT < 27) {
            String reason = closed ? "插件管理已关闭" : "应用内插件需要 Android 8.1 或更高版本";
            return script ? fail(reason) : state(reason);
        }
        try {
            if (method.equals("state")) return state("");
            if (method.equals("refresh")) { if (preview == null) refresh(); return state(""); }
            JSONObject args = ExtensionCatalog.object(payload, 65536);
            if (method.equals("import") || method.equals("install") || method.equals("discard"))
                return state(install(method, args));
            Item item = items.get(args.optString("id"));
            if (item == null || !item.entry.revision.equals(args.optString("revision"))
                    || !store.current(item.entry)) return script ? fail(STALE) : state(STALE);
            if (script) {
                if (!item.enabled) return fail("请先确认启用插件");
                String data = method.equals("controller") ? item.entry.controller : item.entry.script;
                return "{\"script\":" + JSONObject.quote(data) + "}";
            }
            if (method.equals("remove") || method.equals("rollback"))
                return state(change(method, item, null, null));
            return state(apply(method, item, args));
        } catch (JSONException | RuntimeException invalid) {
            return script ? fail("无法读取插件脚本") : state("插件请求无效");
        }
    }

    @TargetApi(27)
    private String apply(String method, Item item, JSONObject args) throws JSONException {
        if (method.equals("modelCancel")) { item.cancelModel(); return ""; }
        if (method.startsWith("model")) {
            if (loading || picking || preview != null || item.enabled || item.transfer != null)
                return "请先停用插件或完成当前操作";
            String id = args.optString("model");
            JSONObject model = MbxModels.find(item.entry, id);
            if (model == null) return "模型不存在";
            item.error = "";
            if (method.equals("modelSelect")) {
                item.selectedModel = id;
                prefs.edit().putString("model." + item.entry.id, id).apply();
            } else if (!item.selectedModel.equals(id)) return "模型已切换";
            else if (method.equals("modelImport") && !model.optBoolean("local")) {
                Intent pick = new Intent(Intent.ACTION_OPEN_DOCUMENT).addCategory(Intent.CATEGORY_OPENABLE)
                        .setType("*/*").putExtra(Intent.EXTRA_LOCAL_ONLY, true);
                activity.startActivityForResult(pick, PICK_MODEL);
                pickingModel = item;
                picking = true;
            } else if (method.equals("modelRemove") && model.optBoolean("local")) {
                try {
                    MbxStore.deleteTree(MbxModels.directory(activity, item.entry.id, model));
                    model.put("local", false);
                } catch (IOException failed) { return "无法移除模型"; }
            } else return "模型状态已变化";
            return "";
        }
        if (method.equals("enable")) {
            if (loading || picking || preview != null) return "请先完成当前插件操作";
            item.enable(true);
            return item.enabled || item.transfer != null ? "" : item.error;
        }
        if (method.equals("disable")) { item.disable(); item.error = ""; return ""; }
        if (!item.enabled) return "请先确认启用插件";
        if (method.equals("controllerChecked")) {
            item.checked(true, args.optBoolean("ok"));
            return "";
        }
        if (method.equals("set")) {
            if (!(args.opt("index") instanceof Number n) || n.doubleValue() != n.intValue()
                    || n.intValue() < 0 || n.intValue() >= item.values.length) return "参数序号无效";
            float value = ExtensionCatalog.normalized(args.opt("value"));
            if (item.values[n.intValue()] == value) return "";
            item.values[n.intValue()] = value;
            item.save();
            if (item.video) player.video.set(item.entry,item.values.clone());
            if (item.link != null && item.link.audio != null) item.link.audio.parameters(item.values);
            return "";
        }
        if (method.equals("graph") && item.routing != null) {
            String error = item.routing.apply(args,item.values);
            if (error.isEmpty()) {
                item.save();
                if (item.link != null && item.link.audio != null) {
                    item.link.audio.route(item.values, item.routing.graph);
                }
            }
            return error;
        }
        if (method.equals("move") && item.pcm) {
            int i = order.indexOf(item.entry.id);
            int to = i + args.optInt("delta");
            if (i < 0 || to < 0 || to >= order.size() || Math.abs(i - to) != 1) return "顺序未变";
            Collections.swap(order, i, to);
            prefs.edit().putString("order",new JSONArray(order).toString()).apply();
            publish();
            return "";
        }
        Link link = item.link;
        if (link == null || link.audio == null) return "插件服务未连接";
        if (method.equals("cancel")) { link.cancel(); return ""; }
        if (!method.equals("run")) return "未知插件请求";
        if (item.running) return "已有任务正在运行";
        String id = args.optString("task");
        if (!item.entry.tasks.contains(id)) return "任务不存在";
        link.start(id);
        return "";
    }

    private String state(String error) {
        try {
            if (android.os.SystemClock.elapsedRealtime() - lastMemoryRead > 30000) deviceChanged();
            JSONArray all = new JSONArray();
            for (Item item : items.values()) {
                boolean connected = item.connected();
                JSONObject idle = new JSONObject().put("frames",0).put("changed",0)
                        .put("errors",0).put("ready",connected && !item.worker);
                JSONObject stats = connected && item.worker ? item.link.stats(idle) : idle;
                if (item.stem && item.enabled && !item.modelState.isEmpty() && !stats.has("windowState"))
                    stats.put("modelState",item.modelState);
                if (item.video) item.entry.metadata.put("videoStatus",item.enabled ? player.video.status() : "");
                if (item.routing != null) item.entry.metadata.put("graph", item.routing.state());
                if (!item.selectedModel.isEmpty()) item.entry.metadata.put("selectedModel",item.selectedModel)
                        .put("modelProgress",item.transfer == null ? null : Integer.valueOf(item.modelProgress))
                        .put("modelImport",item.importing);
                all.put(item.entry.metadata.put("values",new JSONArray(item.values))
                        .put("order",item.pcm ? order.indexOf(item.entry.id) : -1)
                        .put("pendingController",item.pendingController)
                        .put("enabled",item.enabled).put("connected",connected)
                        .put("running",item.running).put("task",item.task)
                        .put("stats",stats).put("error",item.video && item.enabled ? player.video.error() : item.error));
            }
            JSONObject state = new JSONObject().put("items",all).put("loading",loading)
                    .put("scanned", scanned).put("complete",complete).put("unavailable",unavailable).put("mbx",true).put("device",device)
                    .put("error",error.isEmpty() ? scanError : error);
            if (preview != null) state.put("preview",preview.metadata
                    .put("signerChanged",preview.signerChanged).put("revision",preview.revision));
            return state.toString();
        } catch (JSONException invalid) { return fail("插件状态异常"); }
    }

    // Each bind gets a distinct callback object. Delayed Binder, audio and
    // task callbacks must match this exact generation even for the same revision.
    @TargetApi(27)
    private final class Link implements ServiceConnection, IBinder.DeathRecipient {
        final Item item;
        final Runnable timeout = () -> failed("插件服务连接超时");
        IBinder binder;
        ExtensionAudio audio;
        boolean binding;
        long job;

        final boolean warm;
        Link(Item item, boolean user) { this.item = item; warm = user && item.stem; }

        void bind() {
            Intent intent = new Intent(ExtensionCatalog.ACTION).setComponent(item.entry.service)
                    .setData(Uri.parse("mbx://plugin/" + item.entry.revision + "/" + UUID.randomUUID()))
                    .putExtra("mbx_id", item.entry.id).putExtra("mbx_rev", item.entry.revision)
                    .putExtra("mbx_model",item.selectedModel);
            try {
                binding = true;
                if (!activity.bindService(intent, this, Context.BIND_AUTO_CREATE
                        | Context.BIND_ADJUST_WITH_ACTIVITY | Context.BIND_IMPORTANT)) {
                    failed("无法连接插件");
                    return;
                }
                main.postDelayed(timeout, 10_000);
            } catch (RuntimeException denied) { failed("无法启动插件进程"); }
        }

        private void unbind() {
            if (!binding) return;
            binding = false;
            try { activity.unbindService(this); }
            catch (IllegalArgumentException ignored) { /* Failed before binding. */ }
        }

        @Override public void onServiceConnected(ComponentName name, IBinder remote) {
            if (item.link != this || !binding || binder != null) return;
            main.removeCallbacks(timeout);
            if (!item.entry.service.equals(name) || !store.current(item.entry)) {
                item.disable();
                item.error = STALE;
                activity.extensionsChanged();
                return;
            }
            try {
                binder = remote;
                binder.linkToDeath(this, 0);
                ExtensionAudio next = new ExtensionAudio(remote, item.values.clone(),
                        error -> activity.runOnUiThread(() -> failed(error)));
                if (item.link != this) { next.close(); return; }
                if (item.routing != null) next.route(item.values, item.routing.graph);
                audio = next;
                if (warm || item.pendingNative) {
                    if (item.stem) item.modelState = "正在预热模型，播放保持原音";
                    next.checkStartup(item.stem, ok -> main.post(() -> {
                        if (item.link != this || !item.enabled) return;
                        if (item.stem) item.modelState = ok ? "模型已就绪" : "模型未就绪，播放时将重试";
                        item.checked(false,ok);
                        activity.extensionsChanged();
                    }));
                }
                if (!item.pendingNative && !item.pendingController)
                    prefs.edit().putString("active." + item.entry.id, item.entry.revision).apply();
                publish();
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
            if (item.link != this) return;
            // A failed or dead processor must not be silently reconnected by
            // a rescan. Leave retry under the user's control, also after a stall.
            if (item.pendingNative) {
                item.checked(false,false);
                activity.extensionsChanged();
                return;
            }
            item.disable();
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
                    if (item.link != this || job != ticket || !item.running) return;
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
                    ExtensionAudio old = audio;
                    audio = null;
                    publish();
                    old.close();
                }
            } finally {
                unbind();
            }
        }
    }
}
