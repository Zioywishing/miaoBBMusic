/* Test-only controlled slow/failing node. Never bundled into the application. */
#define _POSIX_C_SOURCE 200809L
#include "miaobb_plugin.h"
#include <math.h>
#include <stdlib.h>
#include <time.h>
#include <errno.h>
typedef struct { double delay_ms,fail;uint64_t epoch; } Delay;
static int32_t create(const MiaobbAudioFormat *format,void **out) {if (!format || !out) return MIAOBB_INVALID_ARGUMENT;*out=calloc(1,sizeof(Delay));return *out?MIAOBB_OK:MIAOBB_INTERNAL_ERROR;}
static int32_t parameter(void *pointer,uint32_t key,double value) {if (!pointer || !isfinite(value) || key>1 || value<0 || value>5000) return MIAOBB_INVALID_ARGUMENT;if (key==0)((Delay *)pointer)->delay_ms=value;else ((Delay *)pointer)->fail=value;return MIAOBB_OK;}
static int32_t process(void *pointer,MiaobbAudioSpan *block) {Delay *state=pointer;if (!state || !block || block->epoch!=state->epoch) return MIAOBB_INVALID_ARGUMENT;if (state->fail) return MIAOBB_INTERNAL_ERROR;struct timespec left={(time_t)(state->delay_ms/1000),(long)fmod(state->delay_ms*1000000,1000000000)};while (nanosleep(&left,&left)<0 && errno==EINTR) {}return MIAOBB_OK;}
static int32_t reset(void *pointer,uint64_t epoch) {if (!pointer)return MIAOBB_INVALID_ARGUMENT;((Delay *)pointer)->epoch=epoch;return MIAOBB_OK;}
static void destroy(void *pointer) {free(pointer);}
static const MiaobbStreamingAudioApi API={MIAOBB_ABI_VERSION,sizeof(API),"org.miaobb.examples.delay",create,parameter,process,reset,destroy};
__attribute__((visibility("default"))) const MiaobbStreamingAudioApi *miaobb_streaming_audio_v1(void) {return &API;}
