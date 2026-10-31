#include "miaobb_plugin.h"
#include <math.h>
#include <stdlib.h>

typedef struct { float ceiling; uint64_t epoch; MiaobbAudioFormat format; } Clip;
static int32_t create(const MiaobbAudioFormat *format, void **instance) {
    if (!format || !instance || !format->channels || !format->sample_rate || !format->max_frames) return MIAOBB_INVALID_ARGUMENT;
    Clip *state = calloc(1, sizeof(Clip));
    if (!state) return -3;
    state->ceiling = 1; state->format = *format; *instance = state; return MIAOBB_OK;
}
static int32_t parameter(void *instance, uint32_t key, double value) {
    if (!instance || key != 0 || !isfinite(value) || value <= 0 || value > 1) return MIAOBB_INVALID_ARGUMENT;
    ((Clip *)instance)->ceiling = (float)value; return MIAOBB_OK;
}
static int32_t process(void *instance, MiaobbAudioSpan *block) {
    if (!instance || !block || !block->data) return MIAOBB_INVALID_ARGUMENT;
    Clip *state = instance;
    size_t samples = (size_t)block->frames * block->channels;
    if (block->channels != state->format.channels || block->sample_rate != state->format.sample_rate ||
        block->frames > state->format.max_frames || samples > block->capacity_samples || block->epoch != state->epoch) return MIAOBB_INVALID_ARGUMENT;
    for (size_t i=0; i<samples; ++i) {
        float value = block->data[i];
        block->data[i] = value > state->ceiling ? state->ceiling : value < -state->ceiling ? -state->ceiling : value;
    }
    return MIAOBB_OK;
}
static int32_t reset(void *instance, uint64_t epoch) {
    if (!instance) return MIAOBB_INVALID_ARGUMENT;
    ((Clip *)instance)->epoch = epoch; return MIAOBB_OK;
}
static void destroy(void *instance) { free(instance); }
static const MiaobbStreamingAudioApi API = {MIAOBB_ABI_VERSION, sizeof(MiaobbStreamingAudioApi), "org.miaobb.examples.clip", create, parameter, process, reset, destroy};
__attribute__((visibility("default"))) const MiaobbStreamingAudioApi *miaobb_streaming_audio_v1(void) { return &API; }
