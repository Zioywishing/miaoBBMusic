#include "cli.hpp"
#include <mutex>
extern "C" __attribute__((visibility("default"))) int miaobb_convert_onnx(const char* source,const char* destination) {
    if(!source || !destination) return -1;
    // MNN's converter has process-global registries and command-line state.
    static std::mutex mutex;std::lock_guard<std::mutex> lock(mutex);
    const char* arguments[]={"MNNConvert","-f","ONNX","--modelFile",source,"--MNNModel",destination,"--batch","1","--bizCode","miaobb-plugin","--optimizeLevel","1"};
    modelConfig config;
    if(!MNN::Cli::initializeMNNConvertArgs(config,13,const_cast<char**>(arguments))) return config.cliExitCode?config.cliExitCode:-1;
    return MNN::Cli::convertModel(config)?0:-1;
}
