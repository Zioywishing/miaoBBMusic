// Portable test for the exact matrix and pixel kernel used by the Android library.
#include "silver.cpp"
#include <array>
#include <cassert>
#include <cstdio>
#include <limits>

int main() {
    const MbVideo *api = static_cast<const MbVideo *>(mbx_query("video.matrix", 2, nullptr));
    assert(api && api->abi == 2 && api->size == sizeof(MbVideo) && api->matrix);
    constexpr uint32_t w = 16, h = 16, in_stride = 19, out_stride = 23;
    std::array<uint8_t, in_stride * h * 4> src{};
    std::array<uint8_t, out_stride * h * 4> dst{};
    for (unsigned y = 0; y < h; ++y) for (unsigned x = 0; x < w; ++x) {
        uint8_t *p = &src[(y * in_stride + x) * 4];
        p[0] = uint8_t(x * 17);
        p[1] = uint8_t(y * 17);
        p[2] = uint8_t((x * 13 + y * 23) & 255);
        p[3] = uint8_t(220 + x);
    }
    const auto unchanged = src;
    float p[] = {0, .5f}, m[20]{};
    assert(api->matrix(nullptr, 2, m) != 0 && api->matrix(p, 1, m) != 0);
    p[0] = std::numeric_limits<float>::quiet_NaN();
    assert(api->matrix(p, 2, m) != 0);
    int comparisons = 0;
    for (float amount : {0.f, .5f, .85f, 1.f}) for (float warmth : {0.f, .5f, .72f, 1.f}) {
        dst.fill(0xcc);
        p[0] = amount;
        p[1] = warmth;
        assert(api->matrix(p, 2, m) == 0);
        assert(m[18] == 1 && m[15] == 0 && m[16] == 0 && m[17] == 0 && m[19] == 0);
        assert(process(src.data(), dst.data(), w, h, in_stride, out_stride, m, INT64_MAX) == 0);
        assert(src == unchanged);
        for (unsigned y = 0; y < h; ++y) {
            for (unsigned x = 0; x < w; ++x) {
                auto a = &src[(y * in_stride + x) * 4];
                auto b = &dst[(y * out_stride + x) * 4];
                double luma = a[0] * .2126 + a[1] * .7152 + a[2] * .0722;
                for (int i = 0; i < 3; ++i) {
                    double tinted = luma + (1 - i) * (warmth - .5) * 64;
                    double expected = a[i] + (tinted - a[i]) * amount;
                    expected = std::fmax(0., std::fmin(255., expected));
                    assert(std::abs(int(std::lround(expected)) - int(b[i])) <= 1);
                    ++comparisons;
                }
                assert(a[3] == b[3]);
                if (!amount) assert(!std::memcmp(a, b, 4));
                if (amount == 1 && warmth == .5f) assert(b[0] == b[1] && b[1] == b[2]);
            }
            for (unsigned i = w * 4; i < out_stride * 4; ++i)
                assert(dst[y * out_stride * 4 + i] == 0xcc);
        }
    }
    const auto before = dst;
    assert(process(src.data(), dst.data(), w, h, in_stride, out_stride, m, 0) != 0);
    assert(dst == before);
    assert(process(src.data(), src.data(), w, h, in_stride, in_stride, m, INT64_MAX) != 0);
    assert(process(src.data(), dst.data(), w, h, in_stride, w - 1, m, INT64_MAX) != 0);
    std::printf("Silver video filter: %d color samples, stride, alpha, identity and deadline passed\n", comparisons);
}
