#pragma once

// Native port of plugins/separation/{web/compute.worker.js,dsp/src/lib.rs}.
// One Fast window, interleaved stereo float32. No shared state across jobs.
#include <algorithm>
#include <cmath>
#include <complex>
#include <functional>
#include <stdexcept>
#include <vector>

namespace fast {
constexpr int rate = 44100, fft = 6144, bins = 2048, columns = 256, hop = 1024;
constexpr int window = (columns - 1) * hop, trim = fft / 2;
constexpr int elements = 4 * bins * columns;

struct Profile {
    int fft, bins;
    double compensation;
    bool vocal;
    int size() const { return 4 * bins * columns; }
};
constexpr Profile karaokeFast{6144, 2048, 1.035, true};
constexpr Profile karaoke2{5120, 2048, 1.065, false};
constexpr Profile instrumentalHQ3{6144, 3072, 1.022, false};
constexpr double pi = 3.14159265358979323846;
using Samples = std::vector<float>;
using Poll = std::function<void()>;
using Infer = std::function<Samples(const Samples &)>;
struct Stems {
    Samples vocals, instrumental;
};

inline void require(bool ok, const char *code) {
    if (!ok)
        throw std::runtime_error(code);
}
inline void finite(const Samples &x) {
    for (float v : x)
        require(std::isfinite(v), "NON_FINITE");
}
inline int validate(size_t n, int hz) {
    require(hz == rate || hz == 48000, "SAMPLE_RATE");
    require(n > 0 && n % 2 == 0 && n <= size_t(hz * 578 / 100) * 2, "WINDOW_LENGTH");
    return static_cast<int>(n / 2);
}

// Same 1,024 phases, 40-tap Blackman-windowed sinc and clamped edges as the
// original SIMD resampler. The caller supplies the exact output frame count.
inline Samples resample(const Samples &src, int from, int to, int count, const Poll &poll) {
    const int frames = static_cast<int>(src.size() / 2);
    require(frames > 0 && count > 0, "WINDOW_LENGTH");
    if (from == to && count == frames)
        return src;
    Samples dst(2 * count), table(1024 * 40);
    const double cutoff = std::min(1., double(to) / from) * .94;
    for (int p = 0; p < 1024; ++p) {
        double sum = 0;
        float *weights = table.data() + p * 40;
        for (int j = 0; j < 40; ++j) {
            const double d = j - 19. - p / 1024., x = d * cutoff;
            const double w = .42 + .5 * std::cos(pi * d / 20) + .08 * std::cos(2 * pi * d / 20);
            const double v = (std::abs(x) < 1e-12 ? 1 : std::sin(pi * x) / (pi * x)) * cutoff * w;
            weights[j] = float(v);
            sum += v;
        }
        for (int j = 0; j < 40; ++j)
            weights[j] /= float(sum);
    }
    for (int i = 0; i < count; ++i) {
        if ((i & 16383) == 0)
            poll();
        const double pos = double(i) * from / to;
        const int center = int(pos);
        const float *w = table.data() + 40 * std::min(1023, int((pos - center) * 1024));
        float l = 0, r = 0;
        if (center >= 19 && center + 20 < frames) {
            const float *x = src.data() + 2 * (center - 19);
            float oddL = 0, oddR = 0;
            for (int j = 0; j < 40; j += 2) {
                l += x[2 * j] * w[j];
                r += x[2 * j + 1] * w[j];
                oddL += x[2 * j + 2] * w[j + 1];
                oddR += x[2 * j + 3] * w[j + 1];
            }
            l += oddL;
            r += oddR;
        } else {
            for (int j = 0; j < 40; ++j) {
                const int k = 2 * std::clamp(center + j - 19, 0, frames - 1);
                l += src[k] * w[j];
                r += src[k + 1] * w[j];
            }
        }
        dst[2 * i] = l;
        dst[2 * i + 1] = r;
    }
    return dst;
}

// Factor the STFT length independently of the model's retained frequency bins.
// 6144 = 3 * 2048, 5120 = 5 * 1024. Both use the same radix-2 inner FFT.
class Dsp {
    using C = std::complex<double>;
    const Profile profile;
    const int fft, bins, elements, trim, radix, block;
    std::vector<C> roots, scratch, spectrum;
    std::vector<int> reversed;
    Samples hann, normal;
    void transform(bool inverse) {
        for (int j = 0; j < radix; ++j) {
            C *a = scratch.data() + j * block;
            for (int i = 0; i < block; ++i) {
                const auto x = spectrum[i * radix + j];
                a[reversed[i]] = inverse ? std::conj(x) : x;
            }
            for (int size = 2; size <= block; size *= 2) {
                for (int start = 0; start < block; start += size) {
                    for (int k = 0; k < size / 2; ++k) {
                        C &u = a[start + k];
                        C &v = a[start + k + size / 2];
                        const C z = v * roots[k * (fft / size)];
                        v = u - z;
                        u += z;
                    }
                }
            }
        }
        for (int k = 0; k < fft; ++k) {
            const int i = k % block;
            C y = scratch[i];
            for (int j = 1; j < radix; ++j)
                y += scratch[i + j * block] * roots[(j * k) % fft];
            spectrum[k] = inverse ? std::conj(y) : y;
        }
    }

  public:
    explicit Dsp(Profile p = karaokeFast)
        : profile(p), fft(p.fft), bins(p.bins), elements(p.size()), trim(fft / 2),
          radix(fft == 5120 ? 5 : 3), block(fft / radix),
          roots(fft), scratch(fft), spectrum(fft), reversed(block), hann(fft), normal(window + fft) {
        for (int i = 0; i < block; ++i)
            reversed[i] = (reversed[i / 2] >> 1) | ((i & 1) * (block / 2));
        for (int i = 0; i < fft; ++i) {
            roots[i] = std::polar(1., -2 * pi * i / fft);
            hann[i] = .5f - .5f * std::cos(2.f * float(pi) * float(i) / fft);
        }
        for (int f = 0; f < columns; ++f)
            for (int i = 0; i < fft; ++i)
                normal[f * hop + i] += hann[i] * hann[i];
    }
    Samples encode(const Samples &input, int hz, const Poll &poll) {
        const int n = validate(input.size(), hz);
        finite(input);
        const int count = int(std::round(double(n) * rate / hz));
        require(count <= window - fft, "WINDOW_LENGTH");
        auto x = resample(input, hz, rate, count, poll);
        // The worker first extends endpoint samples, then STFT reflects
        // around the padded window. These are two distinct boundaries.
        Samples padded(2 * window), out(elements);
        for (int i = 0; i < window; ++i) {
            const int j = 2 * std::clamp(i - trim, 0, count - 1);
            padded[2 * i] = x[j];
            padded[2 * i + 1] = x[j + 1];
        }
        for (int c = 0; c < 2; ++c)
            for (int f = 0; f < columns; ++f) {
                if ((f & 15) == 0)
                    poll();
                for (int i = 0; i < fft; ++i) {
                    int at = f * hop + i - trim;
                    if (at < 0)
                        at = -at;
                    else if (at >= window)
                        at = 2 * window - 2 - at;
                    spectrum[i] = padded[2 * at + c] * hann[i];
                }
                transform(false);
                for (int b = 0; b < bins; ++b) {
                    int k = (2 * c * bins + b) * columns + f;
                    out[k] = float(spectrum[b].real());
                    out[k + bins * columns] = float(spectrum[b].imag());
                }
            }
        finite(out);
        return out;
    }
    Samples decode(const Samples &output, int frames, int hz, const Poll &poll,
                   const Samples *original = nullptr) {
        validate(size_t(frames) * 2, hz);
        require(output.size() == size_t(elements), "TENSOR_SHAPE");
        finite(output);
        const int count = int(std::round(double(frames) * rate / hz));
        Samples target(2 * count);
        for (int c = 0; c < 2; ++c) {
            Samples wave(window + fft);
            for (int f = 0; f < columns; ++f) {
                if ((f & 15) == 0)
                    poll();
                std::fill(spectrum.begin(), spectrum.end(), C{});
                for (int b = 0; b < bins; ++b) {
                    int k = (2 * c * bins + b) * columns + f;
                    spectrum[b] = C(output[k], output[k + bins * columns]);
                    if (b)
                        spectrum[fft - b] = std::conj(spectrum[b]);
                }
                transform(true);
                for (int i = 0; i < fft; ++i)
                    wave[f * hop + i] += float(spectrum[i].real()) * hann[i] / fft;
            }
            for (int i = 0; i < count; ++i) {
                // Centered ISTFT removes trim, the worker removes another trim.
                int j = i + 2 * trim;
                const float sample = normal[j] > 1e-8f ? wave[j] / normal[j] : 0;
                target[2 * i + c] = float(sample * profile.compensation);
            }
        }
        // The two instrumental networks predict backing. Subtract at 44.1 kHz,
        // before resampling, as in the original separation worker.
        if (!profile.vocal) {
            require(original != nullptr, "ORIGINAL_REQUIRED");
            const auto dry = resample(*original, hz, rate, count, poll);
            for (size_t i = 0; i < target.size(); ++i) target[i] = dry[i] - target[i];
        }
        Samples result = resample(target, rate, hz, frames, poll);
        finite(result);
        return result;
    }
    Stems separate(const Samples &input, int hz, const Infer &infer, const Poll &poll) {
        poll();
        const int frames = validate(input.size(), hz);
        Samples output;
        {
            const auto tensor = encode(input, hz, poll);
            poll();
            output = infer(tensor);
        }
        poll();
        auto vocals = decode(output, frames, hz, poll, &input);
        Samples backing(input.size());
        for (size_t i = 0; i < input.size(); ++i)
            backing[i] = input[i] - vocals[i];
        finite(backing);
        poll();
        return {std::move(vocals), std::move(backing)};
    }
};
} // namespace fast
