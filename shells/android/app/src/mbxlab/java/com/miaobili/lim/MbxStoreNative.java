package com.miaobili.lim;

import android.os.Build;

import org.json.JSONArray;
import org.json.JSONObject;

import java.io.IOException;
import java.nio.ByteBuffer;
import java.nio.ByteOrder;
import java.nio.channels.FileChannel;
import java.nio.charset.StandardCharsets;
import java.nio.file.Path;
import java.util.Arrays;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/** Validate declared providers and ELF dependencies without calling dlopen in the UI process. */
final class MbxStoreNative {
    private static final Set<String> SYSTEM = new HashSet<>(Arrays.asList(
            "libandroid.so", "libc.so", "libdl.so", "liblog.so", "libm.so", "libstdc++.so",
            "libz.so", "libEGL.so", "libGLESv1_CM.so", "libGLESv2.so", "libGLESv3.so",
            "libOpenSLES.so", "libOpenMAXAL.so", "libaaudio.so", "libcamera2ndk.so",
            "libjnigraphics.so", "libmediandk.so", "libnativewindow.so",
            "libneuralnetworks.so", "libvulkan.so", "libsync.so"));
    final String provider, kind;
    final boolean presets, pcm, window;
    final String[] preload;
    final Map<String, String> dependencies = new HashMap<>();

    MbxStoreNative(JSONObject manifest, Path root, MbxStoreArchive.Integrity integrity) throws Exception {
        JSONObject api = manifest.has("native") ? manifest.getJSONObject("native") : null;
        if (api == null) {
            for (String path : integrity.hashes.keySet())
                if (path.startsWith("native/")) throw new IOException("插件未声明原生代码");
            pcm=manifest.has("effect");
            if(pcm && (!integrity.hashes.containsKey("assets/classes.dex") ||
                    !manifest.getJSONObject("effect").getString("android").matches("[a-zA-Z_$][a-zA-Z0-9_$.]*")))
                throw new IOException("缺少可用的 Android 音效模块");
            provider = pcm ? "audio.effect" : "controller";
            kind = pcm ? "effect" : "controller";
            window = presets = false;
            preload = new String[0];
            return;
        }
        JSONArray interfaces = api.getJSONArray("interfaces");
        Set<String> declared = new HashSet<>();
        for (int i=0; i<interfaces.length(); i++) {
            Object key = interfaces.get(i);
            if (!(key instanceof String name) || !name.matches("[a-z][a-z0-9._-]*") || !declared.add(name))
                throw new IOException("插件接口声明无效或重复");
        }
        if (declared.isEmpty()) throw new IOException("缺少插件接口");
        if (!(api.opt("abi") instanceof Number abi) || abi.doubleValue() != 2)
            throw new IOException("原生 ABI 与插件接口不匹配");
        if (!Arrays.asList(Build.SUPPORTED_ABIS).contains("arm64-v8a") || Build.VERSION.SDK_INT < 27)
            throw new IOException("此原生插件需要 ARM64 和 Android 8.1 或更高版本");
        // A module can also expose private interfaces. Choose the built-in media
        // adapter independently of any services registered by the controller.
        String adapter = "service";
        for (String key : new String[]{"video.frames","video.matrix","audio.ports","audio.window","audio.block","task"})
            if (declared.contains(key)) { adapter = key; break; }
        provider = adapter;
        boolean dual = false;
        switch (provider) {
            case "audio.window": kind = "stem"; break;
            case "audio.block": kind = "pcm"; break;
            case "audio.ports":
                kind = "ports";
                JSONObject formats = manifest.getJSONObject("formats");
                JSONArray inputs = manifest.getJSONArray("inputs"), outputs = manifest.getJSONArray("outputs");
                if ((ports(inputs,formats) & ports(outputs,formats))==0)
                    throw new IOException("音频端口采样率不匹配");
                JSONObject schedule=manifest.optJSONObject("schedule");
                String mode=schedule==null ? "block" : schedule.optString("mode","block");
                dual=mode.equals("window");
                if (!dual && !mode.equals("block")) throw new IOException("音频处理方式无效");
                for(int i=0;i<inputs.length();i++) {
                    String source=inputs.getJSONObject(i).optString("source","stereo");
                    if(!Arrays.asList("stereo","left","right","mid","side").contains(source))
                        throw new IOException("无效的输入通道");
                }
                for(int i=0;i<outputs.length();i++){
                    JSONObject out=outputs.getJSONObject(i);
                    if(out.has("bus")) MbxStoreCapabilities.integer(out,"bus",0,dual?1:0);
                }
                break;
            case "task": kind = "task"; break;
            case "video.frames":
            case "video.matrix": kind = "video"; break;
            default: kind = "service"; break;
        }
        window = provider.equals("audio.window") || dual;
        pcm = provider.equals("audio.block") || (kind.equals("ports") && !dual);
        presets = api.optBoolean("mixPresets");
        JSONArray libs = api.has("preload") ? api.getJSONArray("preload") : new JSONArray();
        preload = new String[libs.length() + 1];
        Set<String> loaded = new HashSet<>(SYSTEM);
        for (int i = 0; i < preload.length; i++) {
            boolean plugin = i == libs.length();
            String lib = plugin ? "libplugin.so" : libs.getString(i);
            String file = MbxStoreArchive.LIBS + lib;
            if (!MbxStoreArchive.LIB.matcher(lib).matches() || loaded.contains(lib)
                    || !integrity.hashes.containsKey(file)) throw new IOException("原生依赖缺失或重名");
            Path path = root.resolve(file);
            checkElf(path, loaded, plugin ? "mbx_query" : null);
            loaded.add(lib);
            preload[i] = path.toString();
            if (!plugin) dependencies.put(lib, integrity.hashes.get(file));
        }
        for (String path : integrity.hashes.keySet())
            if (path.startsWith(MbxStoreArchive.LIBS)
                    && !(MbxStoreArchive.LIBS + "libplugin.so").equals(path)
                    && !dependencies.containsKey(path.substring(MbxStoreArchive.LIBS.length())))
                throw new IOException("存在未声明的动态库");
    }

    private static int ports(JSONArray list, JSONObject formats) throws Exception {
        if (list.length() < 1) throw new IOException("不支持的音频端口数量");
        Set<String> names = new HashSet<>();
        int common = 3;
        for (int i = 0; i < list.length(); i++) {
            JSONObject port = list.getJSONObject(i);
            String id = port.getString("id");
            if (!id.matches("[a-zA-Z0-9._-]{1,40}") || !names.add(id))
                throw new IOException("音频端口标识无效");
            JSONObject format = formats.getJSONObject(port.getString("format"));
            if (!"audio.pcm".equals(format.getString("type")) || !"f32le".equals(format.getString("sample"))
                    || !"interleaved".equals(format.getString("layout")) || format.getInt("channels") != 2)
                throw new IOException("只支持交错双声道 FP32 音频端口");
            JSONArray rates = format.getJSONArray("rates");
            int mask = 0;
            for (int j = 0; j < rates.length(); j++) {
                int rate = rates.getInt(j);
                if (rate == 44100) mask |= 1;
                if (rate == 48000) mask |= 2;
            }
            common &= mask;
        }
        return common;
    }

    // Only bounded ELF64 metadata is read. Actual ABI/function table negotiation
    // belongs to the worker, after the user has explicitly enabled the plugin.
    private static ByteBuffer read(FileChannel channel, long at, long length) throws IOException {
        if (at < 0 || length < 0 || length > 8L << 20 || at > channel.size() - length)
            throw new IOException("动态库元数据损坏");
        ByteBuffer buffer = ByteBuffer.allocate((int) length).order(ByteOrder.LITTLE_ENDIAN);
        channel.position(at);
        while (buffer.hasRemaining()) if (channel.read(buffer) <= 0) throw new IOException("动态库长度无效");
        buffer.flip();
        return buffer;
    }

    private static ByteBuffer section(FileChannel channel, ByteBuffer table, int index) throws IOException {
        if (index < 0 || index >= table.capacity() / 64) throw new IOException("动态库段无效");
        return read(channel, table.getLong(index * 64 + 24), table.getLong(index * 64 + 32));
    }

    private static String string(ByteBuffer table, long offset) throws IOException {
        if (offset < 0 || offset >= table.capacity()) throw new IOException("动态库名称无效");
        int at = (int) offset;
        for (int i = at; i < Math.min(at + 256, table.capacity()); i++)
            if (table.get(i) == 0) return new String(table.array(), at, i - at, StandardCharsets.US_ASCII);
        throw new IOException("动态库名称过长");
    }

    private static void checkElf(Path lib, Set<String> loaded, String symbol) throws IOException {
        try (FileChannel channel = FileChannel.open(lib)) {
            ByteBuffer header = read(channel, 0, 64);
            if (header.getInt(0) != 0x464c457f || header.get(4) != 2 || header.get(5) != 1
                    || header.getShort(16) != 3 || header.getShort(18) != 183)
                throw new IOException("需要 ARM64 的 ELF 动态库");
            int count = header.getShort(60) & 0xffff;
            if (header.getShort(58) != 64 || count < 1 || count > 2048)
                throw new IOException("动态库元数据无效");
            ByteBuffer sections = read(channel, header.getLong(40), count * 64L);
            int dynamic = -1, symbols = -1;
            for (int i = 0; i < count; i++) {
                int type = sections.getInt(64 * i + 4);
                if (type == 6) dynamic = i;  // SHT_DYNAMIC
                if (type == 11) symbols = i; // SHT_DYNSYM
            }
            ByteBuffer entries = section(channel, sections, dynamic);
            ByteBuffer names = section(channel, sections, sections.getInt(dynamic * 64 + 40));
            if (entries.capacity() % 16 != 0) throw new IOException("动态依赖表无效");
            for (int i = 0; i < entries.capacity(); i += 16) {
                long tag = entries.getLong(i);
                if (tag == 0) break;
                if (tag == 1 || tag == 14) {
                    String name = string(names, entries.getLong(i + 8));
                    if (tag == 1 && !loaded.contains(name))
                        throw new IOException("动态依赖缺失或加载顺序错误");
                    if (tag == 14 && symbol == null && !lib.getFileName().toString().equals(name))
                        throw new IOException("依赖名称与 SONAME 不一致");
                }
            }
            if (symbol == null) return;
            ByteBuffer dynamicSymbols = section(channel, sections, symbols);
            names = section(channel, sections, sections.getInt(symbols * 64 + 40));
            for (int i = 0; i + 24 <= dynamicSymbols.capacity(); i += 24) {
                int info = dynamicSymbols.get(i + 4) & 0xff;
                int visibility = dynamicSymbols.get(i + 5) & 3;
                if (dynamicSymbols.getShort(i + 6) == 0 || (info != 0x12 && info != 0x22)
                        || (visibility != 0 && visibility != 3)) continue;
                int offset = dynamicSymbols.getInt(i);
                if (offset >= 0 && (long) offset + symbol.length() < names.capacity() && names.get(offset) == 'm'
                        && names.get(offset + symbol.length()) == 0 && symbol.equals(string(names, offset))) return;
            }
            throw new IOException("原生插件缺少 " + symbol + " 导出");
        }
    }
}
