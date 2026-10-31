//! Explicit acceptance/diagnostic sample; never invoked by a media callback.
pub fn process()->serde_json::Value {
    let mut usage=std::mem::MaybeUninit::<libc::rusage>::zeroed();let code=unsafe {libc::getrusage(libc::RUSAGE_SELF,usage.as_mut_ptr())};
    if code!=0 {return serde_json::json!({"pid":std::process::id(),"available":false});}let usage=unsafe {usage.assume_init()};
    let micros=|time:libc::timeval|time.tv_sec as u64*1_000_000+time.tv_usec as u64;
    serde_json::json!({"pid":std::process::id(),"uid":unsafe {libc::getuid()},"available":true,"cpuTimeUs":micros(usage.ru_utime)+micros(usage.ru_stime),"maxRssKiB":usage.ru_maxrss,"minorFaults":usage.ru_minflt,"majorFaults":usage.ru_majflt,"voluntarySwitches":usage.ru_nvcsw,"involuntarySwitches":usage.ru_nivcsw})
}
