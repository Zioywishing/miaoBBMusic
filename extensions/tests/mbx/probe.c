// Probe the adapter's metadata contract. With SHORT_TABLE, even a non-null
// function outside the advertised table is inaccessible to the host.
#include "mb_plugin.h"
#include <math.h>
#include <stddef.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

static void *create(void) { return calloc(1, sizeof(int)); }
static void reset(void *p) { ++*(int *)p; }
static int32_t prepare(void *p, const char *assets, const char *cache, const MbCall *call) {
    return !p || !assets || !cache || call->cancelled(call->context);
}
static int32_t window(void *p, const MbWindow *w, const MbCall *call) {
    if (!p || call->cancelled(call->context)) return MB_CANCELLED;
    for (unsigned i = 0; i < 2 * w->frames; i++) w->output[i] = 0.25f * w->input[i];
    return MB_OK;
}
static int32_t task(void *p, const char *id, const float *args, uint32_t count,
                    char *out, uint32_t capacity, const MbCall *call) {
    (void)args;
    if (strcmp(id, "status") || count || call->cancelled(call->context)) return MB_ERROR;
    int n = snprintf(out, capacity, "{\"resets\":%d}", *(int *)p);
    return n < 0 || (unsigned)n >= capacity;
}
static int32_t ports(void *p, const MbPorts *r, const MbCall *call) {
    if (r->input_count == 2 && r->output_count == 3) {
        if (strcmp(r->inputs[0].id, "left") || strcmp(r->inputs[1].id,"right")) return MB_ERROR;
        for (unsigned k=0;k<3;k++) {
            const MbInput *input=r->inputs+(k&1);
            MbOutput *output=r->outputs+k;
            output->frames=input->frames;
            for (unsigned i=0;i<input->frames*2;i++) output->samples[i]=input->samples[i];
        }
        return MB_OK;
    }
    if (r->output_count == 2 && r->param_count == 1) {
        // No non-successful call may publish this partial result.
        r->outputs[0].samples[0] = NAN;
        return (int)(r->params[0] * 4);
    }
    if (*(int *)p != 1 || r->epoch != 7 || !r->deadline_ns || r->param_count != 1 ||
        r->input_count != 1 || r->output_count != 1 || call->cancelled(call->context))
        return MB_ERROR;
    const MbInput *in = r->inputs;
    MbOutput *out = r->outputs;
    if (strcmp(in->id, "in") || strcmp(out->id, "out") || in->pts_us != 1000000 ||
        out->pts_us != in->pts_us || in->sample_rate != 48000 || out->channels != 2)
        return MB_ERROR;
    if (r->params[0] == 0) return MB_SKIP;
    for (unsigned i = 0; i < 2 * in->frames; i++) out->samples[i] = in->samples[i] * r->params[0];
    out->frames = in->frames;
    if (r->params[0] == 1) out->samples[0] = NAN;
    if (r->params[0] == 0.75f) --out->frames;
    return MB_OK;
}
static int32_t prepare_model(void *p, const char *model, const char *cache, const MbCall *call) {
    return prepare(p, model, cache, call) || strcmp(model, "selected");
}
static const MbPlugin api = {
#ifdef INVALID_ABI
    1, sizeof(MbPlugin),
#elif defined(SHORT_TABLE)
    2, offsetof(MbPlugin, ports),
#else
    2, sizeof(MbPlugin),
#endif
    create, free, reset, NULL, prepare, window, task, ports, prepare_model
};
MBX_EXPORT_TABLE("mbx.audio",api)
