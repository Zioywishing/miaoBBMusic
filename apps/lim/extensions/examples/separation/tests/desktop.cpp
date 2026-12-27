// Standalone Linux-only test. All vectors pass over anonymous pipes.
#include "../fast_model.hpp"
#include <cassert>
#include <cstdio>
#include <cstring>
#include <limits>
#include <unistd.h>
using namespace fast;
static Samples readFloats(size_t n) {
    Samples x(n);
    require(std::fread(x.data(), sizeof(float), n, stdin) == n, "fixture");
    return x;
}
static void writeFloats(const Samples &x) {
    require(std::fwrite(x.data(), sizeof(float), x.size(), stdout) == x.size(), "output");
}
static void expectFailure(const char *expected, const std::function<void()> &call) {
    try {
        call();
    } catch (const std::runtime_error &e) {
        require(std::strcmp(e.what(), expected) == 0, "unexpected failure");
        return;
    }
    throw std::runtime_error("missing failure");
}
int main(int argc, char **argv) {
    try {
        require(argc == 4, "arguments");
        const std::string action = argv[1];
        const int hz = std::stoi(argv[2]), frames = std::stoi(argv[3]);
        Dsp dsp;
        const Poll poll = [] {};
        if (action == "encode")
            writeFloats(dsp.encode(readFloats(2 * frames), hz, poll));
        else if (action == "decode")
            writeFloats(dsp.decode(readFloats(elements), frames, hz, poll));
        else if (action == "reject") {
            const auto x = readFloats(2 * frames);
            expectFailure("SAMPLE_RATE", [&] { validate(x.size(), 22050); });
            expectFailure("WINDOW_LENGTH", [&] { validate(0, hz); });
            expectFailure("WINDOW_LENGTH", [&] { validate(3, hz); });
            expectFailure("WINDOW_LENGTH", [&] { validate(x.size() + 2, hz); });
            expectFailure("TENSOR_SHAPE", [&] { dsp.decode(x, frames, hz, poll); });
            expectFailure("NON_FINITE", [&] {
                auto bad = x;
                bad[0] = std::numeric_limits<float>::infinity();
                dsp.encode(bad, hz, poll);
            });
            int times = 0;
            expectFailure("CANCEL", [&] {
                dsp.separate(
                    x, hz,
                    [](const Samples &) -> Samples { throw std::runtime_error("unexpected GPU"); },
                    [&] {
                        if (++times == 4)
                            throw std::runtime_error("CANCEL");
                    });
            });
            expectFailure("NON_FINITE", [&] {
                dsp.separate(
                    x, hz,
                    [](const Samples &v) {
                        auto y = v;
                        y[0] = std::numeric_limits<float>::quiet_NaN();
                        return y;
                    },
                    poll);
            });
            expectFailure("CANCEL", [&] {
                bool ran = false;
                dsp.separate(
                    x, hz,
                    [&](const Samples &v) {
                        ran = true;
                        return v;
                    },
                    [&] {
                        if (ran)
                            throw std::runtime_error("CANCEL");
                    });
            });
        } else if (action == "mnn") {
            // MNN may write runtime diagnostics to stdout. Keep binary results separate.
            auto file = fdopen(dup(fileno(stdout)), "wb");
            require(file && dup2(fileno(stderr), fileno(stdout)) != -1, "pipe");
            auto data = readFloats(Model::modelBytes / 4);
            const auto x = readFloats(elements), expected = readFloats(elements);
            Model model(data.data(), Model::modelBytes);
            auto check = model.check(x, expected);
            const Samples samples(x.begin(), x.begin() + 2 * frames);
            const auto start = std::chrono::steady_clock::now();
            auto result =
                dsp.separate(samples, hz, [&](const Samples &t) { return model.run(t); }, poll);
            double ms =
                std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - start)
                    .count();
            double metrics[] = {check.ms, check.relative, check.peak, check.memoryMiB, ms};
            require(fwrite(metrics, sizeof(double), 5, file) == 5, "write");
            for (auto *v : {&result.vocals, &result.instrumental})
                require(fwrite(v->data(), sizeof(float), v->size(), file) == v->size(), "write");
            fclose(file);
        } else
            throw std::runtime_error("action");
        return 0;
    } catch (const std::exception &e) {
        std::fprintf(stderr, "%s\n", e.what());
        return 1;
    }
}
