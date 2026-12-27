#include "fast_model.hpp"
#include <android/asset_manager.h>
#include <android/asset_manager_jni.h>
#include <cstring>
#include <jni.h>

namespace {
using namespace fast;
using Asset = std::unique_ptr<AAsset, decltype(&AAsset_close)>;
struct PendingJavaException {};

template <class R, class F> R guarded(JNIEnv *env, R failure, F run) {
    const char *error = "NATIVE";
    try {
        return run();
    } catch (const PendingJavaException &) {
        return failure;
    } catch (const std::bad_alloc &) {
        error = "MEMORY";
    } catch (const std::runtime_error &e) {
        if (!env->ExceptionCheck())
            env->ThrowNew(env->FindClass("java/lang/IllegalStateException"), e.what());
        return failure;
    } catch (...) {
    }
    if (!env->ExceptionCheck())
        env->ThrowNew(env->FindClass("java/lang/IllegalStateException"), error);
    return failure;
}

Asset openAsset(JNIEnv *env, jobject assets, const char *name, size_t size) {
    auto manager = AAssetManager_fromJava(env, assets);
    require(manager, "ASSET");
    Asset a(AAssetManager_open(manager, name, AASSET_MODE_BUFFER), AAsset_close);
    require(a && AAsset_getLength64(a.get()) == static_cast<off64_t>(size), "ASSET");
    return a;
}

Samples readVector(JNIEnv *env, jobject assets, const char *name) {
    auto a = openAsset(env, assets, name, elements * sizeof(float));
    const void *p = AAsset_getBuffer(a.get());
    require(p, "ASSET");
    Samples x(elements);
    std::memcpy(x.data(), p, elements * sizeof(float));
    return x;
}

Model &model(jlong ptr) {
    require(ptr != 0, "CLOSED");
    return *reinterpret_cast<Model *>(ptr);
}
} // namespace

extern "C" JNIEXPORT jstring JNICALL
Java_dev_miaobili_separation_FastSeparator_nativeVersion(JNIEnv *env, jclass) {
    const char *version = MNN::getVersion();
    return version ? env->NewStringUTF(version) : nullptr;
}

extern "C" JNIEXPORT jlong JNICALL
Java_dev_miaobili_separation_FastSeparator_nativeOpen(JNIEnv *env, jclass, jobject assets,
                                                      jstring cachePath) {
    return guarded(env, jlong(0), [&]() {
        auto file = openAsset(env, assets, "fast/kara.mnn", Model::modelBytes);
        const void *data = AAsset_getBuffer(file.get());
        require(data, "ASSET");
        auto release = [env, cachePath](const char *p) { env->ReleaseStringUTFChars(cachePath, p); };
        std::unique_ptr<const char, decltype(release)> path(
            cachePath ? env->GetStringUTFChars(cachePath, nullptr) : nullptr, release);
        if (cachePath && !path)
            throw PendingJavaException{};
        return reinterpret_cast<jlong>(new Model(data, Model::modelBytes, path.get()));
    });
}

extern "C" JNIEXPORT jboolean JNICALL
Java_dev_miaobili_separation_FastSeparator_nativeUpdateCache(JNIEnv *, jclass, jlong handle) {
    try {
        return model(handle).updateCache() ? JNI_TRUE : JNI_FALSE;
    } catch (...) {
        // An optional cache failure must not invalidate verified inference.
        return JNI_FALSE;
    }
}

extern "C" JNIEXPORT jdoubleArray JNICALL Java_dev_miaobili_separation_FastSeparator_nativeCheck(
    JNIEnv *env, jclass, jlong handle, jobject assets) {
    return guarded<jdoubleArray>(env, nullptr, [&]() {
        auto x = readVector(env, assets, "fast/input.f32");
        auto expected = readVector(env, assets, "fast/reference.f32");
        auto check = model(handle).check(x, expected);
        const double values[] = {check.ms, check.relative, check.peak, check.memoryMiB};
        auto out = env->NewDoubleArray(4);
        if (out)
            env->SetDoubleArrayRegion(out, 0, 4, values);
        return out;
    });
}

extern "C" JNIEXPORT void JNICALL Java_dev_miaobili_separation_FastSeparator_nativeWindow(
    JNIEnv *env, jclass, jlong handle, jfloatArray pcm, jint hz, jfloatArray vocals,
    jfloatArray instrumental, jobject cancel) {
    guarded(env, false, [&]() {
        const jsize n = env->GetArrayLength(pcm);
        validate(n, hz);
        require(env->GetArrayLength(vocals) == n && env->GetArrayLength(instrumental) == n,
                "WINDOW_LENGTH");
        const jmethodID check = env->GetMethodID(env->GetObjectClass(cancel), "throwIfCanceled", "()V");
        if (!check)
            throw PendingJavaException{};
        const auto poll = [&]() {
            env->CallVoidMethod(cancel, check);
            if (env->ExceptionCheck())
                throw PendingJavaException{};
        };
        Samples input(n);
        env->GetFloatArrayRegion(pcm, 0, n, input.data());
        if (env->ExceptionCheck())
            throw PendingJavaException{};
        // No pinned Java array, shared-memory view or audio callback is held by the GPU.
        auto stems =
            Dsp().separate(input, hz, [&](const Samples &x) { return model(handle).run(x); }, poll);
        env->SetFloatArrayRegion(vocals, 0, n, stems.vocals.data());
        if (env->ExceptionCheck())
            throw PendingJavaException{};
        env->SetFloatArrayRegion(instrumental, 0, n, stems.instrumental.data());
        return true;
    });
}

extern "C" JNIEXPORT void JNICALL Java_dev_miaobili_separation_FastSeparator_nativeClose(JNIEnv *,
                                                                                         jclass,
                                                                                         jlong handle) {
    delete reinterpret_cast<Model *>(handle);
}
