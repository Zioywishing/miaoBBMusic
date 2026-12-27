// The author module exports one C entry point. The host knows nothing about MNN.
#include "mb_plugin.h"
#include "fast_model.hpp"
#include <cli.hpp>
#include <android/log.h>
#include <array>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <string>
#include <unistd.h>

namespace {
using namespace fast;
using Clock = std::chrono::steady_clock;
double millis(Clock::time_point start) {
    return std::chrono::duration<double, std::milli>(Clock::now() - start).count();
}

void poll(const MbCall *call) {
    require(!call->cancelled(call->context), "CANCELLED");
}
template <class F> int32_t guarded(const MbCall *call, F fn) noexcept {
    try {
        poll(call);
        fn();
        poll(call);
        return 0;
    } catch (const std::exception &e) {
        std::snprintf(call->error, call->capacity, "%.128s", e.what());
    } catch (...) {
        std::snprintf(call->error, call->capacity, "PLUGIN_ERROR");
    }
    return -1;
}

struct Engine {
    std::unique_ptr<Model> model;
    std::string root, cacheDir;
    Profile profile = karaokeFast;
    double prepareMs = 0;
    const char *cacheState = "off";
    bool playing = false;

    // Conversion runs once in the plugin worker, never in the audio callback.
    // Keep the ONNX until the native graph has been published successfully.
    std::string graph(const MbCall *call) {
        const std::string source = root + "/source", ready = root + "/ready";
        if (access(ready.c_str(), R_OK) != 0) {
            modelConfig config;
            config.model = modelConfig::ONNX;
            config.modelFile = source;
            config.MNNModel = root + "/converting.mnn";
            unlink(config.MNNModel.c_str());
            require(MNN::Cli::convertModel(config), "CONVERSION");
            poll(call);
            require(rename(config.MNNModel.c_str(), ready.c_str()) == 0, "STORAGE");
        }
        unlink(source.c_str());
        return ready;
    }
    void load(const MbCall *call) {
        if (model) return;
        auto start = Clock::now();
        const std::string cache = cacheDir + "/opencl.bin", temp = cacheDir + "/opencl.tmp";
        const auto path = graph(call);
        bool supplied = false;
        {
            std::ifstream in(cache, std::ios::binary | std::ios::ate);
            if (in && in.tellg() > 0 && in.tellg() <= 64 * 1024 * 1024) {
                in.seekg(0);
                std::ofstream out(temp, std::ios::binary | std::ios::trunc);
                out << in.rdbuf();
                out.close();
                supplied = bool(out);
            }
        }
        if (!supplied) unlink(temp.c_str());
        for (int attempt = 0;; ++attempt) {
            poll(call);
            try {
                model = std::make_unique<Model>(path.c_str(), temp.c_str(), profile);
                poll(call);
                break;
            } catch (...) {
                model.reset();
                unlink(temp.c_str());
                if (attempt || !supplied) throw;
                supplied = false;
                unlink(cache.c_str());
            }
        }
        cacheState = supplied ? "supplied" : "off";
        if (model->updateCache() && rename(temp.c_str(), cache.c_str()) == 0)
            cacheState = supplied ? "refreshed" : "created";
        else unlink(temp.c_str());
        prepareMs = millis(start);
        __android_log_print(ANDROID_LOG_INFO, "MBX.Fast",
            "backend=OpenCL_FP32 cache=%s prepare_ms=%.2f", cacheState, prepareMs);
    }
    Stems separate(const Samples &input, int hz, const MbCall *call) {
        return Dsp(profile).separate(input, hz, [&](const Samples &x) { return model->run(x); },
                              [&]() { poll(call); });
    }
    double measure(const MbCall *call, bool window) {
        poll(call);
        Samples signal(window ? 277440 * 2 : profile.size(), 0.f);
        for (size_t i = 0; i < signal.size(); ++i) signal[i] = .125f * std::sin(.012f * i);
        auto start = Clock::now();
        if (window) separate(signal, 48000, call);
        else model->run(signal);
        return millis(start);
    }
};

void *create() noexcept { try { return new Engine; } catch (...) { return nullptr; } }
void destroy(void *p) noexcept { delete static_cast<Engine *>(p); }

int32_t prepare(void *p, const char *directory, const char *cache, const MbCall *call) {
    return guarded(call, [&]() {
        auto &e = *static_cast<Engine *>(p);
        e.root = directory;
        const auto id = e.root.substr(e.root.rfind('/') + 1);
        if (id == "uvr-karaoke-v2") e.profile = karaoke2;
        else if (id == "uvr-inst-hq3") e.profile = instrumentalHQ3;
        else require(id == "uvr-karaoke-fast", "UNKNOWN_MODEL");
        e.cacheDir = cache;
        e.load(call);
    });
}
int32_t processWindow(void *p, const MbWindow *w, const MbCall *call) {
    return guarded(call, [&]() {
        auto &e = *static_cast<Engine *>(p);
        require(bool(e.model), "NOT_READY");
        e.playing = true;
        const size_t count = size_t(w->frames) * 2;
        validate(count, w->sample_rate);
        auto start = Clock::now();
        Samples input(w->input, w->input + count);
        auto stems = e.separate(input, w->sample_rate, call);
        std::copy(stems.vocals.begin(), stems.vocals.end(), w->output);
        __android_log_print(ANDROID_LOG_INFO, "MBX.Fast",
            "window_ms=%.2f frames=%u hz=%u pts_us=%lld", millis(start), w->frames, w->sample_rate,
            static_cast<long long>(w->pts_us));
    });
}
int32_t task(void *p, const char *name, const float *, uint32_t, char *out, uint32_t cap,
             const MbCall *call) {
    return guarded(call, [&]() {
        auto &e = *static_cast<Engine *>(p);
        const std::string id(name);
        double median = 0, duration = 0;
        if (id == "warm" || id == "window") require(!e.playing, "PLAYBACK_BUSY");
        if (id == "warm") {
            std::array<double, 3> times{};
            for (auto &t : times) t = e.measure(call, false);
            std::sort(times.begin(), times.end());
            median = times[1];
        } else if (id == "window") duration = e.measure(call, true);
        else require(id == "cold" || id == "startup", "UNKNOWN_TASK");
        int n = std::snprintf(out, cap,
            R"({"ok":true,"test":"%s","backend":"MNN OpenCL FP32","cacheState":"%s","readyMs":%.2f,"medianMs":%.2f,"windowMs":%.2f})",
            name, e.cacheState, e.prepareMs, median, duration);
        require(n > 0 && uint32_t(n) < cap, "TASK_OUTPUT");
    });
}
const MbPlugin api{1, sizeof(MbPlugin), create, destroy, nullptr, nullptr, nullptr, processWindow, task, nullptr, prepare};
} // namespace
extern "C" const MbPlugin *mb_plugin_v1() { return &api; }
