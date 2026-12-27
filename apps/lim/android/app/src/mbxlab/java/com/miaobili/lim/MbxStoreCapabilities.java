package com.miaobili.lim;

import android.os.Build;
import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;
import java.util.Arrays;
import java.util.HashSet;
import java.util.Set;

/** One source of truth for install-time negotiation and the controller snapshot.
 * Capabilities describe host contracts, never a guarantee about vendor drivers. */
final class MbxStoreCapabilities {
    static final int API = 2;
    static final String FRAMES = "video.frames";

    static boolean frames() {
        return Build.VERSION.SDK_INT >= 29 && Arrays.asList(Build.SUPPORTED_ABIS).contains("arm64-v8a");
    }

    static JSONArray providers() {
        JSONArray names = new JSONArray();
        if (Build.VERSION.SDK_INT < 27) return names;
        names.put("controller");
        if (Arrays.asList(Build.SUPPORTED_ABIS).contains("arm64-v8a")) {
            names.put("audio.effect").put("audio.block").put("audio.ports").put("audio.window").put("task").put("video.matrix");
            if (frames()) names.put(FRAMES);
        }
        return names;
    }

    static JSONArray features() {
        JSONArray names = providers().put("services").put("mbx.service").put("parameters.batch").put("runtime.stats")
                .put("storage.json").put("overlay.text").put("file.text").put("network.text");
        if (frames()) names.put("video.filter").put("video.temporal").put("video.interpolate");
        return names;
    }

    static int integer(JSONObject obj, String key, int min, int max) throws JSONException {
        if (!(obj.opt(key) instanceof Number n) || n.intValue() != n.doubleValue()
                || n.intValue() < min || n.intValue() > max) throw new JSONException("无效的 " + key);
        return n.intValue();
    }

    static void check(JSONObject manifest, JSONObject metadata, String provider) throws JSONException {
        metadata.put("api", integer(manifest, "api", API, API));
        Set<String> supported = new HashSet<>(), seen = new HashSet<>();
        JSONArray names = features();
        for (int i=0; i<names.length(); i++) supported.add(names.getString(i));
        for (String key : new String[]{"requires", "optional"}) {
            JSONArray list = manifest.has(key) ? manifest.getJSONArray(key) : new JSONArray();
            if (list.length() > 32) throw new JSONException("插件能力声明过多");
            JSONArray available = new JSONArray();
            for (int i=0; i<list.length(); i++) {
                if (!(list.get(i) instanceof String name) || !name.matches("[a-z][a-z0-9.-]{0,63}")
                        || !seen.add(name)) throw new JSONException("无效或重复的插件能力");
                if (supported.contains(name)) available.put(name);
                else if (key.equals("requires")) throw new JSONException("此设备或宿主缺少能力 " + name);
            }
            metadata.put(key, available);
        }
        if (!FRAMES.equals(provider)) {
            if (manifest.has("frames")) throw new JSONException("视频帧描述需要 video.frames");
            return;
        }
        if (!frames()) throw new JSONException("逐帧视频需要 ARM64 和 Android 10 或更高版本");
        JSONObject frames = manifest.getJSONObject("frames");
        String mode = frames.getString("mode");
        if (!Arrays.asList("filter","temporal","interpolate").contains(mode))
            throw new JSONException("不支持的视频帧模式");
        boolean insert = mode.equals("interpolate");
        if (insert != frames.has("targetFps") || frames.length() != (insert ? 2 : 1))
            throw new JSONException("视频帧配置不正确");
        metadata.put("frameMode",mode).put("targetFps",insert ? integer(frames,"targetFps",1,65535) : 0);
    }
}
