//! Android Bionic allocator release adapter, called exclusively by the
//! common process-wide idle/high-water gate. No packet path, GC, Java,
//! allocator tuning, object lifetime or window changes live here.
//!
//! ABI provenance (Android NDK min API 26 in tools/m0_android_root_native_build.sh):
//! https://android.googlesource.com/platform/bionic/+/android16-release/libc/include/malloc.h
//! mallopt is API 26; M_PURGE is API 28. M_PURGE_ALL (API 34) scans more
//! work and is deliberately not the first candidate.
//! https://android.googlesource.com/platform/bionic/+/main/libc/include/bits/get_device_api_level_inlines.h
//! Before API 29 the NDK device-api function is a static inline using the
//! public system property getter; don't link its API-29 exported symbol.
//! https://android.googlesource.com/platform/bionic/+/refs/tags/android-16.0.0_r2/libc/include/sys/system_properties.h

use std::os::raw::{c_char,c_int};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

const M_PURGE:c_int=-101;
const MIN_PURGE_API:u32=28;
const PROP_VALUE_MAX:usize=92;
static SUPPORTED:OnceLock<bool>=OnceLock::new();
static REJECTED:AtomicBool=AtomicBool::new(false);

#[link(name="c")]
unsafe extern "C" {
    // Public bionic libc ABI; available on the product's API-26 floor.
    fn mallopt(option:c_int,value:c_int)->c_int;
    fn __system_property_get(name:*const c_char,value:*mut c_char)->c_int;
}

fn supported_api(value:&[u8],len:c_int)->bool {
    let Ok(n)=usize::try_from(len) else{return false};
    if n==0||n>=value.len()||value[n]!=0{return false}
    let digits=&value[..n];
    if !digits.iter().all(u8::is_ascii_digit){return false}
    std::str::from_utf8(digits).ok()
        .and_then(|v|v.parse::<u32>().ok())
        .is_some_and(|api|api>=MIN_PURGE_API)
}

fn device_supports_purge()->bool {
    let mut value=[0u8;PROP_VALUE_MAX];
    // SAFETY: The property name has static NUL termination; the public
    // system-property ABI writes at most PROP_VALUE_MAX bytes including NUL.
    // ro.build.version.sdk is the same immutable device property used by
    // the NDK's pre-29 inline device API query. Unknown/malformed => no-op.
    let n=unsafe{__system_property_get(
        b"ro.build.version.sdk\0".as_ptr().cast(),value.as_mut_ptr().cast())};
    supported_api(&value,n)
}

/// Called once per admitted idle epoch, out of owner/queue/packet locks.
/// None: unsupported or previously rejected API. Some: exact native result
/// (bionic reports 1 on success, 0 on error). Success alone is not proof
/// that the allocator released any resident pages; qualify with PSS/RSS.
pub(crate) fn reclaim()->Option<i32>{
    if REJECTED.load(Ordering::Relaxed)||!*SUPPORTED.get_or_init(device_supports_purge){
        return None
    }
    // SAFETY: The platform's documented M_PURGE releases only unused
    // allocator-owned storage. It has no pointer or per-object operation.
    // No M_DECAY_TIME changes and no repeated/aggressive M_PURGE_ALL scan.
    let result=unsafe{mallopt(M_PURGE,0)};
    if result!=1 {REJECTED.store(true,Ordering::Relaxed)}
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn h3284_android_sdk_floor_and_missing_property_fail_closed(){
        assert!(!supported_api(b"26\0",2));
        assert!(!supported_api(b"27\0",2));
        assert!(supported_api(b"28\0",2));
        assert!(supported_api(b"36\0",2));
        assert!(!supported_api(b"36",2));
        assert!(!supported_api(b"36\0",0));
        assert!(!supported_api(b"36\0",-1));
        assert!(!supported_api(b"36x\0",3));
        assert!(!supported_api(b"42949672960\0",11));
    }
}
