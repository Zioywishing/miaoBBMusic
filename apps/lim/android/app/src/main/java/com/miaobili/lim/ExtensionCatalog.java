package com.miaobili.lim;

import android.content.ComponentName;
import android.content.Context;
import android.content.Intent;
import android.content.pm.PackageInfo;
import android.content.pm.PackageManager;
import android.content.pm.ResolveInfo;
import android.content.pm.ServiceInfo;
import android.content.pm.Signature;
import android.os.Build;
import android.util.JsonReader;
import android.util.JsonToken;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.DataInputStream;
import java.io.File;
import java.io.IOException;
import java.io.StringReader;
import java.nio.ByteBuffer;
import java.nio.charset.StandardCharsets;
import java.security.MessageDigest;
import java.util.ArrayList;
import java.util.Base64;
import java.util.Collections;
import java.util.HashSet;
import java.util.List;
import java.util.Map;
import java.util.Set;
import java.util.TreeMap;
import java.util.regex.Pattern;
import java.util.zip.ZipEntry;
import java.util.zip.ZipFile;

/** Worker-only discovery. Read two bounded files from the installed base APK,
 * without a package Context, class loader, service connection or script VM. */
final class ExtensionCatalog {
    static final String ACTION = "com.miaobili.lim.AUDIO_PLUGIN_V1";
    private static final int MAX_SERVICES = 64, MAX_PACKAGES = 16;
    private static final int MANIFEST_BYTES = 16 * 1024, PANEL_BYTES = 256 * 1024;
    private static final Pattern ID = Pattern.compile("[A-Za-z0-9._-]{1,40}");
    private static final Pattern UNSAFE_TEXT = Pattern.compile("[\\p{Cc}\\u202a-\\u202e\\u2066-\\u2069]");
    final List<Entry> entries = new ArrayList<>();
    String error = "";

    static final class Entry {
        final ComponentName service;
        final String id, revision, script;
        final JSONObject metadata;
        final float[] defaults;
        final Set<String> tasks = new HashSet<>();

        Entry(ComponentName service, String revision, String version, JSONObject manifest,
              String script) throws JSONException {
            this.service = service;
            this.id = service.getPackageName();
            this.revision = revision;
            this.script = script;
            if (!(manifest.opt("api") instanceof Number api) || api.doubleValue() != 1
                    || script.trim().isEmpty() || script.indexOf(0) >= 0) {
                throw new JSONException("不支持的插件格式");
            }
            JSONArray parameters = fields(manifest, "parameters", new HashSet<>());
            defaults = new float[parameters.length()];
            for (int i = 0; i < defaults.length; i++) {
                defaults[i] = normalized(parameters.getJSONObject(i).get("default"));
            }
            metadata = new JSONObject().put("id", id).put("revision", revision).put("version", version)
                    .put("name", text(manifest, "name", 80, false))
                    .put("author", text(manifest, "author", 80, true))
                    .put("description", text(manifest, "description", 512, true))
                    .put("parameters", parameters).put("tasks", fields(manifest, "tasks", tasks));
        }

        String grant() { return id + "@" + revision; }
    }

    private static JSONArray fields(JSONObject manifest, String key, Set<String> ids) throws JSONException {
        JSONArray out = new JSONArray();
        if (!manifest.has(key)) return out;
        JSONArray list = manifest.getJSONArray(key);
        if (list.length() > 16) throw new JSONException("插件项目过多");
        for (int i = 0; i < list.length(); i++) {
            JSONObject item = list.getJSONObject(i);
            String id = text(item, "id", 40, false);
            if (!ID.matcher(id).matches() || !ids.add(id)) throw new JSONException("插件标识无效");
            JSONObject field = new JSONObject().put("id", id).put("label", text(item, "label", 64, false));
            // Entry validates defaults when building the audio parameter array.
            if ("parameters".equals(key)) field.put("default", item.get("default"));
            out.put(field);
        }
        return out;
    }

    private static String text(JSONObject object, String key, int limit, boolean optional)
            throws JSONException {
        if (optional && !object.has(key)) return "";
        if (!(object.opt(key) instanceof String s) || s.length() > limit
                || (!optional && s.trim().isEmpty()) || UNSAFE_TEXT.matcher(s).find()) {
            throw new JSONException("插件文本无效");
        }
        return s;
    }

    static float normalized(Object value) throws JSONException {
        if (!(value instanceof Number n) || !(n.doubleValue() >= 0 && n.doubleValue() <= 1)) {
            throw new JSONException("参数超出范围");
        }
        return n.floatValue();
    }

    static ExtensionCatalog scan(Context context) {
        ExtensionCatalog result = new ExtensionCatalog();
        PackageManager pm = context.getPackageManager();
        try {
            List<ResolveInfo> matches = pm.queryIntentServices(new Intent(ACTION), 0);
            Map<String, ServiceInfo> candidates = new TreeMap<>();
            for (int i = 0; i < Math.min(matches.size(), MAX_SERVICES); i++) {
                ServiceInfo s = matches.get(i).serviceInfo;
                if (s == null || s.applicationInfo == null || !s.exported || !s.enabled
                        || !s.applicationInfo.enabled || s.applicationInfo.uid == context.getApplicationInfo().uid
                        || s.packageName == null || s.packageName.length() > 255
                        || s.name == null || s.name.length() > 512) continue;
                // A package is one plugin. Never pick an arbitrary service on a collision.
                candidates.put(s.packageName, candidates.containsKey(s.packageName) ? null : s);
            }
            int count = 0, invalid = 0;
            for (ServiceInfo service : candidates.values()) {
                if (++count > MAX_PACKAGES || Thread.currentThread().isInterrupted()) break;
                if (service == null) { invalid++; continue; }
                try {
                    result.entries.add(read(pm, service));
                } catch (Exception malformed) {
                    invalid++;
                }
            }
            if (matches.size() > MAX_SERVICES || candidates.size() > MAX_PACKAGES) {
                result.error = "已达到插件扫描上限，最多读取 " + MAX_PACKAGES + " 个安装包";
            } else if (invalid > 0) {
                result.error = invalid + " 个插件格式无效或无法读取";
            }
        } catch (RuntimeException unavailable) {
            result.error = "无法查询已安装的插件";
        }
        return result;
    }

    private static Entry read(PackageManager pm, ServiceInfo service) throws Exception {
        ComponentName component = new ComponentName(service.packageName, service.name);
        PackageInfo info = info(pm, service.packageName);
        if (info.applicationInfo.uid != service.applicationInfo.uid
                || !info.applicationInfo.sourceDir.equals(service.applicationInfo.sourceDir)) {
            throw new IOException("安装包已变化");
        }
        File path = new File(info.applicationInfo.sourceDir);
        if (path.length() > 256L * 1024 * 1024) throw new IOException("安装包过大");
        String version = info.versionName;
        if (version == null || version.isEmpty()) version = Long.toString(versionCode(info));
        if (version.length() > 64 || UNSAFE_TEXT.matcher(version).find()) throw new IOException("版本无效");
        try (ZipFile apk = new ZipFile(path)) {
            if (apk.size() > 8192) throw new IOException("安装包条目过多");
            JSONObject manifest = object(asset(apk, "plugin.json", MANIFEST_BYTES), MANIFEST_BYTES);
            return new Entry(component, revision(info, component), version, manifest,
                    asset(apk, "panel.js", PANEL_BYTES));
        }
    }

    private static String asset(ZipFile apk, String name, int limit) throws IOException {
        ZipEntry entry = apk.getEntry("assets/miaobili/" + name);
        if (entry == null || entry.isDirectory() || entry.getSize() <= 0 || entry.getSize() > limit
                || entry.getCompressedSize() > limit + 1024) throw new IOException("插件文件无效");
        byte[] data = new byte[(int) entry.getSize()];
        try (DataInputStream stream = new DataInputStream(apk.getInputStream(entry))) {
            stream.readFully(data);
            if (stream.read() != -1) throw new IOException("插件文件超限");
        }
        return StandardCharsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(data)).toString();
    }

    private static PackageInfo info(PackageManager pm, String id) throws PackageManager.NameNotFoundException {
        return pm.getPackageInfo(id, Build.VERSION.SDK_INT >= 28
                ? PackageManager.GET_SIGNING_CERTIFICATES : PackageManager.GET_SIGNATURES);
    }

    private static long versionCode(PackageInfo info) {
        return Build.VERSION.SDK_INT >= 28 ? info.getLongVersionCode() : Integer.toUnsignedLong(info.versionCode);
    }

    private static String revision(PackageInfo info, ComponentName component) throws Exception {
        Signature[] signatures = Build.VERSION.SDK_INT >= 28
                ? info.signingInfo.getApkContentsSigners() : info.signatures;
        if (signatures == null || signatures.length == 0 || signatures.length > 8) {
            throw new IOException("签名无效");
        }
        MessageDigest digest = MessageDigest.getInstance("SHA-256");
        Base64.Encoder encoder = Base64.getUrlEncoder().withoutPadding();
        List<String> signers = new ArrayList<>();
        for (Signature signature : signatures) {
            signers.add(encoder.encodeToString(digest.digest(signature.toByteArray())));
        }
        Collections.sort(signers);
        // lastUpdateTime also invalidates a same-version replacement or reinstall.
        String identity = component.flattenToString() + "|" + versionCode(info) + "|"
                + info.lastUpdateTime + "|" + String.join(",", signers) + "|" + info.versionName;
        return encoder.encodeToString(digest.digest(identity.getBytes(StandardCharsets.UTF_8)));
    }

    static boolean current(Context context, Entry entry) {
        try {
            PackageInfo info = info(context.getPackageManager(), entry.id);
            return info.applicationInfo.enabled && entry.revision.equals(revision(info, entry.service));
        } catch (Exception removed) {
            return false;
        }
    }

    // Both manifest and IPC data are untrusted. Bound nesting before constructing
    // objects and reject duplicate keys, trailing documents and lenient syntax.
    static JSONObject object(String text, int maxChars) throws JSONException {
        if (text == null || text.length() > maxChars) throw new JSONException("数据过大");
        try (JsonReader reader = new JsonReader(new StringReader(text))) {
            Object value = value(reader, 0, new int[]{2048});
            if (value instanceof JSONObject object && reader.peek() == JsonToken.END_DOCUMENT) return object;
        } catch (IOException | RuntimeException invalid) {
            throw new JSONException("JSON 格式无效");
        }
        throw new JSONException("需要 JSON 对象");
    }

    private static Object value(JsonReader reader, int depth, int[] budget) throws IOException, JSONException {
        if (depth > 12 || --budget[0] < 0) throw new JSONException("数据结构过大");
        switch (reader.peek()) {
            case BEGIN_OBJECT:
                JSONObject object = new JSONObject();
                reader.beginObject();
                while (reader.hasNext()) {
                    String key = reader.nextName();
                    if (key.length() > 128 || object.has(key)) throw new JSONException("键名无效");
                    object.put(key, value(reader, depth + 1, budget));
                }
                reader.endObject();
                return object;
            case BEGIN_ARRAY:
                JSONArray array = new JSONArray();
                reader.beginArray();
                while (reader.hasNext()) array.put(value(reader, depth + 1, budget));
                reader.endArray();
                return array;
            case BOOLEAN: return reader.nextBoolean();
            case STRING: return reader.nextString();
            case NULL: reader.nextNull(); return JSONObject.NULL;
            case NUMBER:
                String number = reader.nextString();
                if (number.length() > 40) throw new JSONException("数值过长");
                try { return Long.valueOf(number); }
                catch (NumberFormatException decimal) {
                    double n = Double.parseDouble(number);
                    if (Double.isFinite(n)) return n;
                }
                throw new JSONException("无效数值");
            default: throw new JSONException("JSON 格式无效");
        }
    }
}
