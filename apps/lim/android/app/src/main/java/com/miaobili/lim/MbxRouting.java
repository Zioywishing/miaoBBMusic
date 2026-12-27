package com.miaobili.lim;

import android.content.SharedPreferences;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

/** Keep the last working scene and named snapshots. Parse and validate before publication. */
final class MbxRouting {
    private final String owner, key;
    private final SharedPreferences prefs;
    private final JSONArray parameters;
    private final boolean mixPresets;
    private JSONObject active = new JSONObject(), saved = new JSONObject();
    private String label = "原始分轨";
    MbxGraph graph;
    MbxRouting(SharedPreferences prefs, ExtensionCatalog.Entry entry) {
        this.prefs = prefs;
        owner = entry.id;
        parameters = entry.metadata.optJSONArray("parameters");
        mixPresets = entry.metadata.optBoolean("mixPresets");
        key = "scenes." + owner;
        try {
            JSONObject data = new JSONObject(prefs.getString(key,"{}"));
            if (data.has("saved")) saved = data.getJSONObject("saved");
            if (data.has("active")) {
                JSONObject previous = data.getJSONObject("active");
                graph = MbxGraph.compile(previous, owner);
                active = previous;
                label = data.optString("label", label);
            } else active = MbxGraph.preset("dry", owner);
        } catch (JSONException ignored) { /* An unavailable scene never disables dry audio. */ }
    }

    JSONObject state() throws JSONException {
        return new JSONObject().put("active",label).put("saved",saved.length()==0 ? new JSONArray() : saved.names());
    }

    String apply(JSONObject command, float[] values) {
        String op = command.optString("op"), arg = command.optString("preset").trim();
        try {
            JSONObject scene = null;
            String title = arg;
            if (op.equals("save") || op.equals("remove") || op.equals("restore")) {
                if (arg.isEmpty() || arg.length() > 64) return "请输入 1 到 64 个字符的场景名";
                if (op.equals("save")) {
                    if (!saved.has(arg) && saved.length() >= 20) return "最多保存 20 个场景";
                    JSONObject levels = new JSONObject();
                    for (int i=0; i<values.length; i++) levels.put(parameters.getJSONObject(i).getString("id"),values[i]);
                    saved.put(arg, new JSONObject().put("scene",active).put("levels",levels));
                } else if (!saved.has(arg)) return "场景不存在";
                else if (op.equals("remove")) saved.remove(arg);
                else scene = saved.getJSONObject(arg).getJSONObject("scene");
            } else if (op.equals("preset")) {
                scene = MbxGraph.preset(arg,owner);
                switch (arg) {
                    case "room": title = "人声空间"; break;
                    case "pitch": title = "人声升调"; break;
                    case "music": title = "伴奏增强"; break;
                    default: title = "原始分轨";
                }
            } else if (op.equals("import")) {
                scene = ExtensionCatalog.object(arg, 16384);
                title = scene.optString("name", "自定义场景").trim();
                if (title.length() > 64 || title.isEmpty()) return "无效的场景名称";
            } else return "未知场景操作";
            if (scene != null) {
                MbxGraph next = MbxGraph.compile(scene, owner);
                float[] updated = values.clone();
                if (op.equals("restore")) {
                    JSONObject levels = saved.getJSONObject(arg).getJSONObject("levels");
                    int restored=0;
                    for (int i=0; i<updated.length; i++) {
                        String id = parameters.getJSONObject(i).getString("id");
                        if (!levels.has(id)) continue;
                        updated[i] = ExtensionCatalog.normalized(levels.get(id));
                        restored++;
                    }
                    if (restored!=levels.length()) return "版本参数已变化，原场景已保留";
                } else if (op.equals("import") && next!=null && scene.has("values")) {
                    JSONObject map = scene.getJSONObject("values");
                    for (java.util.Iterator<String> it = map.keys(); it.hasNext();) {
                        String id = it.next();
                        int index = id.equals(next.split+".vocals") ? 0 : id.equals(next.split+".instrumental") ? 1 : -1;
                        if (index < 0 || index >= updated.length) return "场景引用了不存在的参数 " + id;
                        updated[index] = ExtensionCatalog.normalized(map.get(id));
                    }
                    if (mixPresets && updated.length >= 3) updated[2] = 0;
                } else if (updated.length >= 2 && op.equals("preset") && !arg.equals("dry")) {
                    int index = arg.equals("music") ? 1 : 0;
                    if (mixPresets && updated.length >= 3) {
                        int mode = Math.round(updated[2]*3);
                        if (mode != 0) {
                            updated[0] = mode == 1 ? 0 : 1;
                            updated[1] = mode == 3 ? 0 : 1;
                            updated[2] = 0;
                        }
                    }
                    if (updated[index] == 0) updated[index] = 1;
                }
                System.arraycopy(updated, 0, values, 0, updated.length);
                graph = next;
                active = scene;
                label = title;
            }
            prefs.edit().putString(key,new JSONObject().put("active",active).put("label",label)
                    .put("saved",saved).toString()).apply();
            return "";
        } catch (JSONException invalid) {
            String error = invalid.getMessage();
            return error != null && error.startsWith("场景未应用") ? error.substring(0,Math.min(160,error.length()))
                    : "场景未应用，请检查 JSON、参数和连线";
        }
    }
}
