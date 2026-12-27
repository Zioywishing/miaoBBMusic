// Standalone MBX variant. Share the exact same stereo algorithm as the APK.
#include "mb_plugin.h"
#include "prism.h"

#include <algorithm>
#include <chrono>
#include <cstdio>
#include <cstring>
#include <mutex>
#include <new>
#include <thread>

namespace {
struct Reading {
    double seconds = 0;
    double squares = 0;
    uint64_t samples = 0;
    int peak = 0;
};
struct Prism {
    float width = -1, gain = -1;
    std::mutex lock;
    bool measuring = false;
    Reading reading;
};

void *create() noexcept { return new (std::nothrow) Prism; }
void destroy(void *p) noexcept { delete static_cast<Prism *>(p); }
void reset(void *p) noexcept {
    auto &s = *static_cast<Prism *>(p);
    s.width = s.gain = -1;
}

int32_t process(void *p, const MbBlock *block) noexcept {
    if (!block->pcm || !block->frames || !block->channels || !block->sample_rate ||
        block->param_count != 2 || !block->params) return MB_ERROR;
    auto &s = *static_cast<Prism *>(p);
    const float width = block->params[0], gain = block->params[1];
    auto meter = prism::process(block->pcm, block->frames, block->channels,
                                s.width < 0 ? width : s.width, width,
                                s.gain < 0 ? gain : s.gain, gain);
    s.width = width;
    s.gain = gain;
    // The task owns the snapshot lock for only a few assignments at a time.
    // Never make the audio worker wait for a measurement or a JSON allocation.
    std::unique_lock<std::mutex> hold(s.lock, std::try_to_lock);
    if (hold && s.measuring && s.reading.seconds < 5) {
        s.reading.seconds += double(block->frames) / block->sample_rate;
        s.reading.samples += uint64_t(block->frames) * block->channels;
        s.reading.squares += meter.squares;
        s.reading.peak = std::max(s.reading.peak, meter.peak);
    }
    return MB_OK;
}

double db(double value) noexcept {
    return 20.0 * std::log10(std::max(1e-6, value / 32768.0));
}

int32_t profile(void *p, const char *id, const float *, uint32_t, char *out,
                uint32_t capacity, const MbCall *call) noexcept {
    using Clock = std::chrono::steady_clock;
    using namespace std::chrono_literals;
    if (std::strcmp(id, "profile")) return MB_UNSUPPORTED;
    auto &s = *static_cast<Prism *>(p);
    const auto start = Clock::now();
    {
        std::lock_guard<std::mutex> lock(s.lock);
        if (s.measuring) return MB_NOT_READY;
        s.measuring = true;
        s.reading = {};
    }
    Reading result;
    for (;;) {
        const bool cancelled = call->cancelled(call->context);
        const auto elapsed = Clock::now() - start;
        {
            std::lock_guard<std::mutex> lock(s.lock);
            result = s.reading;
            if (cancelled || result.seconds >= 5 || (!result.samples && elapsed > 4s) || elapsed > 12s) {
                s.measuring = false;
                if (cancelled) return MB_CANCELLED;
                break;
            }
        }
        std::this_thread::sleep_for(25ms);
    }
    int written;
    if (result.seconds < 5) {
        written = std::snprintf(out, capacity, R"({"message":"请保持播放，再开始测量"})");
    } else {
        written = std::snprintf(out, capacity, R"({"rmsDb":%.1f,"peakDb":%.1f,"seconds":%.6f})",
                                db(std::sqrt(result.squares / result.samples)),
                                db(result.peak), result.seconds);
    }
    return written > 0 && uint32_t(written) < capacity ? MB_OK : MB_ERROR;
}

const MbPlugin api{1, sizeof(MbPlugin), create, destroy, reset, process, nullptr, nullptr, profile};
} // namespace
extern "C" const MbPlugin *mb_plugin_v1() { return &api; }
