package com.miaobili.lim;

import android.net.Uri;

import org.json.JSONObject;

import java.io.IOException;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.Arrays;

public final class StoreTest {
    private static final Path root = Path.of(System.getProperty("mbx.test.dir"));
    private static final String builtin = "dev.miaobili.separation", user = "lab.external";
    private static int checks;
    private static MbxApplication app = new MbxApplication();

    private static Uri uri(String name) { return Uri.parse(root.resolve(name + ".mbx").toString()); }

    private static void check(boolean truth, String message) {
        if (!truth) throw new AssertionError(message);
        checks++;
    }

    private interface Job { void run() throws Exception; }
    private static void rejected(Job job, String why) throws Exception {
        try { job.run(); }
        catch (Exception expected) { checks++; return; }
        throw new AssertionError("accepted " + why);
    }

    private static ExtensionCatalog.Entry entry(String id) {
        ExtensionCatalog catalog = app.discover();
        for (ExtensionCatalog.Entry e : catalog.entries) if (id.equals(e.id)) return e;
        throw new AssertionError("Missing " + id + " " + catalog.error);
    }

    private static void install(String name) throws Exception { app.install(uri(name)); }

    private static void offlineModels() throws Exception {
        byte[] source = {7, 11, 31};
        JSONObject spec = new JSONObject().put("id", "offline-test").put("size_bytes", source.length)
                .put("sha256", MbxStoreArchive.hex(java.security.MessageDigest.getInstance("SHA-256").digest(source)));
        Path file = root.resolve("offline.onnx");
        Uri uri = Uri.parse(file.toString());
        Path folder = MbxModels.directory(app, builtin, spec);
        android.os.CancellationSignal signal = new android.os.CancellationSignal();
        for (byte[] wrong : new byte[][]{{7}, {7, 11, 31, 0}, {7, 11, 30}}) {
            Files.write(file, wrong);
            rejected(() -> MbxModels.install(app, folder, spec, uri, signal, p -> {}), "invalid import");
            try (var files = Files.list(folder)) {
                check(files.findAny().isEmpty(), "failed import left files");
            }
        }
        Files.write(file, source);
        rejected(() -> MbxModels.install(app, folder, spec, uri, signal, p -> signal.cancel()), "cancelled import");
        check(!MbxModels.local(folder), "partial model visible");
        MbxModels.install(app, folder, spec, uri, new android.os.CancellationSignal(), p -> {});
        check(MbxModels.local(folder) && Arrays.equals(source, Files.readAllBytes(folder.resolve("source"))),
                "download is ready for offline conversion");
        Files.move(folder.resolve("source"), folder.resolve("ready"));
        Files.delete(file);
        MbxModels.install(app, folder, spec, uri, signal, p -> { throw new AssertionError("cached model read"); });
        check(MbxModels.local(folder), "offline reuse failed");
        MbxStore.deleteTree(folder);
        check(!MbxModels.local(folder), "offline removal failed");
    }

    public static void main(String[] args) throws Exception {
        offlineModels();
        ExtensionCatalog catalog = app.discover();
        check(catalog.entries.size() == 2, "builtins " + catalog.error);
        ExtensionCatalog.Entry stock = catalog.entries.get(0);
        check(stock.id.equals(builtin) && stock.metadata.getBoolean("bundled"), "separation first");
        check(!stock.metadata.getBoolean("rollback") && stock.metadata.getBoolean("signed"), "signed builtin");
        check(!stock.controller.isEmpty() && stock.script.isEmpty(), "main without panel");
        check(stock.defaults.length == 24 && stock.tasks.size() == 24, "24 controls and tasks");
        rejected(() -> app.remove(stock), "delete stock");
        rejected(() -> install("bad-builtin"), "foreign signer for builtin");
        rejected(() -> install("unsigned-builtin"), "unsigned builtin update");
        rejected(() -> app.resolve("../outside", stock.revision), "unsafe id");
        rejected(() -> app.resolve(stock.id, "../../invalid"), "unsafe revision");
        check(app.current(stock), "unauthorized install must not alter an existing grant");
        install("update");
        ExtensionCatalog.Entry update = entry(builtin);
        check(!update.metadata.getBoolean("bundled") && update.metadata.getBoolean("hasBuiltin")
                && update.metadata.getBoolean("rollback"), "official update");
        check(!app.current(stock) && app.current(update), "grant revision");
        check(app.resolve(builtin, stock.revision).entry.revision.equals(stock.revision), "explicit old slot");
        rejected(() -> app.remove(stock), "stale removal");
        app = new MbxApplication();
        check(entry(builtin).revision.equals(update.revision), "updated builtin survives restart");
        app.rollback(update);
        check(entry(builtin).revision.equals(stock.revision), "builtin rollback");
        install("update");
        app.remove(entry(builtin));
        check(entry(builtin).revision.equals(stock.revision), "remove update restores stock");
        install("update");
        install("update3");
        ExtensionCatalog.Entry third = entry(builtin);
        for (String hash : new String[]{update.revision, third.revision}) {
            Path script = app.resolve(builtin, hash).path.resolve("main.js");
            check(script.toFile().setWritable(true), "corrupt both installed updates");
            Files.writeString(script, "corrupted");
        }
        check(entry(builtin).revision.equals(stock.revision), "cascade through damaged previous to APK copy");
        install("u1");
        ExtensionCatalog.Entry v1 = entry(user);
        check(v1.metadata.getInt("api") == 3, "MBX 3 metadata");
        check(app.resolve(user, v1.revision).path.startsWith(root.resolve("no_backup/mbx3")),
                "MBX 3 private store");
        check(v1.metadata.getBoolean("signed") && !v1.metadata.getBoolean("bundled"), "signed external");
        check(app.discover().entries.size() == 3 && app.current(stock), "coexisting grants");
        Path badAsset = root.resolve("assets/mbx/broken.mbx");
        Files.writeString(badAsset, "not a zip");
        MbxApplication brokenAssets = new MbxApplication();
        check(brokenAssets.discover().entries.size() == 3 && brokenAssets.current(v1), "bad asset isolation");
        Files.delete(badAsset);
        for (String name : Arrays.asList("legacy", "legacy-2", "future", "string-api", "float-api", "bool-api", "missing-api")) {
            try {
                app.inspect(uri(name));
                throw new AssertionError("accepted " + name + " preview");
            } catch (Exception expected) {
                check(expected.getMessage().contains("MBX 3"), name + " version error");
            }
        }
        check(app.inspect(uri("echo")).metadata.getJSONArray("presets").getJSONObject(0)
                .getJSONObject("values").getDouble("gain") == 0.25, "normalized named preset");
        app.discardPreview();
        for (String name : Arrays.asList("retired-slot", "retired-source", "retired-presetSlot",
                "duplicate-api", "duplicate-preset", "preset-unknown", "preset-bool", "preset-negative",
                "preset-high", "preset-array", "preset-empty")) {
            rejected(() -> app.inspect(uri(name)), name + " preview");
        }
        for (String name : Arrays.asList("traversal", "duplicate", "tampered", "bad-proof", "stripped",
                "wrong-abi", "bad-elf", "missing-dep", "invalid-json", "legacy", "legacy-2", "future",
                "string-api", "float-api", "bool-api", "missing-api", "missing-script")) {
            rejected(() -> install(name), name);
            check(app.current(v1) && entry(user).revision.equals(v1.revision), name + " touched live version");
        }
        Uri updateUri = uri("u2");
        MbxApplication.Preview preview = app.inspect(updateUri);
        check(!preview.signerChanged && preview.metadata.getBoolean("update"), "same signer preview");
        rejected(() -> app.install(updateUri, stock.revision, true), "stale preview");
        rejected(() -> app.install(uri("u1"), preview.revision, true), "wrong SAF URI");
        app.discardPreview();
        rejected(() -> app.install(updateUri, preview.revision, false), "discarded preview");
        install("u2");
        ExtensionCatalog.Entry v2 = entry(user);
        check(!v1.revision.equals(v2.revision) && !app.current(v1), "update grant");
        check(app.resolve(user, v1.revision).controller.contains("first"), "old controller");
        check(app.resolve(user, v2.revision).controller.contains("second"), "new controller");
        app.rollback(v2);
        check(entry(user).revision.equals(v1.revision), "manual rollback");
        rejected(() -> app.resolve(user, v2.revision), "retired binary");
        rejected(() -> install("foreign"), "silent key change");
        Uri changed = uri("foreign");
        MbxApplication.Preview foreign = app.inspect(changed);
        check(foreign.signerChanged, "signer warning");
        app.install(changed, foreign.revision, true);
        check(entry(user).revision.equals(foreign.revision), "confirmed key change");
        app.rollback(entry(user));
        install("u2");
        Path file = app.resolve(user, v2.revision).path.resolve("main.js");
        check(file.toFile().setWritable(true), "test corruption");
        Files.writeString(file, "damaged");
        rejected(() -> app.resolve(user, v2.revision), "modified worker copy");
        app = new MbxApplication();
        check(entry(user).revision.equals(v1.revision), "automatic integrity rollback");
        Path cache = root.resolve("cache/mbx").resolve(v1.revision);
        Files.createDirectories(cache);
        Files.writeString(cache.resolve("model"), "cache");
        Path other = root.resolve("cache/mbx").resolve(stock.revision);
        Files.createDirectories(other);
        app.remove(v1);
        check(app.discover().entries.size() == 2 && app.current(stock), "delete only external");
        check(!Files.exists(cache) && Files.isDirectory(other), "clean per revision");
        check(Files.exists(root.resolve("u1.mbx")), "original file remains");
        install("development");
        check(!entry(user).metadata.getBoolean("signed"), "unsigned dev source");
        app.remove(entry(user));
        // An unsigned APK asset can only receive updates from its separately
        // pinned public key. The original payload remains available for removal.
        rejected(() -> install("second-foreign"), "wrong pin for unsigned builtin");
        install("second-update");
        ExtensionCatalog.Entry pinned = entry("lab.secondary");
        check(pinned.metadata.getBoolean("signed"), "APK pinned signing key");
        app.remove(pinned);
        check(entry("lab.secondary").metadata.getBoolean("bundled"), "restore pinned stock");
        Path empty = Files.createDirectories(root.resolve("empty"));
        System.setProperty("mbx.test.dir", empty.toString());
        app = new MbxApplication();
        check(app.discover().entries.isEmpty() && app.discover().error.isEmpty(), "empty APK");
        install("development");
        install("upgrade-1");
        ExtensionCatalog.Entry original = entry("dev.miaobili.upgrade");
        check(original.metadata.getString("version").equals("1.0.0"), "signed 1.0.0 in empty host");
        install("upgrade-2");
        ExtensionCatalog.Entry second = entry("dev.miaobili.upgrade");
        check(second.metadata.getString("version").equals("2.0.0"), "signed 2.0.0 in empty host");
        rejected(() -> install("upgrade-3"), "invalid 3.0.0 signature in empty host");
        app = new MbxApplication();
        check(entry("dev.miaobili.upgrade").revision.equals(second.revision) && app.discover().entries.size() == 2,
                "restart after rejected upgrade");
        app.rollback(second);
        check(entry("dev.miaobili.upgrade").revision.equals(original.revision), "empty host rollback");
        app.remove(original);
        check(app.discover().entries.size() == 1 && app.current(entry(user)), "empty host removal isolation");
        if (Files.isRegularFile(root.resolve("video.mbx"))) {
            install("video");
            ExtensionCatalog.Entry video = entry("dev.miaobili.silver");
            check(video.metadata.getBoolean("video") && !video.metadata.getBoolean("pcm")
                    && !video.metadata.getBoolean("window"), "video bypasses audio bindings");
            check(app.resolve(video.id, video.revision).provider.equals("video.matrix"), "video.matrix native ABI");
        }
        if (Files.exists(root.resolve("real.mbx"))) {
            // Includes a multi-megabyte native model and C++ preload order.
            Path plain = Files.createDirectories(root.resolve("plain"));
            System.setProperty("mbx.test.dir", plain.toString());
            MbxApplication lab = new MbxApplication();
            lab.install(uri("real"));
            ExtensionCatalog.Entry nativeEntry = lab.discover().entries.get(0);
            MbxApplication.Bundle b = lab.resolve(nativeEntry.id, nativeEntry.revision);
            check(b.preload.length == 4 && b.presets && b.provider.equals("audio.window")
                    && b.entry.metadata.getBoolean("window"), "audio module dependency order");
        }
        if (Files.isDirectory(root.resolve("distribution/assets"))) {
            System.setProperty("mbx.test.dir", root.resolve("distribution").toString());
            app = new MbxApplication();
            ExtensionCatalog real = app.discover();
            check(real.error.isEmpty(), "distribution scan: " + real.error);
            check(!real.entries.isEmpty(), "distribution assets");
            for (ExtensionCatalog.Entry e : real.entries) {
                check(e.metadata.getBoolean("bundled") && app.current(e), "builtin grant " + e.id);
                check(app.resolve(e.id, e.revision).entry.id.equals(e.id), "worker lookup " + e.id);
            }
            check(new MbxApplication().discover().entries.size() == real.entries.size(), "distribution restart");
            System.out.println("MBX distribution: loaded " + real.entries.size() + " builtin packages");
        }
        System.out.println("MBX store: " + checks + " assertions passed");
    }
}
