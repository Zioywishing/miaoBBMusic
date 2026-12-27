// Host-side deterministic vectors for the same kernel linked by the ARM64 APK.
#include "../examples/prism/prism.h"
#include <cassert>
#include <cstdint>

int main() {
    int16_t stereo[] = {12000, -4000, -32768, 32767};
    auto m = prism::process(stereo, 2, 2, .5f, .5f, 1, 1);
    assert(stereo[0] == 12000 && stereo[1] == -4000);
    assert(stereo[2] == -32768 && stereo[3] == 32767 && m.peak == 32768);
    assert(m.squares == 160000000. + 32768. * 32768 + 32767. * 32767);

    int16_t narrow[] = {18000, -6000};
    prism::process(narrow, 1, 2, 0, 0, 1, 1);
    assert(narrow[0] == 6000 && narrow[1] == 6000);

    int16_t wide[] = {18000, -6000, 26000, -24000};
    prism::process(wide, 2, 2, 1, 1, 1, 1);
    assert(wide[0] == 30000 && wide[1] == -18000);
    assert(wide[2] == 32767 && wide[3] == -32768);

    int16_t mono[] = {1000, 1000, 1000, 1000};
    auto ramp = prism::process(mono, 4, 1, 0, 1, 1, 0);
    assert(mono[0] == 750 && mono[1] == 500 && mono[2] == 250 && mono[3] == 0);
    assert(ramp.peak == 750 && ramp.squares == 875000);

    int16_t surround[] = {-1000, -1000, -500, 100};
    prism::process(surround, 1, 4, 1, 1, .5f, .5f);
    assert(surround[0] == -500 && surround[1] == -500);
    assert(surround[2] == -250 && surround[3] == 50);
}
