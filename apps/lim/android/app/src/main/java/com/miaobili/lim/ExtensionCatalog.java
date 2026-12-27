package com.miaobili.lim;

import android.content.ComponentName;
import android.util.JsonReader;
import android.util.JsonToken;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.io.IOException;
import java.io.StringReader;
import java.util.ArrayList;
import java.util.HashSet;
import java.util.List;
import java.util.Set;
import java.util.regex.Pattern;

/** Metadata only. Discovery does not load JavaScript or native libraries. */
final class ExtensionCatalog {
    static final String ACTION = "com.miaobili.lim.AUDIO_PLUGIN_V1";
    private static final Pattern ID = Pattern.compile("[A-Za-z0-9._-]{1,40}");
    private static final Pattern UNSAFE_TEXT = Pattern.compile("[\\p{Cc}\\u202a-\\u202e\\u2066-\\u2069]");
    final List<Entry> entries = new ArrayList<>();
    final List<String> unavailable = new ArrayList<>();
    boolean complete;
    String error = "";

    /** An in-app catalog owns discovery and identity in place of PackageManager. */
    interface Source {
        ExtensionCatalog discover();
        boolean current(Entry entry);
        void install(android.net.Uri uri) throws Exception;
        void remove(Entry entry) throws Exception;
    }

    static final class Entry {
        final ComponentName service;
        final String id, revision, script;
        String controller = "";
        final JSONObject metadata;
        final float[] defaults;
        final Set<String> tasks = new HashSet<>();

        Entry(ComponentName service, String id, String revision, String version, JSONObject manifest,
              String script) throws JSONException {
            this.service = service;
            this.id = id;
            this.revision = revision;
            this.script = script;
            if (!(manifest.opt("api") instanceof Number api) || api.doubleValue() != 1
                    || script.indexOf(0) >= 0) {
                throw new JSONException("不支持的插件格式");
            }
            JSONArray parameters = fields(manifest, "parameters", new HashSet<>());
            defaults = new float[parameters.length()];
            for (int i = 0; i < defaults.length; i++) {
                defaults[i] = normalized(parameters.getJSONObject(i).get("default"));
            }
            metadata = new JSONObject().put("id", id).put("revision", revision).put("version", version)
                    .put("name", text(manifest, "name", 80, false))
                    .put("panel", !script.isEmpty())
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
