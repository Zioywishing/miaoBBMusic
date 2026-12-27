// Keep JNI, ELF and Android details on the host side of the author ABI.
#define _POSIX_C_SOURCE 200809L
#include "mb_plugin.h"
#include <android/log.h>
#include <dlfcn.h>
#include <jni.h>
#include <math.h>
#include <stddef.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>

#define JNI(name) Java_com_miaobili_lim_MbxService_##name
#define MAX_LIBS 13
#define MAX_PARAMS 16
#define MAX_FRAMES 4096
// Check each optional member independently. Old ABI 1 tables end before ports.
#define HAS(api, member) ((api)->size >= offsetof(MbPlugin, member) + sizeof((api)->member) && (api)->member)
// Keep these flags in sync with MbxService. A provider can also expose tasks.
enum { PCM = 1, TASK = 2, WINDOW = 4, PORTS = 8 };

typedef struct {
    void *libs[MAX_LIBS];
    const MbPlugin *api;
    void *state;
    int flags, rates;
    char ids[3][129];
    float *scratch; // Preallocated only for a short-block float adapter.
} Session;
typedef struct {
    JNIEnv *env;
    jobject signal;
    jmethodID cancelled;
    char error[256];
} Context;

static int32_t cancelled(void *p) {
    Context *c = p;
    if ((*c->env)->ExceptionCheck(c->env) || !c->cancelled) return 1;
    jboolean value = (*c->env)->CallBooleanMethod(c->env, c->signal, c->cancelled);
    return (*c->env)->ExceptionCheck(c->env) || value;
}

static MbCall start(Context *c, JNIEnv *env, jobject signal) {
    jclass type = signal ? (*env)->GetObjectClass(env, signal) : NULL;
    *c = (Context){env, signal, type ? (*env)->GetMethodID(env, type, "isCanceled", "()Z") : NULL, {0}};
    return (MbCall){c, cancelled, c->error, sizeof c->error};
}

static void fail(JNIEnv *env, const char *message) {
    if ((*env)->ExceptionCheck(env)) return;
    __android_log_print(ANDROID_LOG_ERROR, "MBX.Lab", "failure=%.160s", message);
    (*env)->ThrowNew(env, (*env)->FindClass(env, "java/lang/IllegalStateException"), "MBX operation failed");
}

static void report(Context *c) {
    JNIEnv *env = c->env;
    if ((*env)->ExceptionCheck(env)) return;
    if (cancelled(c)) {
        (*env)->ThrowNew(env, (*env)->FindClass(env, "android/os/OperationCanceledException"), "Cancelled");
        return;
    }
    c->error[sizeof c->error - 1] = 0;
    fail(env, c->error[0] ? c->error : "Invalid module");
}

static void dispose(Session *s) {
    if (s->state) s->api->destroy(s->state);
    for (int i = MAX_LIBS - 1; i >= 0; --i)
        if (s->libs[i]) dlclose(s->libs[i]);
    free(s->scratch);
    free(s);
}

static int supports(const MbPlugin *api, int flags) {
    if (!api || api->abi != 1 || !HAS(api, create) || !HAS(api, destroy)) return 0;
    if ((flags & TASK) && !HAS(api, task)) return 0;
    switch (flags & ~TASK) {
        case 0: return flags == TASK;
        case PCM: return HAS(api, process);
        case WINDOW: return (HAS(api, prepare) || HAS(api, prepare_model)) && HAS(api, window);
        case PCM | PORTS:
        case WINDOW | PORTS: return HAS(api, ports);
        default: return 0;
    }
}

static int parameters(JNIEnv *env, jfloatArray values, float *out) {
    if (!values) return -1;
    jsize n = (*env)->GetArrayLength(env, values);
    if (n > MAX_PARAMS) return -1;
    if (n) (*env)->GetFloatArrayRegion(env, values, 0, n, out);
    if ((*env)->ExceptionCheck(env)) return -1;
    for (int i = 0; i < n; ++i) if (!(out[i] >= 0 && out[i] <= 1)) return -1;
    return n;
}

JNIEXPORT jlong JNICALL JNI(open)(JNIEnv *env, jclass type, jobjectArray libs, jstring assets,
                                   jstring cache, jstring model, jint flags, jobjectArray ids, jint rates,
                                   jobject signal) {
    (void)type;
    const jsize count = (*env)->GetArrayLength(env, libs);
    Context ctx;
    MbCall call = start(&ctx, env, signal);
    if (!ctx.cancelled || count < 1 || count > MAX_LIBS) { fail(env, "Invalid arguments"); return 0; }
    Session *s = calloc(1, sizeof *s);
    if (!s) { fail(env, "Memory"); return 0; }
    s->flags = flags;
    if (flags & PORTS) {
        const int n = flags & WINDOW ? 3 : 2;
        if (!ids || (*env)->GetArrayLength(env, ids) != n || !(rates & 3)) goto error;
        s->rates = rates;
        for (int i = 0; i < n; ++i) {
            jstring id = (*env)->GetObjectArrayElement(env, ids, i);
            if (!id) goto error;
            const char *name = (*env)->GetStringUTFChars(env, id, NULL);
            if (!name) goto error;
            size_t len = strlen(name);
            if (len < sizeof s->ids[i]) memcpy(s->ids[i], name, len + 1);
            (*env)->ReleaseStringUTFChars(env, id, name);
            if (!len || len >= sizeof s->ids[i]) goto error;
        }
        if (flags & PCM) {
            s->scratch = malloc(MAX_FRAMES * 4 * sizeof(float));
            if (!s->scratch) goto error;
        }
    }
    for (int i = 0; i < count; ++i) {
        if (cancelled(&ctx)) goto error;
        jstring name = (*env)->GetObjectArrayElement(env, libs, i);
        const char *path = name ? (*env)->GetStringUTFChars(env, name, NULL) : NULL;
        if (!path) goto error;
        s->libs[i] = dlopen(path, RTLD_NOW | RTLD_LOCAL);
        if (!s->libs[i]) {
            const char *why = dlerror();
            fail(env, why ? why : "dlopen");
        }
        (*env)->ReleaseStringUTFChars(env, name, path);
        if (!s->libs[i]) goto error;
    }
    MbEntry entry = (MbEntry)dlsym(s->libs[count - 1], "mb_plugin_v1");
    s->api = entry ? entry() : NULL;
    const MbPlugin *api = s->api;
    if (!supports(api, flags)) goto error;
    s->state = api->create();
    if (!s->state) goto error;
    if (model || HAS(api, prepare) || HAS(api, prepare_model)) {
        if (model ? !HAS(api, prepare_model) : !HAS(api, prepare)) goto error;
        jstring root = model ? model : assets;
        const char *a = (*env)->GetStringUTFChars(env, root, NULL);
        const char *b = a ? (*env)->GetStringUTFChars(env, cache, NULL) : NULL;
        int result = b ? (model ? api->prepare_model : api->prepare)(s->state, a, b, &call) : -1;
        if (a) (*env)->ReleaseStringUTFChars(env, root, a);
        if (b) (*env)->ReleaseStringUTFChars(env, cache, b);
        if (result) goto error;
    }
    if (cancelled(&ctx)) goto error;
    return (jlong)(intptr_t)s;
error:
    dispose(s);
    report(&ctx);
    return 0;
}

JNIEXPORT void JNICALL JNI(reset)(JNIEnv *env, jclass type, jlong ptr) {
    (void)type;
    Session *s = (Session *)(intptr_t)ptr;
    if (!s) { fail(env, "Closed"); return; }
    if (HAS(s->api, reset)) s->api->reset(s->state);
}

static int rate_allowed(Session *s, int hz) {
    return (hz == 44100 && (s->rates & 1)) || (hz == 48000 && (s->rates & 2));
}

// A window or block has precisely one read-only plane and one or two requested
// planes. Validate lengths, formats and finite output before publishing anything.
static int ports(Session *s, const MbCall *call, uint64_t epoch, int64_t deadline,
                 const float *params, uint32_t count, float *samples,
                 uint32_t frames, uint32_t hz, int64_t pts) {
    const uint32_t n = frames * 2, planes = (s->flags & WINDOW) ? 2 : 1;
    const MbInput input = {s->ids[0], samples, MB_PCM_F32LE, 2, hz, frames, frames, pts};
    MbOutput outputs[2];
    memset(samples + n, 0, planes * n * sizeof(float));
    for (uint32_t i = 0; i < planes; ++i)
        outputs[i] = (MbOutput){s->ids[i + 1], samples + (i + 1) * n,
                                MB_PCM_F32LE, 2, hz, frames, 0, pts};
    const MbPorts request = {sizeof(MbPorts), epoch, deadline, params, count, &input, 1, outputs, planes};
    int result = s->api->ports(s->state, &request, call);
    if (result != MB_OK) return result;
    for (uint32_t i = 0; i < planes; ++i) {
        const MbOutput *out = outputs + i;
        if (out->samples != samples + (i + 1) * n || out->id != s->ids[i + 1] ||
            out->capacity_frames != frames || out->frames != frames || out->sample_rate != hz ||
            out->channels != 2 || out->format != MB_PCM_F32LE || out->pts_us != pts) return MB_ERROR;
        for (uint32_t j = 0; j < n; ++j) if (!isfinite(out->samples[j])) return MB_ERROR;
    }
    return MB_OK;
}

JNIEXPORT void JNICALL JNI(processBlock)(JNIEnv *env, jclass type, jlong ptr, jobject buffer,
        jint frames, jint hz, jint channels, jlong epoch, jlong pts, jfloatArray values, jobject signal) {
    (void)type;
    Session *s = (Session *)(intptr_t)ptr;
    float params[MAX_PARAMS];
    int count = parameters(env, values, params);
    if (!s || !(s->flags & PCM) || count < 0 || frames < 1 || frames > MAX_FRAMES ||
        channels < 1 || channels > 32 || hz <= 0 || epoch <= 0 || pts < 0 || !buffer ||
        (*env)->GetDirectBufferCapacity(env, buffer) != (jlong)frames * channels * 2) {
        fail(env, "PCM arguments"); return;
    }
    int16_t *pcm = (*env)->GetDirectBufferAddress(env, buffer);
    if (!pcm || (uintptr_t)pcm % _Alignof(int16_t)) { fail(env, "PCM alignment"); return; }
    if (!(s->flags & PORTS)) {
        const MbBlock block = {pcm, (uint32_t)frames, (uint32_t)channels, (uint32_t)hz,
                               params, (uint32_t)count, (uint64_t)epoch, pts};
        if (s->api->process(s->state, &block)) fail(env, "PCM rejected");
        return;
    }
    // Unsupported layouts pass through unchanged. No allocations on this path.
    if (channels != 2 || !rate_allowed(s, hz)) return;
    Context ctx;
    MbCall call = start(&ctx, env, signal);
    if (cancelled(&ctx)) { report(&ctx); return; }
    struct timespec now;
    clock_gettime(CLOCK_MONOTONIC, &now);
    const int64_t deadline = now.tv_sec * 1000000000LL + now.tv_nsec + frames * 1000000000LL / hz;
    const int n = frames * 2;
    for (int i = 0; i < n; ++i) s->scratch[i] = pcm[i] / 32768.f;
    if (pts / hz > (INT64_MAX - 1000000) / 1000000) { fail(env, "PCM position"); return; }
    const int64_t us = pts / hz * 1000000 + pts % hz * 1000000 / hz;
    int status = ports(s, &call, epoch, deadline, params, count, s->scratch, frames, hz, us);
    if (status == MB_SKIP || status == MB_NOT_READY || status == MB_UNSUPPORTED) return;
    if (status || cancelled(&ctx)) { report(&ctx); return; }
    for (int i = 0; i < n; ++i) {
        float value = s->scratch[n + i] * 32768.f;
        pcm[i] = value <= -32768 ? -32768 : value >= 32767 ? 32767 : (int16_t)lroundf(value);
    }
}

JNIEXPORT jint JNICALL JNI(render)(JNIEnv *env, jclass type, jlong ptr, jfloatArray in,
        jfloatArray out, jint hz, jlong pts, jlong epoch, jlong deadline, jfloatArray values,
        jobject signal) {
    (void)type;
    Session *s = (Session *)(intptr_t)ptr;
    Context ctx;
    MbCall call = start(&ctx, env, signal);
    const jsize n = (*env)->GetArrayLength(env, in);
    if (!s || !(s->flags & WINDOW) || !ctx.cancelled || (hz != 44100 && hz != 48000) ||
        n <= 0 || n > 2 * (hz * 578 / 100) || n % 2 || pts < 0 || epoch <= 0) {
        fail(env, "Window"); return MB_ERROR;
    }
    const int dual = (s->flags & PORTS) != 0;
    const int length = dual ? 2 * n : n;
    if (dual && !rate_allowed(s, hz)) return MB_UNSUPPORTED;
    if ((*env)->GetArrayLength(env, out) != length) {
        fail(env, "Window format"); return MB_ERROR;
    }
    // Copy into host-owned scratch memory. Do not pin the Java heap during inference.
    float *tmp = calloc((size_t)(n + length), sizeof(float));
    if (!tmp) { fail(env, "Memory"); return MB_ERROR; }
    (*env)->GetFloatArrayRegion(env, in, 0, n, tmp);
    int status = MB_ERROR;
    if (!cancelled(&ctx)) {
        if (dual) {
            float params[MAX_PARAMS];
            int count = parameters(env, values, params);
            if (count >= 0) status = ports(s, &call, epoch, deadline, params, count, tmp, n / 2, hz, pts);
        } else {
            const MbWindow w = {tmp, tmp + n, (uint32_t)n / 2, (uint32_t)hz, pts};
            status = s->api->window(s->state, &w, &call);
        }
    }
    // A typed skip never publishes the untouched or partially written planes.
    // Legacy window callbacks only distinguish zero/success from failure.
    if (cancelled(&ctx)) report(&ctx);
    else if (status == MB_OK) (*env)->SetFloatArrayRegion(env, out, 0, length, tmp + n);
    else if (!dual || status < MB_SKIP || status > MB_UNSUPPORTED) report(&ctx);
    free(tmp);
    return status;
}

JNIEXPORT jstring JNICALL JNI(task)(JNIEnv *env, jclass type, jlong ptr, jstring id,
                                    jfloatArray values, jobject signal) {
    (void)type;
    Session *s = (Session *)(intptr_t)ptr;
    Context ctx;
    MbCall call = start(&ctx, env, signal);
    float params[MAX_PARAMS];
    int n = parameters(env, values, params);
    if (!s || !(s->flags & TASK) || n < 0 || !id || cancelled(&ctx)) {
        report(&ctx); return NULL;
    }
    const char *name = (*env)->GetStringUTFChars(env, id, NULL);
    if (!name) return NULL;
    char json[16384] = {0};
    int result = s->api->task(s->state, name, params, (uint32_t)n, json, sizeof json, &call);
    (*env)->ReleaseStringUTFChars(env, id, name);
    if (result || cancelled(&ctx) || !memchr(json, 0, sizeof json)) { report(&ctx); return NULL; }
    // UTF-8 rather than JNI's modified UTF-8 so results may include arbitrary text.
    size_t len = strlen(json);
    jbyteArray bytes = (*env)->NewByteArray(env, (jsize)len);
    if (!bytes) return NULL;
    (*env)->SetByteArrayRegion(env, bytes, 0, (jsize)len, (const jbyte *)json);
    jclass str = (*env)->FindClass(env, "java/lang/String");
    jmethodID ctor = (*env)->GetMethodID(env, str, "<init>", "([BLjava/lang/String;)V");
    return (*env)->NewObject(env, str, ctor, bytes, (*env)->NewStringUTF(env, "UTF-8"));
}

JNIEXPORT void JNICALL JNI(destroy)(JNIEnv *env, jclass type, jlong ptr) {
    (void)env;
    (void)type;
    if (ptr) dispose((Session *)(intptr_t)ptr);
}
