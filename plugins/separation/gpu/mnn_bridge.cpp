// Small C ABI around the pinned, GPU-only MNN build. No model math on CPU.
#include <MNN/Interpreter.hpp>
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstring>
#include <memory>
#include <vector>

namespace {
struct Model {
    std::unique_ptr<MNN::Interpreter> net;
    MNN::Session* session = nullptr;
    MNN::Tensor* input = nullptr;
    std::unique_ptr<MNN::Tensor> host;
    size_t size = 0;
};
void error(char* buffer, size_t capacity, const char* message) {
    if (capacity) std::snprintf(buffer, capacity, "%s", message);
}
int run(Model& model, const float* input, float* output, char* message, size_t capacity) {
    std::copy(input, input + model.size, model.host->host<float>());
    if (!model.input->copyFromHostTensor(model.host.get())) {
        error(message, capacity, "OpenCL input upload failed"); return -1;
    }
    auto code = model.net->runSession(model.session);
    if (code != MNN::NO_ERROR) {
        error(message, capacity, "OpenCL graph execution failed"); return -2;
    }
    auto tensor = model.net->getSessionOutput(model.session, nullptr);
    if (!tensor || tensor->elementSize() != model.size) {
        error(message, capacity, "Unexpected OpenCL output shape"); return -3;
    }
    MNN::Tensor result(tensor, MNN::Tensor::CAFFE);
    if (!tensor->copyToHostTensor(&result)) {
        error(message, capacity, "OpenCL output download failed"); return -4;
    }
    for (size_t i = 0; i < model.size; ++i) {
        auto value = result.host<float>()[i];
        if (!std::isfinite(value)) { error(message, capacity, "Non-finite OpenCL output"); return -5; }
        output[i] = value;
    }
    return 0;
}
}
extern "C" {
void* miaobb_gpu_create(const char* path, int bins, int frames, char* message, size_t capacity) {
    try {
        auto model = std::make_unique<Model>();
        model->net.reset(MNN::Interpreter::createFromFile(path));
        if (!model->net) { error(message, capacity, "Invalid converted model"); return nullptr; }
        model->net->setSessionMode(MNN::Interpreter::Session_Backend_Fix);
        model->net->setCacheFile((std::string(path) + ".opencl.cache").c_str());
        MNN::ScheduleConfig config;
        config.type = MNN_FORWARD_OPENCL;
        config.backupType = MNN_FORWARD_OPENCL;
        config.mode = MNN_GPU_TUNING_FAST | MNN_GPU_MEMORY_BUFFER;
        MNN::BackendConfig backend;
        backend.precision = MNN::BackendConfig::Precision_High;
        config.backendConfig = &backend;
        model->session = model->net->createSession(config);
        if (!model->session) { error(message, capacity, "Unable to create OpenCL GPU session"); return nullptr; }
        model->input = model->net->getSessionInput(model->session, nullptr);
        if (!model->input) { error(message, capacity, "Missing model input"); return nullptr; }
        model->net->resizeTensor(model->input, {1, 4, bins, frames});
        model->net->resizeSession(model->session);
        int actual = -1, status = -1;
        model->net->getSessionInfo(model->session, MNN::Interpreter::BACKENDS, &actual);
        model->net->getSessionInfo(model->session, MNN::Interpreter::RESIZE_STATUS, &status);
        if (actual != MNN_FORWARD_OPENCL || status != 0) {
            error(message, capacity, "Graph did not allocate entirely on OpenCL"); return nullptr;
        }
        model->size = size_t(4) * bins * frames;
        model->host = std::make_unique<MNN::Tensor>(model->input, MNN::Tensor::CAFFE);
        // Compilation alone is insufficient: execute a real warm-up before enabling UI.
        std::vector<float> zeros(model->size, 0), output(model->size);
        if (run(*model, zeros.data(), output.data(), message, capacity)) return nullptr;
        model->net->updateCacheFile(model->session);
        return model.release();
    } catch (...) { error(message, capacity, "GPU initialization exception"); return nullptr; }
}
int miaobb_gpu_run(void* handle, const float* input, size_t count, float* output, char* message, size_t capacity) {
    if (!handle || !input || !output) return -1;
    try {
        auto& model = *static_cast<Model*>(handle);
        if (count != model.size) { error(message, capacity, "Invalid spectrum size"); return -2; }
        return run(model, input, output, message, capacity);
    } catch (...) { error(message, capacity, "GPU execution exception"); return -3; }
}
void miaobb_gpu_destroy(void* handle) { delete static_cast<Model*>(handle); }
}
