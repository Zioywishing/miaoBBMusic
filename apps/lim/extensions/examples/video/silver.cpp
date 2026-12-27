#include "mb_video.h"

#include <cmath>
#include <cstring>
#include <ctime>

namespace {
int32_t matrix(const float *p, uint32_t count, float *m) noexcept {
    if (!p || !m || count != 2 || !(p[0] >= 0 && p[0] <= 1) || !(p[1] >= 0 && p[1] <= 1))
        return -1;
    float amount = p[0], tint = (p[1] - .5f) * 64.f * amount;
    constexpr float luma[] = { .2126f, .7152f, .0722f };
    std::memset(m, 0, 20 * sizeof(float));
    for (int c = 0; c < 3; c++) {
        for (int i = 0; i < 3; i++) m[c * 5 + i] = luma[i] * amount;
        m[c * 5 + c] += 1.f - amount;
    }
    m[4] = tint;
    m[14] = -tint;
    m[18] = 1.f;
    return 0;
}

int64_t now() noexcept {
    timespec time{};
    clock_gettime(CLOCK_MONOTONIC, &time);
    return time.tv_sec * INT64_C(1000000000) + time.tv_nsec;
}

int32_t process(const uint8_t *src, uint8_t *dst, uint32_t width, uint32_t height,
                uint32_t in_stride, uint32_t out_stride, const float *m, int64_t deadline) noexcept {
    if (!src || !dst || src == dst || !m || !width || !height || width > 8192 || height > 8192 ||
        in_stride < width || out_stride < width) return -1;
    for (uint32_t y = 0; y < height; y++) {
        if (now() > deadline) return -1;
        const uint8_t *s = src + size_t(y) * in_stride * 4;
        uint8_t *d = dst + size_t(y) * out_stride * 4;
        for (uint32_t x = 0; x < width; x++, s += 4, d += 4) {
            for (int c = 0; c < 3; c++) {
                const float *row = m + c * 5;
                float value = row[0] * s[0] + row[1] * s[1] + row[2] * s[2] + row[4];
                d[c] = value < 0 ? 0 : value > 255 ? 255 : uint8_t(value + .5f);
            }
            d[3] = s[3];
        }
    }
    return 0;
}

#ifdef __ANDROID__
int32_t frame(AHardwareBuffer *in, AHardwareBuffer *out, const float *m, int64_t deadline) noexcept {
    if (!in || !out || in == out || now() > deadline) return -1;
    AHardwareBuffer_Desc a{}, b{};
    AHardwareBuffer_describe(in, &a);
    AHardwareBuffer_describe(out, &b);
    if (a.layers != 1 || b.layers != 1 || a.width != b.width || a.height != b.height ||
        a.format != AHARDWAREBUFFER_FORMAT_R8G8B8A8_UNORM || b.format != a.format ||
        ((a.usage | b.usage) & AHARDWAREBUFFER_USAGE_PROTECTED_CONTENT)) return -1;
    void *src = nullptr, *dst = nullptr;
    if (AHardwareBuffer_lock(in, AHARDWAREBUFFER_USAGE_CPU_READ_OFTEN, -1, nullptr, &src)) return -1;
    int32_t status = -1;
    if (AHardwareBuffer_lock(out, AHARDWAREBUFFER_USAGE_CPU_WRITE_OFTEN, -1, nullptr, &dst) == 0) {
        status = process(static_cast<const uint8_t *>(src), static_cast<uint8_t *>(dst),
                         a.width, a.height, a.stride, b.stride, m, deadline);
        if (AHardwareBuffer_unlock(out, nullptr)) status = -1; // wait for completion
    }
    if (AHardwareBuffer_unlock(in, nullptr)) status = -1;
    return status;
}
#else
constexpr auto frame = nullptr;
#endif
const MbVideo api{1, sizeof(MbVideo), matrix, frame};
} // namespace

extern "C" const MbVideo *mb_video_v1() { return &api; }
