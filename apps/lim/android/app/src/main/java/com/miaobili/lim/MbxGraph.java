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
    interface Effect {
        void reset();
        void sample(double[] frame,int rate,boolean stereo);
    }
    interface Resolver {
        Effect create(String id,JSONObject values) throws JSONException;
    }
    private final Step[] program;
    private final double[][] registers;
    private final int output;
    final String split;
    private MbxGraph(Compiler c, int output) {
        split = c.split;
        this.output = output;
        program = c.program.toArray(new Step[0]);
        registers = new double[2 + program.length][2];
    }

    static MbxGraph compile(JSONObject scene, String owner, Resolver resolver) throws JSONException {
        if ("dry".equals(scene.optString("preset")) && !scene.has("nodes")) return null;
        Compiler c = new Compiler(scene, owner,resolver);
        int out = c.input("output.audio");
        if (!c.wires.isEmpty()) throw bad("无效或未使用的输入 " + c.wires.keySet().iterator().next());
        if (c.program.size() + 1 != c.nodes.size()) throw bad("有未连接到输出的节点");
        return new MbxGraph(c, out);
    }

    private static JSONException bad(String detail) { return new JSONException("场景未应用，" + detail); }
    private static final class Compiler {
        final Map<String,JSONObject> nodes = new HashMap<>();
        final Map<String,String> wires = new HashMap<>();
        final Map<String,Integer> registers = new HashMap<>();
        final ArrayList<Step> program = new ArrayList<>();
        final Set<String> visiting = new HashSet<>();
        final Resolver resolver;
        String split;
        Compiler(JSONObject scene, String owner,Resolver resolver) throws JSONException {
            this.resolver=resolver;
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
            int a, b = -1;
            Effect effect = null;
            boolean swapped = false;
            if ("host.mixer".equals(kind)) {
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
                effect = resolver.create(kind,p);
                if (effect == null) throw bad("未安装该节点 " + kind);
            }
            int register = 2 + program.size();
            program.add(new Step(effect, a, b, swapped));
            registers.put(from,register);
            visiting.remove(name);
            return register;
        }
    }

    private static final class Step {
        final Effect effect;
        final int a,b;
        final boolean swap;
        Step(Effect effect,int a,int b,boolean swap) {
            this.effect=effect;this.a=a;this.b=b;this.swap=swap;
        }
    }

    void reset() {
        for(Step step:program) if(step.effect!=null)step.effect.reset();
    }
    void input(int channel,float voice,float music) {
        registers[0][channel]=voice;
        registers[1][channel]=music;
    }
    double[] run(int rate,boolean stereo,float voice,float music) {
        if(!stereo){registers[0][1]=registers[0][0];registers[1][1]=registers[1][0];}
        int index=2;
        for(Step step:program) {
            double[] target=registers[index++],a=registers[step.a];
            if(step.effect==null){
                double[] b=registers[step.b];
                for(int i=0;i<2;i++)
                    target[i]=a[i]*(step.swap?music:voice)+b[i]*(step.swap?voice:music);
            }else{
                target[0]=a[0];target[1]=a[1];
                step.effect.sample(target,rate,stereo);
                if(!Double.isFinite(target[0]) || !Double.isFinite(target[1]))throw new ArithmeticException("音效输出无效");
            }
        }
        return registers[output];
    }
}
