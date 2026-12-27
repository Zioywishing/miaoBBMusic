#pragma once
#include "fast_dsp.hpp"
#include <MNN/Interpreter.hpp>
#include <MNN/Tensor.hpp>
#include <chrono>
#include <memory>

namespace fast {
struct Check {
    double ms, relative, peak, memoryMiB;
};

class Model {
    using Net = MNN::Interpreter;
    std::unique_ptr<Net> net;
    MNN::Session *session = nullptr; // owned by net
    bool caching = false;
    MNN::Tensor *input = nullptr;
    MNN::Tensor *output = nullptr;
    std::unique_ptr<MNN::Tensor> upload, download;
    const int bins, elements;
    void validateTensor(const MNN::Tensor *t) const {
        require(t && t->shape() == std::vector<int>({1, 4, bins, columns}) &&
                    t->getType().code == halide_type_float && t->getType().bits == 32 &&
                    t->getType().lanes == 1 && t->size() == int(elements * sizeof(float)),
                "TENSOR_SHAPE");
    }

  public:
    static constexpr size_t modelBytes = 29734484;
    Model(const void *data, size_t bytes, const char *cachePath = nullptr, Profile p = karaokeFast)
        : bins(p.bins), elements(p.size()) {
        net.reset(Net::createFromBuffer(data, bytes));
        initialize(cachePath);
    }
    Model(const char *file, const char *cachePath, Profile p)
        : bins(p.bins), elements(p.size()) {
        net.reset(Net::createFromFile(file));
        initialize(cachePath);
    }
  private:
    void initialize(const char *cachePath) {
        require(net != nullptr, "MODEL_INVALID");
        net->setSessionMode(Net::Session_Backend_Fix);
        MNN::ScheduleConfig config;
        MNN::BackendConfig backend;
        backend.precision = MNN::BackendConfig::Precision_High;
        config.backendConfig = &backend;
#if defined(FAST_DESKTOP_TEST) && !defined(__ANDROID__)
        // Only the standalone x86_64 comparison tool can select this path.
        (void)cachePath;
        config.type = config.backupType = MNN_FORWARD_CPU;
        config.numThread = 4;
        net->setSessionHint(Net::WINOGRAD_MEMORY_LEVEL, 0);
#else
        config.type = config.backupType = MNN_FORWARD_OPENCL;
        config.mode = MNN_GPU_TUNING_FAST | MNN_GPU_MEMORY_BUFFER;
        if (cachePath && cachePath[0]) {
            net->setCacheFile(cachePath);
            caching = true;
        }
#endif
        session = net->createSession(config);
        require(session, "SESSION");
        input = net->getSessionInput(session, nullptr);
        require(input, "TENSOR_SHAPE");
        net->resizeTensor(input, {1, 4, bins, columns});
        net->resizeSession(session);
        int actual[2] = {-1, -1}, status = -1;
        require(net->getSessionInfo(session, Net::BACKENDS, actual) &&
                    net->getSessionInfo(session, Net::RESIZE_STATUS, &status) && status == 0,
                "SESSION");
#if defined(FAST_DESKTOP_TEST) && !defined(__ANDROID__)
        require(actual[0] == MNN_FORWARD_CPU || actual[0] == MNN_FORWARD_CPU_EXTENSION, "TEST_BACKEND");
#else
        // The pinned GPU-only libMNN also rejects a per-operator fallback.
        require(actual[0] == MNN_FORWARD_OPENCL, "NOT_OPENCL");
#endif
        output = net->getSessionOutput(session, nullptr);
        validateTensor(input);
        validateTensor(output);
        upload = std::make_unique<MNN::Tensor>(input, MNN::Tensor::CAFFE);
        download = std::make_unique<MNN::Tensor>(output, MNN::Tensor::CAFFE);
        require(upload->host<float>() && download->host<float>(), "MEMORY");
        net->releaseModel();
    }
  public:
    bool updateCache() {
        return caching && net->updateCacheFile(session) == MNN::NO_ERROR;
    }
    ~Model() {
        if (caching) {
            // Interpreter::~Interpreter would call updateCacheFile again.
            // Drop the session first, so no cache is written after playback.
            upload.reset();
            download.reset();
            net->releaseSession(session);
        }
    }
    Samples run(const Samples &x) {
        require(x.size() == size_t(elements), "TENSOR_SHAPE");
        finite(x);
        std::copy(x.begin(), x.end(), upload->host<float>());
        require(input->copyFromHostTensor(upload.get()), "UPLOAD");
        require(net->runSession(session) == MNN::NO_ERROR, "INFERENCE");
        require(output->copyToHostTensor(download.get()), "READBACK");
        const float *data = download->host<float>();
        Samples y(data, data + elements);
        finite(y);
        return y;
    }
    Check check(const Samples &x, const Samples &expected) {
        require(expected.size() == size_t(elements), "TENSOR_SHAPE");
        using Clock = std::chrono::steady_clock;
        const auto start = Clock::now();
        auto y = run(x);
        const auto ms = std::chrono::duration<double, std::milli>(Clock::now() - start).count();
        double diff = 0, norm = 0, peak = 0;
        for (int i = 0; i < elements; ++i) {
            const double ref = expected[i], delta = y[i] - ref;
            norm += ref * ref;
            diff += delta * delta;
            peak = std::max(peak, std::abs(delta));
        }
        require(norm > 0 && std::isfinite(norm) && std::isfinite(diff), "REFERENCE");
        float memory = -1;
        if (!net->getSessionInfo(session, Net::MEMORY, &memory) || !std::isfinite(memory))
            memory = -1;
        return {ms, std::sqrt(diff / norm), peak, memory};
    }
};
} // namespace fast
