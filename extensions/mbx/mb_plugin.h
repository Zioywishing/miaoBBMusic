#ifndef MIAOBILI_MBX_PLUGIN_H
#define MIAOBILI_MBX_PLUGIN_H
#include "mbx.h"

#ifdef __cplusplus
extern "C" {
#endif

/* mbx.audio native ABI 2. No JNI types, C++ ownership or pointers across processes.
 * Borrowed buffers, paths and callbacks are valid only during the call.
 * All fallible calls return zero on success. Never propagate C++ exceptions.
 * One create/destroy pair per binding. For audio.block the host serializes reset
 * and process. A task may inspect that same instance concurrently: synchronize
 * shared meters without blocking process. For window providers prepare,
 * window/ports and task are serialized. The host waits for calls to retire
 * before destroy. Only call cancelled on the thread servicing this call. */
typedef struct {
    int16_t *pcm;
    uint32_t frames, channels, sample_rate;
    const float *params;
    uint32_t param_count;
    uint64_t epoch;
    int64_t pts_frames;
} MbBlock;

typedef struct {
    void *context;
    int32_t (*cancelled)(void *context);
    char *error;
    uint32_t capacity;
} MbCall;

/* Stereo, interleaved FP32. Write one equal-length stem, aligned to pts_us. */
typedef struct {
    const float *input;
    float *output;
    uint32_t frames, sample_rate;
    int64_t pts_us;
} MbWindow;

/* Optional audio.ports ABI. Audio is interleaved, native little-endian F32.
 * The ID identifies the declared port, independent of its array position.
 * Inputs are immutable. Fill each requested output and set frames to its
 * valid length. Leave IDs, addresses, formats, capacities and PTS unchanged.
 * Inputs can be stereo, dual-mono L/R, mid or side views. Each output
 * is summed onto its declared destination, either the short-block stereo
 * mix or one of the two long-window buses. Inspect the requested arrays.
 * Only MB_OK publishes samples. MB_SKIP intentionally leaves a dry interval.
 * MB_NOT_READY and a local MB_CANCELLED are transient for windows. A later
 * window may still succeed. MB_UNSUPPORTED or MB_ERROR stops processing.
 * Explicit host cancellation discards the call regardless of its return.
 */
enum { MB_PCM_F32LE = 1 };
enum {
    MB_OK = 0, MB_SKIP = 1, MB_NOT_READY = 2, MB_CANCELLED = 3,
    MB_UNSUPPORTED = 4, MB_ERROR = -1
};
typedef struct {
    const char *id;
    const float *samples;
    uint32_t format, channels, sample_rate, capacity_frames, frames;
    int64_t pts_us;
} MbInput;
typedef struct {
    const char *id;
    float *samples;
    uint32_t format, channels, sample_rate, capacity_frames, frames;
    int64_t pts_us;
} MbOutput;
typedef struct {
    uint32_t size;
    uint64_t epoch;
    int64_t deadline_ns; /* Absolute CLOCK_MONOTONIC. Also poll MbCall.cancelled. */
    const float *params;
    uint32_t param_count;
    const MbInput *inputs;
    uint32_t input_count;
    MbOutput *outputs;
    uint32_t output_count;
} MbPorts;

typedef struct MbPlugin {
    uint32_t abi, size;
    void *(*create)(void);
    void (*destroy)(void *);
    void (*reset)(void *);
    int32_t (*process)(void *, const MbBlock *);  /* short PCM, optional */
    int32_t (*prepare)(void *, const char *assets, const char *cache, const MbCall *);
    int32_t (*window)(void *, const MbWindow *, const MbCall *);
    int32_t (*task)(void *, const char *id, const float *params, uint32_t count,
                    char *json, uint32_t capacity, const MbCall *);
    /* Optional tail. Set size to sizeof(MbPlugin). The minimum ABI table ends at task.
     * The C++ default keeps existing aggregate initializers warning-free. */
    int32_t (*ports)(void *, const MbPorts *, const MbCall *)
#if defined(__cplusplus) && __cplusplus >= 201402L
        = nullptr
#endif
        ;
    /* Opt-in offline assets. Only the selected, private model directory is
     * passed. Its basename is the model id. The host stages "source" once.
     * Publish "ready" atomically before removing "source". */
    int32_t (*prepare_model)(void *, const char *model_dir, const char *cache, const MbCall *)
#if defined(__cplusplus) && __cplusplus >= 201402L
        = nullptr
#endif
        ;
} MbPlugin;
#ifdef __cplusplus
}
#endif
#endif
