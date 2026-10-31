/* Compiled during the concentrated ABI validation, never in a shipped plugin. */
#include "miaobb_plugin.h"
_Static_assert(sizeof(void *)==8,"The first-release ABI targets 64-bit platforms");
_Static_assert(sizeof(MiaobbAudioFormat)==12,"AudioFormat ABI");
_Static_assert(sizeof(MiaobbAudioSpan)==48,"AudioSpan ABI");
_Static_assert(sizeof(MiaobbStreamingAudioApi)==56,"StreamingAudioApi ABI");
_Static_assert(sizeof(MiaobbAudioNodeConfig)==48,"AudioNodeConfig ABI");
_Static_assert(sizeof(MiaobbAudioNodeApi)==72,"AudioNodeApi ABI");
_Static_assert(sizeof(MiaobbMediaPlane)==48,"MediaPlane ABI");
_Static_assert(sizeof(MiaobbMediaInfo)==360,"MediaInfo ABI");
_Static_assert(offsetof(MiaobbMediaInfo,planes)==56,"MediaInfo planes ABI");
_Static_assert(offsetof(MiaobbMediaInfo,native_handle)==248,"MediaInfo native handle ABI");
_Static_assert(offsetof(MiaobbMediaInfo,epoch)==256,"MediaInfo epoch ABI");
_Static_assert(offsetof(MiaobbMediaInfo,ready_fence_fd)==304,"MediaInfo fence ABI");
_Static_assert(sizeof(MiaobbNativeGpuContext)==32,"NativeGpuContext ABI");
_Static_assert(sizeof(MiaobbMediaHostApi)==96,"MediaHostApi ABI");
_Static_assert(sizeof(MiaobbMediaPort)==40,"MediaPort ABI");
_Static_assert(sizeof(MiaobbMediaNodeConfig)==48,"MediaNodeConfig ABI");
_Static_assert(sizeof(MiaobbMediaNodeApi)==72,"MediaNodeApi ABI");
_Static_assert(sizeof(MiaobbMediaSourceApi)==48,"MediaSourceApi ABI");
_Static_assert(sizeof(MiaobbTaskContext)==88,"TaskContext ABI");
_Static_assert(sizeof(MiaobbParameterEvent)==40,"ParameterEvent ABI");
_Static_assert(sizeof(MiaobbWorkStatus)==32,"WorkStatus ABI");
int main(void) {return 0;}
