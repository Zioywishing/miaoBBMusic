//! Fixed 64-bit C ABI sizes/offsets. Pair with the public C header assertions.
#![cfg(target_pointer_width="64")]
use miaobb_plugin_contracts::*;
use std::mem::{size_of,offset_of};
#[test]
fn published_media_layout_is_stable() {
    assert_eq!(size_of::<AudioFormat>(),12);assert_eq!(size_of::<AudioSpan>(),48);
    assert_eq!(size_of::<StreamingAudioApi>(),56);assert_eq!(size_of::<AudioNodeConfig>(),48);assert_eq!(size_of::<AudioNodeApi>(),72);
    assert_eq!(size_of::<MediaPlane>(),48);assert_eq!(size_of::<MediaInfo>(),360);
    assert_eq!(offset_of!(MediaInfo,planes),56);assert_eq!(offset_of!(MediaInfo,native_handle),248);assert_eq!(offset_of!(MediaInfo,epoch),256);assert_eq!(offset_of!(MediaInfo,ready_fence_fd),304);
    assert_eq!(size_of::<NativeGpuContext>(),32);assert_eq!(size_of::<MediaHostApi>(),96);assert_eq!(size_of::<MediaPort>(),40);
    assert_eq!(size_of::<MediaNodeConfig>(),48);assert_eq!(size_of::<MediaNodeApi>(),72);assert_eq!(size_of::<MediaSourceApi>(),48);assert_eq!(size_of::<TaskContext>(),88);
    assert_eq!(size_of::<ParameterEvent>(),40);assert_eq!(size_of::<WorkStatus>(),32);
}
