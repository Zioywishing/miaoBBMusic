#ifndef MIAOBILI_MBX_VIDEO_V2_H
#define MIAOBILI_MBX_VIDEO_V2_H
#include "mbx.h"
#ifdef __cplusplus
extern "C" {
#endif

/* video.frames, ARM64. The host owns a dedicated GLES 3 context on the worker
 * thread. No JNI, Surface, decoder, playback clock or IPC code in the plugin.
 * Textures are GL_TEXTURE_2D, RGBA8 SDR, normalized UVs (bottom left origin).
 * The host applies crop and bypasses rotated streams. Alpha must remain opaque.
 * All inputs, paths, texture names and the output framebuffer are borrowed
 * for this call only. Never delete, modify or retain input storage. Draw the
 * entire target. The host waits for GPU completion on the worker thread.
 * Check CLOCK_MONOTONIC against deadline_ns before expensive work. */
enum { MBV_FILTER=1, MBV_TEMPORAL=2, MBV_INTERPOLATE=3 };
enum { MBV_OK=0, MBV_SKIP=1, MBV_NOT_READY=2, MBV_UNSUPPORTED=3, MBV_ERROR=-1 };
typedef struct {
    uint32_t size, mode, width, height;
    uint64_t epoch; /* Changes on seek, stream/geometry or speed discontinuity. */
    int64_t previous_us, current_us, target_us, deadline_ns;
    /* previous_texture is 0 without history. In temporal mode target=current.
     * In interpolate mode previous < target < current. Reuse derived data for
     * additional targets within the same pair, never the borrowed names. */
    uint32_t previous_texture, current_texture, output_fbo;
    const float *parameters;
    uint32_t parameter_count;
    float display_hz, playback_speed;
    uint64_t presented, missed;
    /* Optional next cadence request in Hz. Zero preserves the last request. */
    uint32_t *next_fps;
    /* Native AHardwareBuffer* borrowed on Android, for non-GLES backends. */
    void *previous_buffer, *current_buffer, *output_buffer;
    /* Optional plugin-defined UTF-8 diagnostic. Borrowed zeroed storage. */
    char *detail;
    uint32_t detail_capacity;
} MbVideoFrame;
typedef struct {
    uint32_t abi, size;
    void *(*create)(const char *assets, const char *cache);
    void (*destroy)(void *);
    int32_t (*process)(void *, const MbVideoFrame *);
} MbVideoV2;
#ifdef __cplusplus
}
#endif
#endif
