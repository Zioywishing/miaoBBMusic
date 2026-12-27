// Mathematical mid/side split for testing port routing. This is not a vocal model.
#include "mb_plugin.h"
#include <cstring>
#include <new>

namespace {
struct Split {};
void *create() noexcept { return new (std::nothrow) Split; }
void destroy(void *p) noexcept { delete static_cast<Split *>(p); }

int32_t split(void *, const MbPorts *ports, const MbCall *call) noexcept {
    if (ports->size < sizeof(MbPorts) || ports->input_count != 1 || ports->output_count != 2)
        return MB_UNSUPPORTED;
    const MbInput &input = ports->inputs[0];
    if (std::strcmp(input.id, "original") || input.channels != 2 || input.format != MB_PCM_F32LE ||
        input.capacity_frames < input.frames || !input.samples) return MB_UNSUPPORTED;
    MbOutput *mid = nullptr, *side = nullptr;
    for (uint32_t i = 0; i < ports->output_count; ++i) {
        MbOutput &out = ports->outputs[i];
        if (out.channels != input.channels || out.format != input.format ||
            out.sample_rate != input.sample_rate || out.pts_us != input.pts_us ||
            out.capacity_frames < input.frames || !out.samples) return MB_UNSUPPORTED;
        if (!std::strcmp(out.id, "vocal")) mid = &out;
        if (!std::strcmp(out.id, "backing")) side = &out;
    }
    if (!mid || !side) return MB_UNSUPPORTED;
    for (uint32_t frame = 0; frame < input.frames; ++frame) {
        if (!(frame % 1024) && call->cancelled(call->context)) return MB_CANCELLED;
        const uint32_t i = 2 * frame;
        const float left = input.samples[i], right = input.samples[i + 1];
        const float center = 0.5f * left + 0.5f * right;
        mid->samples[i] = mid->samples[i + 1] = center;
        side->samples[i] = left - center;
        side->samples[i + 1] = right - center;
    }
    mid->frames = side->frames = input.frames;
    return MB_OK;
}

const MbPlugin api{1, sizeof(MbPlugin), create, destroy, nullptr, nullptr, nullptr, nullptr, nullptr, split};
}
extern "C" const MbPlugin *mb_plugin_v1() { return &api; }
