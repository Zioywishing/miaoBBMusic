#pragma once
#include <cmath>
#include <cstdint>

namespace prism {
struct Meter {
    double squares = 0;
    int peak = 0;
    int16_t output(float sample) {
        int value = sample >= 32767 ? 32767 : sample <= -32768 ? -32768 : std::lround(sample);
        squares += double(value) * value;
        int magnitude = value < 0 ? -value : value;
        if (magnitude > peak) peak = magnitude;
        return static_cast<int16_t>(value);
    }
};

// Width is the side gain mapped to [0, 2]. Keep rear channels independent.
// Ramp the two controls across the next block to avoid a discontinuity.
inline Meter process(int16_t* data, int frames, int channels, float width0, float width,
                     float gain0, float gain) {
    Meter meter;
    const float step = 1.f / frames;
    for (int i = 0; i < frames; ++i, data += channels) {
        const float mix = (i + 1) * step;
        const float amp = gain0 + (gain - gain0) * mix;
        int c = 0;
        if (channels >= 2) {
            const float mid = 0.5f * (data[0] + data[1]);
            const float side = (data[0] - data[1]) * (width0 + (width - width0) * mix);
            data[0] = meter.output(amp * (mid + side));
            data[1] = meter.output(amp * (mid - side));
            c = 2;
        }
        for (; c < channels; ++c) data[c] = meter.output(amp * data[c]);
    }
    return meter;
}
} // namespace prism
