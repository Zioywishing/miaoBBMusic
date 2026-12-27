// Private JNI bridge. Author libraries are opened only by MbxVideoService
// in :plugins. The UI process uses this library to generate and check a tiny
// diagnostic AHardwareBuffer. Playback pixels are never read back here.
#include "../../../../../../extensions/examples/video/mb_video.h"

#include <android/hardware_buffer_jni.h>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <ctime>
#include <dlfcn.h>
#include <vector>
#include <jni.h>

namespace {
constexpr unsigned EDGE = 16;


int64_t now() {
    timespec timestamp{};
    clock_gettime(CLOCK_MONOTONIC, &timestamp);
    return timestamp.tv_sec * INT64_C(1000000000) + timestamp.tv_nsec;
}

bool valid(const float *m) {
    for (int k = 0; k < 20; ++k) {
        if (!std::isfinite(m[k]) || std::abs(m[k]) > (k % 5 == 4 ? 255.f : 8.f)) return false;
    }
    return m[3] == 0 && m[8] == 0 && m[13] == 0 && m[15] == 0 && m[16] == 0 &&
           m[17] == 0 && m[18] == 1 && m[19] == 0;
}

struct Handles {
    std::vector<void*> libs;
    ~Handles() {
        for (int i = int(libs.size()) - 1; i >= 0; --i) if (libs[i]) dlclose(libs[i]);
    }

    const MbVideo *open(JNIEnv *env, jobjectArray paths) {
        int count = paths ? env->GetArrayLength(paths) : 0;
        if (count <= 0) return nullptr;
        libs.resize(count);
        for (int i = 0; i < count; ++i) {
            auto str = static_cast<jstring>(env->GetObjectArrayElement(paths, i));
            if (!str) return nullptr;
            const char *path = env->GetStringUTFChars(str, nullptr);
            if (!path) return nullptr;
            libs[i] = dlopen(path, RTLD_NOW | RTLD_LOCAL);
            env->ReleaseStringUTFChars(str, path);
            env->DeleteLocalRef(str);
            if (!libs[i]) return nullptr;
        }
        auto entry = reinterpret_cast<MbxQuery>(dlsym(libs[count - 1], "mbx_query"));
        return entry ? static_cast<const MbVideo *>(entry("video.matrix",2,env)) : nullptr;
    }
};

struct Buffer {
    AHardwareBuffer *handle = nullptr;
    AHardwareBuffer_Desc desc{};
    void *address = nullptr;
    bool locked = false;

    bool open(JNIEnv *env, jobject value, bool write) {
        if (!value) return false;
        handle = AHardwareBuffer_fromHardwareBuffer(env, value);
        if (!handle) return false;
        AHardwareBuffer_describe(handle, &desc);
        if (desc.width != EDGE || desc.height != EDGE || desc.layers != 1 || desc.stride < EDGE ||
            desc.format != AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM ||
            (desc.usage & AHARDWAREBUFFER_USAGE_PROTECTED_CONTENT)) return false;
        const auto usage = write ? AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN : AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN;
        locked = AHardwareBuffer_lock(handle, usage, -1, nullptr, &address) == 0;
        return locked && address;
    }
    uint8_t *pixel(unsigned x, unsigned y) {
        return static_cast<uint8_t *>(address) + 4 * (size_t(y) * desc.stride + x);
    }
    bool close() {
        if (!locked) return true;
        locked = false;
        return AHardwareBuffer_unlock(handle, nullptr) == 0;
    }
    ~Buffer() { close(); }
};

void pattern(unsigned x, unsigned y, uint8_t *dst) {
    dst[0] = uint8_t(x * 17);
    dst[1] = uint8_t(y * 17);
    dst[2] = uint8_t((x * 13 + y * 23) & 255);
    dst[3] = 255;
}
} // namespace

extern "C" JNIEXPORT jboolean JNICALL
Java_com_miaobili_lim_MbxVideo_prepare(JNIEnv *env, jclass, jobject input) {
    Buffer source;
    if (!source.open(env, input, true)) return false;
    for (unsigned y = 0; y < EDGE; ++y)
        for (unsigned x = 0; x < EDGE; ++x) pattern(x, y, source.pixel(x, y));
    return source.close();
}

extern "C" JNIEXPORT jboolean JNICALL
Java_com_miaobili_lim_MbxVideo_verify(JNIEnv *env, jclass, jobject input, jobject output, jfloatArray values) {
    if (!values || env->GetArrayLength(values) != 20) return false;
    float matrix[20];
    env->GetFloatArrayRegion(values, 0, 20, matrix);
    if (env->ExceptionCheck() || !valid(matrix)) return false;
    Buffer src, dst;
    if (!src.open(env, input, false) || !dst.open(env, output, false)) return false;
    for (unsigned y = 0; y < EDGE; ++y) {
        for (unsigned x = 0; x < EDGE; ++x) {
            uint8_t reference[4];
            pattern(x, y, reference);
            const uint8_t *s = src.pixel(x, y), *d = dst.pixel(x, y);
            for (int k = 0; k < 4; ++k) {
                if (s[k] != reference[k]) return false;
                const float *m = matrix + k * 5;
                float value = m[4];
                for (int c = 0; c < 4; ++c) value += m[c] * reference[c];
                int expected = value <= 0 ? 0 : value >= 255 ? 255 : int(value + .5f);
                if (std::abs(int(d[k]) - expected) > 1) return false;
            }
        }
    }
    return src.close() && dst.close();
}

// Returns -1 for failure, 0 for a matrix only, 1 for completed buffer processing.
extern "C" JNIEXPORT jint JNICALL
Java_com_miaobili_lim_MbxVideoService_evaluate(
        JNIEnv *env, jclass, jobjectArray libs, jfloatArray values, jobject input,
        jobject output, jlong deadline, jfloatArray destination) {
    if (!values || !destination || env->GetArrayLength(destination) != 20 || now() >= deadline) return -1;
    int count = env->GetArrayLength(values);
    std::vector<float> storage(count);
    float *params=storage.data(), rgba[20]{};
    if (count) env->GetFloatArrayRegion(values, 0, count, params);
    if (env->ExceptionCheck()) return -1;
    for (int i = 0; i < count; ++i) if (!(params[i] >= 0 && params[i] <= 1)) return -1;
    Handles handles;
    const MbVideo *api = handles.open(env, libs);
    if (!api || api->abi != 2 || api->size < offsetof(MbVideo, frame) || !api->matrix ||
        now() >= deadline || api->matrix(params, count, rgba) != 0 || !valid(rgba)) return -1;
    int status = 0;
    if (input && output && api->size >= sizeof(MbVideo) && api->frame) {
        auto *in = AHardwareBuffer_fromHardwareBuffer(env, input);
        auto *out = AHardwareBuffer_fromHardwareBuffer(env, output);
        if (!in || !out || in == out || now() >= deadline || api->frame(in, out, rgba, deadline) != 0)
            return -1;
        status = 1;
    }
    if (now() >= deadline || !valid(rgba)) return -1;
    env->SetFloatArrayRegion(destination, 0, 20, rgba);
    return env->ExceptionCheck() ? -1 : status;
}
