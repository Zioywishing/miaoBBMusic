#ifndef MIAOBB_PLUGIN_H
#define MIAOBB_PLUGIN_H
#include <stddef.h>
#include <stdint.h>
#ifdef __cplusplus
extern "C" {
#endif

#define MIAOBB_ABI_VERSION 1u
#define MIAOBB_OK 0
#define MIAOBB_INVALID_ARGUMENT -1
#define MIAOBB_UNSUPPORTED -2
#define MIAOBB_INTERNAL_ERROR -3

/* Interleaved float PCM. Caller's exclusive buffer, borrowed until process returns. */
typedef struct {
    float *data;
    size_t capacity_samples;
    uint32_t frames, channels, sample_rate;
    uint64_t epoch;
    int64_t pts_frames;
} MiaobbAudioSpan;
typedef struct { uint32_t sample_rate, channels, max_frames; } MiaobbAudioFormat;
typedef struct {
    uint32_t abi_version, struct_size;
    const char *id;
    int32_t (*create)(const MiaobbAudioFormat *, void **);
    int32_t (*set_parameter)(void *, uint32_t, double);
    int32_t (*process)(void *, MiaobbAudioSpan *);
    int32_t (*reset)(void *, uint64_t);
    void (*destroy)(void *);
} MiaobbStreamingAudioApi;

/* Low-overhead synchronous entry; window/asynchronous audio uses the node entry. */
const MiaobbStreamingAudioApi *miaobb_streaming_audio_v1(void);

#define MIAOBB_AGAIN 1
#define MIAOBB_END 2
#define MIAOBB_AUDIO_EOS 1u
typedef struct {
    const float *data;
    uint32_t frames, channels, sample_rate, port, flags;
    uint64_t epoch;
    int64_t pts_frames;
} MiaobbAudioInput;
typedef struct {
    const float *data;
    uint32_t frames, channels, sample_rate, port;
    uint64_t epoch;
    int64_t pts_frames;
    void *token;
} MiaobbAudioOutput;
typedef struct {
    MiaobbAudioFormat format;
    const char *node_id, *config_json;
    void *wake_context;
    void (*wake)(void *);
} MiaobbAudioNodeConfig;
typedef struct { uint32_t inputs, outputs; } MiaobbAudioPorts;
/* submit borrows PCM until return: OK consumes it, AGAIN leaves it with host.
 * Each input port receives EOS. receive is nonblocking, AGAIN means wait for
 * wake; END means every output drained. Release each OK output exactly once.
 * reset/destroy cancel and join old work, including outstanding wake callbacks.
 * No host app headers or private service names are part of this ABI. */
typedef struct {
    uint32_t abi_version, struct_size;
    int32_t (*create)(const MiaobbAudioNodeConfig *, void **);
    int32_t (*ports)(void *, MiaobbAudioPorts *);
    int32_t (*set_parameter)(void *, uint32_t, double);
    int32_t (*submit)(void *, const MiaobbAudioInput *);
    int32_t (*receive)(void *, MiaobbAudioOutput *);
    void (*release_output)(void *, void *);
    int32_t (*reset)(void *, uint64_t);
    void (*destroy)(void *);
} MiaobbAudioNodeApi;
const MiaobbAudioNodeApi *miaobb_audio_node_v1(void);

#define MIAOBB_MEDIA_AUDIO 1u
#define MIAOBB_MEDIA_VIDEO 2u
#define MIAOBB_MEDIA_METADATA 3u
#define MIAOBB_MEMORY_CPU 1u
#define MIAOBB_MEMORY_DRM 2u
#define MIAOBB_MEMORY_ANDROID 3u
#define MIAOBB_FORMAT_NATIVE 0u
#define MIAOBB_FORMAT_F32_INTERLEAVED 1u
#define MIAOBB_FORMAT_RGBA 0x34324241u
#define MIAOBB_FORMAT_BGRA 0x34325241u
#define MIAOBB_FORMAT_RGBA_F16 0x48344241u
typedef uint64_t MiaobbMediaHandle;
typedef struct {
    uint8_t *data; size_t length; int64_t stride; uint64_t offset;
    int32_t fd; uint32_t reserved; uint64_t modifier;
} MiaobbMediaPlane;
typedef struct {
    uint32_t struct_size,kind,format,memory;
    uint32_t width,height,channels,sample_rate,frames;
    uint32_t crop_rect[4];
    uint32_t plane_count;
    MiaobbMediaPlane planes[4]; uint64_t native_handle;
    uint64_t epoch; int64_t pts,duration; int32_t time_base_num,time_base_den;
    uint32_t color_primaries,color_transfer,color_matrix,color_range;
    int32_t ready_fence_fd; uint32_t flags;
    float mastering_display[10]; uint32_t content_light[2];
} MiaobbMediaInfo;
typedef struct { uint32_t backend; uint64_t device,context,surface; } MiaobbNativeGpuContext;
typedef struct {
    uint32_t abi_version,struct_size; void *context;
    void (*retain)(void *,MiaobbMediaHandle);
    void (*release)(void *,MiaobbMediaHandle);
    void (*release_after)(void *,MiaobbMediaHandle,int32_t);
    int32_t (*describe)(void *,MiaobbMediaHandle,MiaobbMediaInfo *);
    int32_t (*allocate)(void *,const MiaobbMediaInfo *,MiaobbMediaHandle *);
    int32_t (*make_writable)(void *,MiaobbMediaHandle *);
    int32_t (*convert)(void *,MiaobbMediaHandle,const MiaobbMediaInfo *,MiaobbMediaHandle *);
    /* Consumes fd even on error; new fence includes previous-use dependencies. */
    int32_t (*set_ready_fence)(void *,MiaobbMediaHandle,int32_t);
    int32_t (*gpu_context)(void *,MiaobbNativeGpuContext *);
    int32_t (*gpu_compose)(void *,const MiaobbMediaHandle *,const double *,uint32_t,MiaobbMediaHandle);
} MiaobbMediaHostApi;
typedef struct { uint32_t kind,storage_mask,format,sample_rate,channels,flags,retained_frames,reserved; uint64_t latency_us; } MiaobbMediaPort;
#define MIAOBB_PORT_OWNED_INPUT 1u
#define MIAOBB_MEDIA_OWNED_INPUT 2u
#define MIAOBB_MEDIA_PRODUCER_POOL 4u
#define MIAOBB_MEDIA_SYNC_OWNED 1ull
typedef struct {
    uint32_t struct_size; const char *node_id,*config_json;
    const MiaobbMediaHostApi *host; void *wake_context; void (*wake)(void *);
} MiaobbMediaNodeConfig;
typedef struct { uint32_t port; MiaobbMediaHandle frame; } MiaobbMediaOutput;
typedef struct {
    uint32_t abi_version,struct_size;
    uint64_t capabilities;
    int32_t (*create)(const MiaobbMediaNodeConfig *,void **);
    int32_t (*ports)(void *,uint32_t,MiaobbMediaPort *,uint32_t *);
    int32_t (*set_parameter)(void *,uint32_t,double);
    int32_t (*submit)(void *,uint32_t,MiaobbMediaHandle,uint32_t);
    int32_t (*receive)(void *,MiaobbMediaOutput *);
    int32_t (*reset)(void *,uint64_t);
    void (*destroy)(void *);
} MiaobbMediaNodeApi;
/* Media handles are execution-group local, never serialized as cross-process
 * pointers. submit borrows unless OWNED_INPUT was negotiated; receive transfers.
 * An owned-input OK transfers its reference to the node; AGAIN keeps ownership
 * with the caller. SYNC_OWNED nodes immediately return exactly one output.
 * Only host-allocated buffers may
 * be returned. Retain asynchronous inputs and release_after their GPU fence.
 * A node may submit downstream GPU work using ready_fence_fd without CPU wait.
 * reset/destroy join old work and release all retained frames before returning. */
const MiaobbMediaNodeApi *miaobb_media_node_v1(void);

/* Background tasks have independent source cursors. Sources transfer raw host
 * frames; playback seek/closing a panel does not cancel these tasks. */
typedef struct {
    uint32_t abi_version,struct_size;void *context;
    int32_t (*open)(void *,const char *,uint32_t,uint32_t,uint32_t,void **);
    int32_t (*read)(void *,void *,MiaobbMediaHandle *);
    int32_t (*seek)(void *,void *,int64_t);
    void (*close)(void *,void *);
} MiaobbMediaSourceApi;
typedef struct {
    uint32_t struct_size;const char *job_id,*kind,*config_json,*request_json;
    const MiaobbMediaHostApi *media;const MiaobbMediaSourceApi *sources;void *context;
    uint32_t (*cancelled)(void *);
    int32_t (*progress)(void *,const char *);
    int32_t (*result)(void *,const char *);
} MiaobbTaskContext;
typedef struct {
    uint32_t abi_version,struct_size;
    int32_t (*execute)(const MiaobbTaskContext *);
} MiaobbTaskApi;
const MiaobbTaskApi *miaobb_task_v1(void);
/* Optional timestamped parameter extension for an audio/media instance. Copy
 * the event before returning; reset discards events from old epochs. A value
 * takes effect at effective_us on the content timeline, with optional ramp. */
typedef struct { uint32_t struct_size,key;double value;uint64_t epoch;int64_t effective_us;uint64_t ramp_us; } MiaobbParameterEvent;
int32_t miaobb_parameter_event_v1(void *instance,const MiaobbParameterEvent *event);
/* Optional borrowed error string; NULL instance refers to last create/task
 * failure on the calling thread. Read immediately, do not retain the pointer. */
const char *miaobb_last_error_v1(void *);

/* Optional nonblocking async status; deadline excludes input wait/backpressure. */
typedef struct {uint32_t struct_size,state;uint64_t progress,elapsed_us,budget_us;} MiaobbWorkStatus;
int32_t miaobb_work_status_v1(void *,MiaobbWorkStatus *);
#ifdef __cplusplus
}
#endif
#endif
