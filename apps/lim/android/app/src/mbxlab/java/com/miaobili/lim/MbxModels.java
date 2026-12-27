package com.miaobili.lim;

import android.content.Context;
import android.net.Uri;
import android.os.CancellationSignal;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.io.InputStream;
import java.io.OutputStream;
import java.net.URL;
import java.nio.file.Files;
import java.nio.file.Path;
import java.nio.file.StandardCopyOption;
import java.security.MessageDigest;
import java.security.NoSuchAlgorithmException;
import java.util.function.IntConsumer;

import javax.net.ssl.HttpsURLConnection;

/** User-requested downloads for the APK's model catalog. No playback or startup network path. */
final class MbxModels {
    private static final String HF = "https://huggingface.co/";

    static Path directory(Context context, String plugin, JSONObject model) throws JSONException {
        return context.getNoBackupFilesDir().toPath().resolve("offline-models").resolve(plugin)
                .resolve(model.getString("sha256")).resolve(model.getString("id"));
    }

    static boolean local(Path dir) {
        return Files.isRegularFile(dir.resolve("ready")) || Files.isRegularFile(dir.resolve("source"));
    }

    static JSONObject find(ExtensionCatalog.Entry entry, String id) {
        if (id == null) return null;
        JSONArray models = entry.metadata.optJSONArray("models");
        if (models != null) for (int i = 0; i < models.length(); i++) {
            JSONObject model = models.optJSONObject(i);
            if (model != null && id.equals(model.optString("id"))) return model;
        }
        return null;
    }

    // Limit this feature to the APK's trusted manifest. Never accept a URL or path from panel JS.
    static void describe(Context context, ExtensionCatalog.Entry entry, JSONArray models) throws JSONException {
        for (int i = 0; i < models.length(); i++) {
            JSONObject model = models.getJSONObject(i);
            if (!model.getString("id").matches("[a-z0-9-]{1,64}") ||
                    !model.getString("sha256").matches("[0-9a-f]{64}") ||
                    !model.getString("url").startsWith(HF)) throw new JSONException("模型配置无效");
            model.put("local", local(directory(context, entry.id, model)));
        }
        entry.metadata.put("models", models);
    }

    // 0.1.1 unpacked Fast with the built-in MBX. Copy before the old revision is retired.
    // Android may deny hard links even inside this app's own storage.
    static void retainFast(Context context, String plugin, Path previous, JSONObject fast) {
        if (fast == null || !"uvr-karaoke-fast".equals(fast.optString("id"))) return;
        try {
            Path dir = directory(context, plugin, fast);
            Path file = previous.resolve("assets/fast/kara.mnn");
            if (!local(dir) && Files.isRegularFile(file)) {
                Files.createDirectories(dir);
                Path part = dir.resolve("upgrade.part");
                try {
                    Files.copy(file, part, StandardCopyOption.REPLACE_EXISTING);
                    Files.move(part, dir.resolve("ready"), StandardCopyOption.ATOMIC_MOVE);
                } finally {
                    Files.deleteIfExists(part);
                }
            }
        } catch (IOException | JSONException | UnsupportedOperationException ignored) {
            // Optional upgrade optimization. New installs use the normal download.
        }
    }

    static synchronized void install(Context context, Path dir, JSONObject model, Uri file,
                        CancellationSignal signal, IntConsumer progress) throws Exception {
        Files.createDirectories(dir);
        if (local(dir)) return;
        // Bound leftovers after process death to a single, replaceable partial file.
        Path part = dir.resolve("source.part");
        try {
            signal.throwIfCanceled();
            if (file != null) {
                try (InputStream input = context.getContentResolver().openInputStream(file)) {
                    copy(input, part, model, signal, progress);
                }
            } else {
                String url = model.getString("url");
                try {
                    download(url, part, model, signal, progress);
                } catch (IOException unavailable) {
                    signal.throwIfCanceled();
                    progress.accept(0);
                    download("https://hf-mirror.com/" + url.substring(HF.length()),
                            part, model, signal, progress);
                }
            }
            signal.throwIfCanceled();
            Files.move(part, dir.resolve("source"), StandardCopyOption.ATOMIC_MOVE);
        } finally {
            Files.deleteIfExists(part);
        }
    }

    private static void download(String url, Path part, JSONObject model, CancellationSignal signal,
                                 IntConsumer progress) throws Exception {
        HttpsURLConnection http = (HttpsURLConnection) new URL(url).openConnection();
        http.setConnectTimeout(6000);
        http.setReadTimeout(30000);
        http.setUseCaches(false);
        try {
            if (http.getResponseCode() != 200) throw new IOException("HTTP " + http.getResponseCode());
            try (InputStream input = http.getInputStream()) {
                copy(input, part, model, signal, progress);
            }
        } finally {
            http.disconnect();
        }
    }

    // Pin only the incoming bytes. Cached graphs are opened directly without a test inference.
    static void copy(InputStream input, Path part, JSONObject model, CancellationSignal signal,
                     IntConsumer progress) throws IOException, JSONException, NoSuchAlgorithmException {
        if (input == null) throw new IOException("文件不可用");
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        long expected = model.getLong("size_bytes"), count = 0;
        int last = -1;
        try (OutputStream out = Files.newOutputStream(part)) {
            byte[] buffer = new byte[65536];
            for (int n; (n = input.read(buffer)) != -1;) {
                signal.throwIfCanceled();
                count += n;
                if (count > expected) throw new IOException("文件大小不符");
                out.write(buffer, 0, n);
                digest.update(buffer, 0, n);
                int percent = (int) (100 * count / expected);
                if (percent != last) progress.accept(last = percent);
            }
        }
        if (count != expected || !MbxStoreArchive.hex(digest.digest()).equals(model.getString("sha256")))
            throw new IOException("文件不匹配");
    }
}
