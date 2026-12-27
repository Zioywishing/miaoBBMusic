// Task-only provider. Sum an offline Hann analysis window without touching PCM.
#include "mb_plugin.h"
#include <cmath>
#include <cstdio>
#include <cstring>
#include <new>

namespace {
void *create() noexcept { return new (std::nothrow) int(0); }
void destroy(void *p) noexcept { delete static_cast<int *>(p); }
int32_t task(void *p, const char *id, const float *, uint32_t, char *out,
             uint32_t capacity, const MbCall *call) noexcept {
    if (std::strcmp(id, "check")) return MB_UNSUPPORTED;
    constexpr int frames = 4096;
    double sum = 0, squares = 0;
    for (int i = 0; i < frames; ++i) {
        if (!(i % 64) && call->cancelled(call->context)) return MB_CANCELLED;
        const double w = 0.5 - 0.5 * std::cos(6.283185307179586 * i / frames);
        sum += w;
        squares += w * w;
    }
    const int count = ++*static_cast<int *>(p);
    const int n = std::snprintf(out, capacity,
        R"({"ok":true,"message":"汉宁窗计算完成","runs":%d,"frames":%d,"gain":%.6f,"rms":%.6f})",
        count, frames, sum / frames, std::sqrt(squares / frames));
    return n > 0 && uint32_t(n) < capacity ? MB_OK : MB_ERROR;
}
const MbPlugin api{1, sizeof(MbPlugin), create, destroy, nullptr, nullptr, nullptr, nullptr, task};
}
extern "C" const MbPlugin *mb_plugin_v1() { return &api; }
