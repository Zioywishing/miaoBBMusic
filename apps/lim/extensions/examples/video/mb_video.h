#ifndef MIAOBILI_MBX_VIDEO_H
#define MIAOBILI_MBX_VIDEO_H
#include <stdint.h>
#ifdef __ANDROID__
#include <android/hardware_buffer.h>
#else
typedef struct AHardwareBuffer AHardwareBuffer;
#endif

#ifdef __cplusplus
extern "C" {
#endif

/*
 * video-v1. Only the worker loads this table. Supply an Android 4x5 row-major
 * RGBA matrix, with additive offsets in 0..255 units and an unchanged alpha
 * row. Inputs are borrowed for the duration of the call.
 *
 * The optional conformance path receives two distinct, non-protected RGBA8888
 * buffers, with CPU_READ_OFTEN and CPU_WRITE_OFTEN respectively. Frames are
 * ready for access on entry. Complete writes before returning, respect stride,
 * and return nonzero on failure. The absolute deadline uses CLOCK_MONOTONIC.
 * This preview only hands out generated test frames, never decoder surfaces.
 */
typedef struct {
    uint32_t abi, size;
    int32_t (*matrix)(const float *parameters, uint32_t count, float rgba[20]);
    int32_t (*frame)(AHardwareBuffer *input, AHardwareBuffer *output,
                     const float rgba[20], int64_t deadline_ns);
} MbVideo;

typedef const MbVideo *(*MbVideoEntry)(void);
__attribute__((visibility("default"))) const MbVideo *mb_video_v1(void);

#ifdef __cplusplus
}
#endif
#endif
