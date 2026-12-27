package com.miaobili.lim;

import android.app.Application;
import android.content.ComponentName;
import android.content.pm.ApplicationInfo;
import android.net.Uri;
import android.util.Log;

import com.miaobili.lim.MbxStore.Ref;
import com.miaobili.lim.MbxStore.Slot;

import org.json.JSONObject;
import org.json.JSONArray;

import java.io.IOException;
import java.io.InputStream;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.ArrayList;
import java.util.Arrays;
import java.util.Collections;
import java.util.Comparator;
import java.util.HashMap;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;

/** The in-app catalog is the only writer. All disk work runs on the scanner or worker. */
public final class MbxApplication extends Application implements ExtensionCatalog.Source {
    private final Map<String, String> official = new HashMap<>();
    private final Map<String, Map<String, String>> dependencies = new HashMap<>();
    private volatile Map<String, String> current = Collections.emptyMap();
    private boolean initialized, checkedInbox, dependencyIndexReady;
    private Candidate pending;
    private Uri pendingUri;

    private MbxStore store() {
        return new MbxStore(getNoBackupFilesDir().toPath(), getCacheDir().toPath());
    }

    static final class Bundle {
        final MbxApplication app;
        final Path path;
        final ExtensionCatalog.Entry entry;
        final String[] preload;
        final boolean presets;
        final String provider, controller;
        final JSONObject manifest;
        final Map<String, String> dependencies;

        Bundle(MbxApplication app, Path root, Ref ref, MbxStoreArchive.Integrity integrity)
                throws Exception {
            this.app = app;
            path = root;
            ref.verify(integrity);
            manifest = ExtensionCatalog.object(MbxStoreArchive.text(root.resolve("plugin.json"), 16384), 16384);
            if (!(manifest.opt("id") instanceof String id) || !MbxStore.ID.matcher(id).matches()
                    || !(manifest.opt("version") instanceof String version)
                    || !version.matches("[a-zA-Z0-9._+-]{1,64}")) throw new IOException("插件标识或版本无效");
            // The signed manifest itself names its key. Losing just the signature
            // envelope cannot silently turn a release into a development package.
            if (manifest.has("signing") || !ref.signer.isEmpty()) {
                JSONObject signing = manifest.getJSONObject("signing");
                if (ref.signer.isEmpty() || !ref.signer.equals(signing.getString("keySha256"))
                        || !"SHA256withRSA".equals(signing.getString("algorithm")))
                    throw new IOException("插件签名信息不匹配");
            }
            String panel = script(root, manifest, "panel", "panel.js");
            String main = script(root, manifest, "main", "main.js");
            JSONArray interfaces = manifest.has("native") ? manifest.getJSONObject("native").getJSONArray("interfaces") : new JSONArray();
            boolean service = false;
            for (int i=0;i<interfaces.length();i++) service |= "mbx.service".equals(interfaces.getString(i));
            controller = service && main.isEmpty() ? "globalThis.__mbxActivate=()=>{}" : main;
            MbxStoreNative api = new MbxStoreNative(manifest, root, integrity);
            if (api.preload.length == 0 && controller.isEmpty() && !api.provider.equals("audio.effect")) throw new IOException("缺少插件控制器或原生入口");
            preload = api.preload;
            presets = api.presets;
            provider = api.provider;
            dependencies = api.dependencies;
            entry = new ExtensionCatalog.Entry(new ComponentName(app, MbxService.class),
                    id, ref.revision, version, manifest, panel);
            MbxStoreCapabilities.check(manifest, entry.metadata, provider);
            entry.controller = controller;
            if (provider.equals("audio.effect")) entry.metadata
                    .put("effectFile",root.resolve("assets/classes.dex").toString())
                    .put("effect",manifest.getJSONObject("effect"));
            for (String key:new String[]{"presets","graphPresets"}) if (manifest.has(key))
                entry.metadata.put(key,manifest.getJSONArray(key));
            if (service) entry.metadata.put("nativeService",new JSONObject()
                    .put("assets",root.resolve("assets").toString()).put("libraries",new JSONArray(preload)));
            if (manifest.has("native")) entry.metadata.put("interfaces", manifest.getJSONObject("native").getJSONArray("interfaces"));
            entry.metadata.put("provider", provider).put("kind", api.kind)
                    .put("mixPresets",presets).put("native", preload.length > 0 || provider.equals("audio.effect")).put("controller", !controller.isEmpty())
                    .put("window", api.window).put("pcm", api.pcm).put("video", api.kind.equals("video"))
                    .put("signed", !ref.signer.isEmpty()).put("signer", ref.signer)
                    .put("sizeBytes", ref.size);
        }

        private static String script(Path root, JSONObject manifest, String key, String name) throws Exception {
            boolean declared = manifest.has(key);
            if (declared && !name.equals(manifest.opt(key))) throw new IOException("插件脚本路径无效");
            Path file = root.resolve(name);
            if (!declared && !Files.exists(file)) return "";
            String script = MbxStoreArchive.text(file, 262144);
            if (script.trim().isEmpty() || script.indexOf(0) >= 0) throw new IOException("插件脚本无效");
            return script;
        }

        Bundle describe(Slot slot) throws Exception {
            boolean fromApk = slot.builtin != null && slot.builtin.revision.equals(entry.revision);
            if (manifest.has("models"))
                MbxModels.describe(app, entry, manifest.getJSONArray("models"));
            entry.metadata.put("bundled", fromApk).put("hasBuiltin", slot.builtin != null)
                    .put("rollback", slot.active.revision.equals(entry.revision) && slot.fallback() != null);
            return this;
        }
    }

    static final class Preview {
        final JSONObject metadata;
        final String revision;
        final boolean signerChanged;
        private final Object ticket;

        Preview(Candidate candidate, Slot before) throws Exception {
            ticket = candidate.ticket;
            revision = candidate.ref.revision;
            signerChanged = candidate.changesSigner(before);
            metadata = new JSONObject(candidate.bundle.entry.metadata.toString());
            metadata.put("signerChanged", signerChanged).put("update", before != null);
        }
    }

    private static final class Candidate {
        final Object ticket = new Object();
        final Ref ref;
        final Bundle bundle;
        final String id;
        String baseRevision = "";

        Candidate(Ref ref, Bundle bundle) {
            this.ref = ref;
            this.bundle = bundle;
            id = bundle.entry.id;
        }

        boolean changesSigner(Slot installed) {
            return installed != null && installed.builtin == null && !ref.signer.equals(installed.active.signer);
        }

        void close() throws IOException { MbxStore.deleteTree(bundle.path); }
    }

    private Candidate unpack(InputStream stream, String expected) throws Exception {
        MbxStore db = store();
        Path stage = db.stage();
        Path file = stage.resolve(".source");
        boolean kept = false;
        try {
            String revision = MbxStoreArchive.copy(stream, file);
            if (expected != null && !revision.equals(expected)) throw new IOException("安装包摘要不符");
            long size = Files.size(file);
            MbxStoreArchive.unpack(file, stage);
            Files.delete(file);
            MbxStoreArchive.Integrity integrity = MbxStoreArchive.verify(stage);
            Ref ref = new Ref(revision, integrity.content, integrity.signer, size);
            Candidate candidate = new Candidate(ref, new Bundle(this, stage, ref, integrity));
            kept = true;
            return candidate;
        } finally {
            if (!kept) MbxStore.deleteTree(stage);
        }
    }

    private Bundle read(String id, Ref ref) throws Exception {
        Path root = store().folder(id).resolve(ref.revision);
        Bundle bundle = new Bundle(this, root, ref, MbxStoreArchive.verify(root));
        if (!bundle.entry.id.equals(id)) throw new IOException("插件标识已变化");
        return bundle;
    }

    // No implicit "latest" lookup in the worker. A running session can keep its
    // own revision during a safe handoff, including the old installed version.
    synchronized Bundle resolve(String id, String revision) throws Exception {
        Slot slot = store().read(id);
        Ref ref = slot == null ? null : slot.revision(revision);
        if (ref == null) throw new IOException("此插件版本已失效");
        return read(id, ref).describe(slot);
    }

    // Compatibility with the original single-window lab adapter.
    synchronized Bundle active() throws Exception {
        for (String id : store().ids()) {
            Slot slot = store().read(id);
            Bundle b = read(id, slot.active).describe(slot);
            if (b.entry.metadata.optBoolean("window")) return b;
        }
        return null;
    }

    private String assetHash(String path) throws Exception {
        try (InputStream in = getAssets().open(path)) {
            StringBuilder hash = new StringBuilder();
            for (int b; (b = in.read()) != -1; ) {
                if (hash.length() >= 66) throw new IOException("无效的内置摘要");
                hash.append((char) b);
            }
            String value = hash.toString().trim();
            if (!MbxStore.SHA.matcher(value).matches()) throw new IOException("无效的内置摘要");
            return value;
        }
    }

    private void builtin(String asset, String expected, Set<String> files, Map<String, String> byDigest)
            throws Exception {
        MbxStore db = store();
        // The APK digest is trusted. Avoid copying and expanding large bundled
        // models again on every process launch. A damaged installed copy is rebuilt.
        if (expected != null && byDigest.containsKey(expected)) {
            String id = byDigest.get(expected);
            Slot slot = db.read(id);
            if (slot != null && slot.builtin != null && slot.builtin.revision.equals(expected)) {
                try {
                    read(id, slot.builtin);
                    String key = keyForAsset(id, slot.builtin, files);
                    if (authorized(slot.active, slot.builtin, key)
                            && (slot.previous == null || authorized(slot.previous, slot.builtin, key))) {
                        official.put(id, key);
                        return;
                    }
                } catch (IOException damaged) {
                    if (Thread.currentThread().isInterrupted()) throw damaged;
                }
            }
        }
        Candidate c;
        try (InputStream in = getAssets().open(asset)) { c = unpack(in, expected); }
        try {
            String key = keyForAsset(c.id, c.ref, files);
            Slot old;
            try { old = db.read(c.id); }
            catch (Exception invalid) {
                // An authentic APK copy can repair a broken version pointer.
                // Never trust an external payload for this recovery.
                old = null;
            }
            if (official.containsKey(c.id)) {
                if (old != null && c.ref.same(old.builtin)) return;
                throw new IOException("内置插件 ID 重复");
            }
            official.put(c.id, key);
            byDigest.put(c.ref.revision, c.id);
            Slot next = new Slot(c.ref, null, c.ref);
            // Preserve an authorized manual upgrade across APK restarts. Never
            // let a previously installed third-party package claim a new builtin ID.
            if (old != null && !old.bundled() && authorized(old.active, c.ref, key)) {
                Ref previous = old.previous;
                if (previous == null || previous.same(old.builtin) || !authorized(previous, c.ref, key))
                    previous = c.ref;
                next = new Slot(old.active, previous, c.ref);
            }
            db.promote(c.id, c.ref, c.bundle.path, next);
        } finally { c.close(); }
    }

    private String keyForAsset(String id, Ref builtin, Set<String> files) throws Exception {
        String receipt = id + ".key.sha256";
        if (!files.contains(receipt)) return builtin.signer;
        String key = assetHash("mbx/" + receipt);
        if (!builtin.signer.isEmpty() && !key.equals(builtin.signer)) throw new IOException("内置插件签名不符");
        return key;
    }

    private static boolean authorized(Ref ref, Ref builtin, String key) {
        return ref.same(builtin) || (key != null && !key.isEmpty() && key.equals(ref.signer));
    }

    private void initialize() throws Exception {
        if (initialized) return;
        MbxStore db = store();
        db.cleanStaging();
        official.clear();
        Map<String, String> byDigest = new HashMap<>();
        for (String id : db.ids()) {
            try {
                Slot slot = db.read(id);
                if (slot.builtin != null) byDigest.put(slot.builtin.revision, id);
            } catch (Exception invalid) { /* Report an unreadable slot independently during discovery. */ }
        }
        String[] rootAssets = getAssets().list("");
        Set<String> top = rootAssets == null ? Collections.emptySet() : new HashSet<>(Arrays.asList(rootAssets));
        String[] bundledFiles = top.contains("mbx") ? getAssets().list("mbx") : null;
        List<String> extras = bundledFiles == null ? new ArrayList<>() : new ArrayList<>(Arrays.asList(bundledFiles));
        Collections.sort(extras);
        Set<String> files = new HashSet<>(extras);
        if (top.contains("builtin.mbx"))
            builtin("builtin.mbx", assetHash("builtin.sha256"), files, byDigest);
        for (String name : extras) {
            if (!name.endsWith(".mbx")) continue;
            String receipt = name.substring(0, name.length() - 4) + ".sha256";
            if (files.contains(name + ".sha256")) receipt = name + ".sha256";
            String expected = files.contains(receipt) ? assetHash("mbx/" + receipt) : null;
            // Extra APK assets do not require sidecars. Hash the stream directly
            // on subsequent launches instead of allocating a second private copy.
            if (expected == null && !byDigest.isEmpty()) {
                try (InputStream in = getAssets().open("mbx/" + name)) {
                    expected = MbxStoreArchive.digest(in);
                }
            }
            builtin("mbx/" + name, expected, files, byDigest);
        }
        initialized = true;
    }

    private Slot checkCandidate(Candidate c) throws Exception {
        Slot old = store().read(c.id);
        if (official.containsKey(c.id) && (old == null || old.builtin == null))
            throw new IOException("内置插件记录不完整，请重新启动后重试");
        if (old != null && old.builtin != null && !authorized(c.ref, old.builtin, official.get(c.id)))
            throw new IOException("内置插件只接受官方签名更新");
        if (!c.bundle.dependencies.isEmpty() && !dependencyIndexReady) {
            // An install may arrive without a preceding catalog scan.
            for (String id : store().ids()) {
                if (id.equals(c.id)) continue;
                Slot slot = store().read(id);
                if (slot != null) dependencies.put(id, read(id, slot.active).dependencies);
            }
        }
        for (var other : dependencies.entrySet()) {
            if (other.getKey().equals(c.id)) continue;
            for (var lib : c.bundle.dependencies.entrySet()) {
                String installed = other.getValue().get(lib.getKey());
                if (installed != null && !installed.equals(lib.getValue()))
                    throw new IOException("原生依赖版本冲突，请先移除不兼容的插件");
            }
        }
        return old;
    }

    synchronized Preview inspect(Uri uri) throws Exception {
        initialize();
        discardPreview();
        if (uri == null || !"content".equals(uri.getScheme())) throw new IOException("请使用系统文件选择器");
        try {
            try (InputStream in = getContentResolver().openInputStream(uri)) { pending = unpack(in, null); }
            Slot old = checkCandidate(pending);
            pending.baseRevision = old == null ? "" : old.active.revision;
            pending.bundle.describe(old == null ? new Slot(pending.ref, null, null) : old.update(pending.ref));
            pendingUri = uri;
            return new Preview(pending, old);
        } catch (Exception invalid) {
            discardPreview();
            throw invalid;
        }
    }

    synchronized void discardPreview(Preview owner) throws IOException {
        if (owner != null && pending != null && owner.ticket == pending.ticket) discardPreview();
    }

    synchronized void discardPreview() throws IOException {
        Candidate old = pending;
        pending = null;
        pendingUri = null;
        if (old != null) old.close();
    }

    private void commit(Candidate c, boolean acceptSignerChange) throws Exception {
        Slot before = checkCandidate(c);
        String revision = before == null ? "" : before.active.revision;
        if (!revision.equals(c.baseRevision)) throw new IOException("插件已变化，请重新确认");
        if (c.changesSigner(before) && !acceptSignerChange) throw new IOException("作者签名已变化，请重新确认");
        // Check the private staged tree once more at the user-confirmation boundary.
        c.ref.verify(MbxStoreArchive.verify(c.bundle.path));
        Slot next = before == null ? new Slot(c.ref, null, null) : before.update(c.ref);
        if (next.bundled()) next = new Slot(c.ref, null, c.ref);
        store().promote(c.id, c.ref, c.bundle.path, next);
        changed(c.id, next, c.bundle);
    }

    synchronized void install(Uri uri, String expectedRevision, boolean acceptSignerChange) throws Exception {
        if (pending == null || pendingUri == null || !pendingUri.equals(uri)
                || !pending.ref.revision.equals(expectedRevision))
            throw new IOException("请选择并确认要安装的版本");
        try { commit(pending, acceptSignerChange); }
        finally { discardPreview(); }
    }

    @Override public synchronized void install(Uri uri) throws Exception {
        Preview preview = inspect(uri);
        install(uri, preview.revision, false);
    }

    private Slot requireCurrent(ExtensionCatalog.Entry entry) throws Exception {
        Slot slot = store().read(entry.id);
        if (slot == null || !slot.active.revision.equals(entry.revision)) throw new IOException("插件已变化");
        return slot;
    }

    synchronized void rollback(ExtensionCatalog.Entry entry) throws Exception {
        Bundle previous = restore(entry.id, requireCurrent(entry));
        changed(entry.id, store().read(entry.id), previous);
    }

    private Bundle restore(String id, Slot failed) throws Exception {
        Slot next = failed.fallback();
        while (next != null) {
            Bundle candidate;
            try { candidate = read(id, next.active); }
            catch (Exception invalid) {
                if (Thread.currentThread().isInterrupted()) throw invalid;
                next = next.fallback();
                continue;
            }
            store().publish(id, next);
            return candidate;
        }
        throw new IOException("没有可回退的完整版本");
    }

    @Override public synchronized void remove(ExtensionCatalog.Entry entry) throws Exception {
        Slot slot = requireCurrent(entry);
        if (slot.bundled()) throw new IOException("内置插件只能停用");
        Slot next = slot.builtin == null ? null : new Slot(slot.builtin, null, slot.builtin);
        Bundle restored = next == null ? null : read(entry.id, next.active);
        store().publish(entry.id, next);
        changed(entry.id, next, restored);
    }

    private void changed(String id, Slot slot, Bundle bundle) {
        Map<String, String> grants = new HashMap<>(current);
        if (slot == null) {
            grants.remove(id);
            dependencies.remove(id);
        } else {
            grants.put(id, slot.active.revision);
            dependencies.put(id, bundle.dependencies);
        }
        current = grants;
    }

    // The optional run-as inbox is confined to debuggable builds. It shares all
    // signature checks with SAF and cannot silently approve a changed signer.
    private void debugInbox() throws Exception {
        if (checkedInbox || (getApplicationInfo().flags & ApplicationInfo.FLAG_DEBUGGABLE) == 0) return;
        checkedInbox = true;
        debugImport("import");
        try (java.nio.file.DirectoryStream<Path> files =
                     Files.newDirectoryStream(getFilesDir().toPath(), "import-*.sha256")) {
            for (Path receipt : files) {
                String name = receipt.getFileName().toString();
                if (name.matches("import-[0-9]+[.]sha256"))
                    debugImport(name.substring(0, name.length() - 7));
            }
        }
    }

    private void debugImport(String base) throws Exception {
        Path receipt = getFilesDir().toPath().resolve(base + ".sha256");
        if (!Files.exists(receipt)) return;
        Path archive = getFilesDir().toPath().resolve(base + ".mbx");
        Candidate c;
        try (InputStream in = Files.newInputStream(archive)) {
            c = unpack(in, MbxStoreArchive.text(receipt, 66).trim());
        }
        try {
            Slot old = checkCandidate(c);
            c.baseRevision = old == null ? "" : old.active.revision;
            commit(c, false);
            Files.deleteIfExists(receipt);
            Files.deleteIfExists(archive);
        } finally { c.close(); }
    }

    @Override public synchronized ExtensionCatalog discover() {
        ExtensionCatalog result = new ExtensionCatalog();
        MbxStore db = store();
        Map<String, String> grants = new HashMap<>();
        try {
            try {
                initialize();
                debugInbox();
            } catch (Exception invalid) {
                // The APK trust index is required for new writes. A failed import
                // must not hide unrelated, previously verified installed records.
                result.error = "插件校验未通过，保留已安装版本";
            }
            dependencies.clear();
            for (String id : db.ids()) {
                try {
                    Slot slot = db.read(id);
                    Bundle b;
                    try { b = read(id, slot.active); }
                    catch (Exception broken) {
                        if (Thread.currentThread().isInterrupted()) throw broken;
                        b = restore(id, slot);
                        slot = db.read(id);
                        result.error = "插件完整性校验失败，已恢复上一可用版本";
                    }
                    result.entries.add(b.describe(slot).entry);
                    grants.put(id, slot.active.revision);
                    dependencies.put(id, b.dependencies);
                } catch (Exception invalid) {
                    result.unavailable.add(id);
                    result.error = "有插件无法通过校验，其他插件仍可使用";
                }
            }
            result.complete = dependencyIndexReady = !Thread.currentThread().isInterrupted();
            result.entries.sort(Comparator.comparingInt(entry ->
                    entry.metadata.optBoolean("bundled") ? 0 : 1));
        } catch (Exception invalid) {
            Log.w("MBX.Store", "catalog unavailable");
            result.error = "无法读取内置插件或安装记录";
        }
        if (!Thread.currentThread().isInterrupted()) current = grants;
        return result;
    }

    @Override public boolean current(ExtensionCatalog.Entry entry) {
        return entry != null && entry.revision.equals(current.get(entry.id));
    }
}
