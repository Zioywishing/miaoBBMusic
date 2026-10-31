#include "miaobb_plugin.h"
#include <math.h>
#include <stdlib.h>

typedef struct { MiaobbParameterEvent event;int pending;float target;uint64_t ramp_left;float gain; uint64_t epoch; MiaobbAudioFormat format; } Gain;
static int32_t create(const MiaobbAudioFormat *format, void **instance) {
    if (!format || !instance || !format->channels || !format->sample_rate || !format->max_frames) return MIAOBB_INVALID_ARGUMENT;
    Gain *state = calloc(1, sizeof(Gain));
    if (!state) return -3;
    state->gain = 1; state->target = 1; state->format = *format; *instance = state; return MIAOBB_OK;
}
static int32_t parameter(void *instance, uint32_t key, double value) {
    if (!instance || key != 0 || !isfinite(value) || value < 0 || value > 4) return MIAOBB_INVALID_ARGUMENT;
    ((Gain *)instance)->gain = (float)value;((Gain *)instance)->target=(float)value;((Gain *)instance)->pending=0;((Gain *)instance)->ramp_left=0; return MIAOBB_OK;
}
static int32_t process(void *instance, MiaobbAudioSpan *block) {
    if (!instance || !block || !block->data) return MIAOBB_INVALID_ARGUMENT;
    Gain *state = instance;
    size_t samples = (size_t)block->frames * block->channels;
    if (block->channels != state->format.channels || block->sample_rate != state->format.sample_rate ||
        block->frames > state->format.max_frames || samples > block->capacity_samples || block->epoch != state->epoch) return MIAOBB_INVALID_ARGUMENT;
    for (uint32_t frame=0;frame<block->frames;++frame) {
        int64_t time=(block->pts_frames+(int64_t)frame)*1000000/block->sample_rate;
        if (state->pending && time>=state->event.effective_us) {state->target=(float)state->event.value;state->ramp_left=state->event.ramp_us*block->sample_rate/1000000;state->pending=0;}
        if (state->ramp_left) {state->gain+=(state->target-state->gain)/(float)state->ramp_left;--state->ramp_left;}else state->gain=state->target;
        for (uint32_t channel=0;channel<block->channels;++channel) block->data[(size_t)frame*block->channels+channel]*=state->gain;
    }
    return MIAOBB_OK;
}
static int32_t reset(void *instance, uint64_t epoch) {
    if (!instance) return MIAOBB_INVALID_ARGUMENT;
    Gain *state=instance;state->epoch=epoch;state->pending=0;state->ramp_left=0; return MIAOBB_OK;
}
static void destroy(void *instance) { free(instance); }
static const MiaobbStreamingAudioApi API = {MIAOBB_ABI_VERSION, sizeof(MiaobbStreamingAudioApi), "org.miaobb.examples.gain", create, parameter, process, reset, destroy};
__attribute__((visibility("default"))) const MiaobbStreamingAudioApi *miaobb_streaming_audio_v1(void) { return &API; }

__attribute__((visibility("default"))) int32_t miaobb_parameter_event_v1(void *instance,const MiaobbParameterEvent *event) {
    Gain *state=instance;if (!state || !event || event->struct_size<sizeof(*event) || event->key || !isfinite(event->value) || event->value<0 || event->value>4 || event->epoch!=state->epoch) return MIAOBB_INVALID_ARGUMENT;
    state->event=*event;state->pending=1;return MIAOBB_OK;
}
