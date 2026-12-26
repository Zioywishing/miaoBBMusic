#include <jni.h>
#include "prism.h"

extern "C" JNIEXPORT void JNICALL
Java_dev_miaobili_prism_PrismService_transform(JNIEnv* env, jclass, jobject pcm,
        jint frames, jint channels, jfloat width0, jfloat width, jfloat gain0, jfloat gain,
        jdoubleArray result) {
    auto* data = static_cast<int16_t*>(env->GetDirectBufferAddress(pcm));
    if (!data || frames <= 0 || channels <= 0 ||
            env->GetDirectBufferCapacity(pcm) < jlong(frames) * channels * 2 ||
            env->GetArrayLength(result) < 2) {
        env->ThrowNew(env->FindClass("java/lang/IllegalArgumentException"), "PCM buffer");
        return;
    }
    const auto meter = prism::process(data, frames, channels, width0, width, gain0, gain);
    const jdouble values[] = {meter.squares, static_cast<double>(meter.peak)};
    env->SetDoubleArrayRegion(result, 0, 2, values);
}
