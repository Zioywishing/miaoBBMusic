/* Independent A/V node: audio passthrough plus GPU color gain. Only public ABI. */
#include "miaobb_plugin.h"
#include <stdlib.h>
#include <math.h>
typedef struct { MiaobbParameterEvent event;int has_event;const MiaobbMediaHostApi *host;MiaobbMediaHandle pending[2];double gain;uint64_t epoch;unsigned ended; } State;
static int32_t create(const MiaobbMediaNodeConfig *config,void **out) {
    if (!config || !out || !config->host || config->host->struct_size<sizeof(MiaobbMediaHostApi)) return MIAOBB_INVALID_ARGUMENT;
    State *state=calloc(1,sizeof(*state));if (!state) return MIAOBB_INTERNAL_ERROR;state->host=config->host;state->gain=1;*out=state;return MIAOBB_OK;
}
static int32_t ports(void *pointer,uint32_t direction,MiaobbMediaPort *ports,uint32_t *count) {
    if (!pointer || !count || direction>1) return MIAOBB_INVALID_ARGUMENT;
    if (!ports) { *count=2;return MIAOBB_OK; }if (*count<2) return MIAOBB_INVALID_ARGUMENT;
    ports[0]=(MiaobbMediaPort){.kind=MIAOBB_MEDIA_AUDIO,.flags=MIAOBB_PORT_OWNED_INPUT};
    ports[1]=(MiaobbMediaPort){.kind=MIAOBB_MEDIA_VIDEO,.storage_mask=6,.flags=MIAOBB_PORT_OWNED_INPUT};*count=2;return MIAOBB_OK;
}
static int32_t parameter(void *pointer,uint32_t key,double value) {if (!pointer || key || !isfinite(value) || value<0 || value>4) return MIAOBB_INVALID_ARGUMENT;((State *)pointer)->gain=value;return MIAOBB_OK;}
static int32_t submit(void *pointer,uint32_t port,MiaobbMediaHandle frame,uint32_t flags) {
    State *state=pointer;if (!state || port>1) return MIAOBB_INVALID_ARGUMENT;
    if (!frame && (flags&MIAOBB_AUDIO_EOS)) {state->ended|=1u<<port;return MIAOBB_OK;}
    if (state->pending[port]) return MIAOBB_AGAIN;
    const MiaobbMediaHostApi *host=state->host;void *context=host->context;
    if (port==0) {if (!(flags&MIAOBB_MEDIA_OWNED_INPUT)) host->retain(context,frame);state->pending[0]=frame;return MIAOBB_OK;}
    MiaobbMediaInfo info={0};int code=host->describe(context,frame,&info);if (code!=MIAOBB_OK || info.epoch!=state->epoch) return MIAOBB_INVALID_ARGUMENT;
    if (state->has_event && info.pts*(int64_t)info.time_base_num*1000000/info.time_base_den>=state->event.effective_us) {state->gain=state->event.value;state->has_event=0;}
    info.format=info.color_transfer==16 || info.color_transfer==18 ? MIAOBB_FORMAT_RGBA_F16 : MIAOBB_FORMAT_RGBA;
    info.flags=0;info.ready_fence_fd=-1;info.color_matrix=0;info.color_range=2;
    MiaobbMediaHandle output=0;code=host->allocate(context,&info,&output);if (code!=MIAOBB_OK) return code;
    code=host->gpu_compose(context,&frame,&state->gain,1,output);
    if (code!=MIAOBB_OK) {host->release(context,output);return code;}
    if (flags&MIAOBB_MEDIA_OWNED_INPUT) host->release(context,frame);
    state->pending[1]=output;return MIAOBB_OK;
}
static int32_t receive(void *pointer,MiaobbMediaOutput *out) {
    State *state=pointer;if (!state || !out) return MIAOBB_INVALID_ARGUMENT;
    for (unsigned port=0;port<2;++port) if (state->pending[port]) {*out=(MiaobbMediaOutput){port,state->pending[port]};state->pending[port]=0;return MIAOBB_OK;}
    return state->ended==3 ? MIAOBB_END : MIAOBB_AGAIN;
}
static int32_t reset(void *pointer,uint64_t epoch) {State *state=pointer;if (!state) return MIAOBB_INVALID_ARGUMENT;for (unsigned i=0;i<2;++i) if (state->pending[i]) {state->host->release(state->host->context,state->pending[i]);state->pending[i]=0;}state->epoch=epoch;state->ended=0;state->has_event=0;return MIAOBB_OK;}
static void destroy(void *pointer) {if (pointer) {reset(pointer,0);free(pointer);}}
static const MiaobbMediaNodeApi API={MIAOBB_ABI_VERSION,sizeof(API),0,create,ports,parameter,submit,receive,reset,destroy};
__attribute__((visibility("default"))) const MiaobbMediaNodeApi *miaobb_media_node_v1(void) {return &API;}

__attribute__((visibility("default"))) int32_t miaobb_parameter_event_v1(void *pointer,const MiaobbParameterEvent *event) {
    State *state=pointer;if (!state || !event || event->key || !isfinite(event->value) || event->value<0 || event->value>4 || state->epoch!=event->epoch) return MIAOBB_INVALID_ARGUMENT;state->event=*event;state->has_event=1;return MIAOBB_OK;
}
