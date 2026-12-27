package com.miaobili.lim;

import org.json.JSONArray;
import org.json.JSONException;
import org.json.JSONObject;

import java.util.ArrayList;
import java.util.HashMap;
import java.util.HashSet;
import java.util.Map;
import java.util.Set;

/**
 * Compile a named-port scene completely before publishing it. One stereo splitter
 * supplies registers 0 and 1. Fanout reads the same sample, so e.g. two consumers
 * share one stateful pitch shifter when they reference the same instance.
 * The playback thread alone owns the registers and histories. No JSON, JNI, locks
 * or memory allocation in the sample loop.
 */
final class MbxGraph {
    private static final int MIX = 0, GAIN = 1, LOW = 2, ROOM = 3, PITCH = 4, COMPRESS = 5;
    private final Step[] program;
    private final float[] registers;
    private final int output;
    final String split;
    private MbxGraph(Compiler c, int output) {
        split = c.split;
        this.output = output;
        program = c.program.toArray(new Step[0]);
        registers = new float[2 + program.length];
    }

    static MbxGraph compile(JSONObject scene, String owner) throws JSONException {
        if ("dry".equals(scene.optString("preset")) && !scene.has("nodes")) return null;
        Compiler c = new Compiler(scene, owner);
        int out = c.input("output.audio");
        if (!c.wires.isEmpty()) throw bad("无效或未使用的输入 " + c.wires.keySet().iterator().next());
        if (c.program.size() + 1 != c.nodes.size()) throw bad("有未连接到输出的节点");
        return new MbxGraph(c, out);
    }

    static JSONObject preset(String id, String owner) throws JSONException {
        JSONObject scene = new JSONObject().put("preset", id);
        if (id.equals("dry")) return scene;
        if (!(id.equals("room") || id.equals("pitch") || id.equals("music"))) throw bad("预设不存在");
        JSONArray nodes = new JSONArray().put(node("split", owner));
        JSONArray edges = new JSONArray().put(edge("source.audio", "split.original"));
        String voice = "split.vocal", music = "split.backing";
        if (id.equals("pitch")) {
            nodes.put(node("shift", "host.pitch"));
            edges.put(edge(voice, "shift.in"));
            voice = "shift.out";
        }
        if (id.equals("room") || id.equals("pitch")) {
            nodes.put(node("room", "host.reverb"));
            edges.put(edge(voice, "room.in"));
            voice = "room.out";
        }
        if (id.equals("music")) {
            nodes.put(node("eq", "host.equalizer"));
            edges.put(edge(music, "eq.in"));
            music = "eq.out";
        }
        nodes.put(node("mix", "host.mixer"));
        edges.put(edge(voice, "mix.voice")).put(edge(music, "mix.music")).put(edge("mix.out", "output.audio"));
        return scene.put("nodes", nodes).put("edges", edges);
    }

    private static JSONObject node(String id, String kind) throws JSONException {
        return new JSONObject().put("instanceId", id).put("pluginId", kind);
    }
    private static JSONArray edge(String a, String b) { return new JSONArray().put(a).put(b); }
    private static JSONException bad(String detail) { return new JSONException("场景未应用，" + detail); }
    private static float number(JSONObject config, String key, float fallback, float lo, float hi)
            throws JSONException {
        if (!config.has(key)) return fallback;
        Object v = config.get(key);
        if (!(v instanceof Number n) || !Double.isFinite(n.doubleValue()) || n.doubleValue() < lo
                || n.doubleValue() > hi) throw bad("参数超出范围 " + key);
        return n.floatValue();
    }

    private static final class Compiler {
        final Map<String,JSONObject> nodes = new HashMap<>();
        final Map<String,String> wires = new HashMap<>();
        final Map<String,Integer> registers = new HashMap<>();
        final ArrayList<Step> program = new ArrayList<>();
        final Set<String> visiting = new HashSet<>();
        String split;
        Compiler(JSONObject scene, String owner) throws JSONException {
            JSONArray list = scene.getJSONArray("nodes"), links = scene.getJSONArray("edges");
            if (list.length() < 1 || list.length() > 32 || links.length() > 66) throw bad("场景大小超出限制");
            for (int i = 0; i < list.length(); i++) {
                JSONObject spec = list.getJSONObject(i);
                String name = spec.getString("instanceId");
                if (!name.matches("[A-Za-z][A-Za-z0-9_-]{0,63}") || name.equals("output") ||
                        name.equals("source") || nodes.put(name,spec) != null) throw bad("实例名无效或重复 " + name);
                if (owner.equals(spec.getString("pluginId"))) {
                    if (split != null) throw bad("每个场景只能选一个分离器");
                    split = name;
                }
            }
            if (split == null) throw bad("未找到当前分离器");
            for (int i = 0; i < links.length(); i++) {
                JSONArray link = links.getJSONArray(i);
                String to = link.getString(1);
                if (link.length() != 2 || wires.put(to, link.getString(0)) != null) throw bad("端口重复写入 " + to);
            }
            if (!"source.audio".equals(wires.remove(split + ".original"))) throw bad("原始音频未接到 " + split);
            registers.put(split + ".vocal", 0);
            registers.put(split + ".backing", 1);
        }

        int input(String target) throws JSONException {
            String from = wires.remove(target);
            if (from == null) throw bad("缺少输入 " + target);
            Integer ready = registers.get(from);
            if (ready != null) return ready;
            if (!from.endsWith(".out")) throw bad("输出端口无效 " + from);
            String name = from.substring(0,from.length()-4);
            JSONObject node = nodes.get(name);
            if (node == null || name.equals(split)) throw bad("上游实例缺失 " + from);
            if (!visiting.add(name)) throw bad("发现环路 " + name);
            String kind = node.getString("pluginId");
            JSONObject p = node.optJSONObject("parameters");
            if (p == null) p = new JSONObject();
            int op, a, b = -1;
            float value = 0f;
            boolean swapped = false;
            if ("host.mixer".equals(kind)) {
                op = MIX;
                a = input(name + ".voice");
                b = input(name + ".music");
                JSONObject g = node.optJSONObject("gains");
                if (g != null) {
                    String v = g.getString("voice"), m = g.getString("music");
                    swapped = v.equals(split + ".instrumental") && m.equals(split + ".vocals");
                    if (!swapped && !(v.equals(split + ".vocals") && m.equals(split + ".instrumental")))
                        throw bad("混音器增益映射无效 " + name);
                }
            } else {
                a = input(name + ".in");
                switch (kind) {
                    case "host.gain": op = GAIN; value = number(p,"gain",1,0,4); break;
                    case "host.dynamics": op = COMPRESS; value = number(p,"threshold",.55f,.05f,1); break;
                    case "host.equalizer": op = LOW; value = number(p,"bass",.35f,-1,2); break;
                    case "host.reverb": op = ROOM; value = number(p,"wet",.29f,0,1); break;
                    case "host.pitch": op = PITCH; value = number(p,"semitones",2,-12,12); break;
                    default: throw bad("未安装该节点 " + kind);
                }
            }
            int register = 2 + program.size();
            program.add(new Step(op, a, b, value, swapped));
            registers.put(from,register);
            visiting.remove(name);
            return register;
        }
    }

    private static final class Step {
        final int op, a, b;
        final float amount;
        final boolean swap;
        final float[][] delay;
        final int[] head = new int[2], filled = new int[2];
        final float[] memory = new float[2], phase = new float[2];
        Step(int op, int a, int b, float value, boolean swap) {
            this.op = op; this.a = a; this.b = b; this.swap = swap;
            amount = op == PITCH ? (float)(1 - Math.pow(2,value/12.0)) : value;
            delay = op == PITCH || op == ROOM ? new float[2][4096] : null;
        }
        void reset() {
            for (int i=0;i<2;i++) {
                head[i] = filled[i] = 0;
                phase[i] = memory[i] = 0;
            }
        }
        float read(int ch, float lag) {
            int k = (int)lag;
            if (k + 1 > filled[ch]) return 0;
            int pos = head[ch] - k;
            float v = delay[ch][pos & 4095];
            return v + (delay[ch][(pos - 1) & 4095] - v) * (lag - k);
        }
        void write(int ch, float x) {
            delay[ch][head[ch]] = x;
            head[ch] = (head[ch] + 1) & 4095;
            if (filled[ch] < 4096) filled[ch]++;
        }
        float run(float[] regs, int ch, int rate, float v, float m) {
            float x = regs[a];
            switch (op) {
                case MIX: return swap ? x * m + regs[b] * v : x * v + regs[b] * m;
                case GAIN: return x * amount;
                case LOW:
                    memory[ch] += (.023f * 48000f / rate) * (x - memory[ch]);
                    return x + amount * memory[ch];
                case COMPRESS:
                    float d = Math.abs(x) - amount;
                    return d <= 0 ? x : Math.copySign(amount + .25f * d, x);
                case ROOM:
                    float echo = .61f * read(ch,rate * (ch == 0 ? .037f : .041f))
                            + .39f * read(ch,rate * .057f);
                    memory[ch] += .46f * (echo - memory[ch]);
                    write(ch, x + .58f * memory[ch]);
                    return x + amount * memory[ch];
                case PITCH:
                    if (amount == 0f) return x;
                    // Two moving delay taps with complementary triangular windows.
                    float n = .036f * rate;
                    float t = phase[ch], u = t < .5f ? t+.5f : t-.5f;
                    float w = 1 - Math.abs(2*t-1);
                    float wet = read(ch,2+t*n)*w + read(ch,2+u*n)*(1-w);
                    float ready = Math.min(1f, Math.max(0,(filled[ch]-n-3)*.003f));
                    write(ch,x);
                    t += amount/n;
                    phase[ch] = t >= 1 ? t-1 : t < 0 ? t+1 : t;
                    return x + (wet-x)*ready;
                default: return x;
            }
        }
    }

    void reset() {
        for (Step step: program) step.reset();
    }

    float sample(float voice, float backing, int ch, int rate, float voiceGain, float backingGain) {
        registers[0] = voice;
        registers[1] = backing;
        for (int i=0;i<program.length;i++)
            registers[2+i] = program[i].run(registers, ch, rate, voiceGain, backingGain);
        return registers[output];
    }
}
