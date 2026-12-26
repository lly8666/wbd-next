//! Android Bionic allocator release adapter, called exclusively by the
//! common process-wide idle/high-water gate. No packet path, GC, Java,
//! allocator tuning, object lifetime or window changes live here.
//!
//! ABI provenance (Android NDK min API 26 in tools/m0_android_root_native_build.sh):
//! https://android.googlesource.com/platform/bionic/+/android16-release/libc/include/malloc.h
//! mallopt is API 26; M_PURGE is API 28. M_PURGE_ALL (API 34) scans more
//! work, so it is tried only at a true pressure epoch's admitted idle point.
//! API 28-33 retain normal purge for explicit opt-in, not default selection.
//! https://android.googlesource.com/platform/bionic/+/main/libc/include/bits/get_device_api_level_inlines.h
//! Before API 29 the NDK device-api function is a static inline using the
//! public system property getter; don't link its API-29 exported symbol.
//! https://android.googlesource.com/platform/bionic/+/refs/tags/android-16.0.0_r2/libc/include/sys/system_properties.h

use std::os::raw::{c_char,c_int};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering};

const M_PURGE:c_int=-101;
const M_PURGE_ALL:c_int=-104;
const MIN_PURGE_API:u32=28;
const MIN_PURGE_ALL_API:u32=34;
const PROP_VALUE_MAX:usize=92;
static SDK:OnceLock<Option<u32>>=OnceLock::new();
static REJECTED:AtomicBool=AtomicBool::new(false);

#[link(name="c")]
unsafe extern "C" {
    // Public bionic libc ABI; available on the product's API-26 floor.
    fn mallopt(option:c_int,value:c_int)->c_int;
    fn __system_property_get(name:*const c_char,value:*mut c_char)->c_int;
}

fn parse_api(value:&[u8],len:c_int)->Option<u32> {
    let n=usize::try_from(len).ok()?;
    if n==0||n>=value.len()||value[n]!=0{return None}
    let digits=&value[..n];
    if !digits.iter().all(u8::is_ascii_digit){return None}
    std::str::from_utf8(digits).ok()?.parse::<u32>().ok().filter(|&api|api>0)
}

fn device_api()->Option<u32> {
    let mut value=[0u8;PROP_VALUE_MAX];
    // SAFETY: The property name has static NUL termination; the public
    // system-property ABI writes at most PROP_VALUE_MAX bytes including NUL.
    // ro.build.version.sdk is the same immutable device property used by
    // the NDK's pre-29 inline device API query. Unknown/malformed => no-op.
    let n=unsafe{__system_property_get(
        b"ro.build.version.sdk\0".as_ptr().cast(),value.as_mut_ptr().cast())};
    parse_api(&value,n)
}
fn sdk()->Option<u32>{*SDK.get_or_init(device_api)}
pub(crate) fn supported()->bool{sdk().is_some_and(|api|api>=MIN_PURGE_API)}
pub(crate) fn default_enabled()->bool{sdk().is_some_and(|api|api>=MIN_PURGE_ALL_API)}
fn option_for_api(api:u32)->Option<c_int>{
    if api>=MIN_PURGE_ALL_API{Some(M_PURGE_ALL)}else if api>=MIN_PURGE_API{Some(M_PURGE)}else{None}
}

/// Called once per admitted idle epoch, out of owner/queue/packet locks.
/// None: unsupported or previously rejected API. Some: exact native result
/// (bionic reports 1 on success, 0 on error). Success alone is not proof
/// that the allocator released any resident pages; qualify with PSS/RSS.
pub(crate) fn reclaim()->Option<i32>{
    if REJECTED.load(Ordering::Relaxed){return None}
    let option=option_for_api(sdk()?)?;
    // SAFETY: The documented M_PURGE/M_PURGE_ALL operations release unused
    // allocator storage. No pointer, M_DECAY_TIME tuning, or forced GC.
    // Exactly one selected operation, never a normal-purge+all-purge pair.
    let result=unsafe{mallopt(option,0)};
    if result!=1 {REJECTED.store(true,Ordering::Relaxed)}
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn h3284_android_sdk_floor_and_missing_property_fail_closed(){
        assert_eq!(option_for_api(26),None);
        assert_eq!(option_for_api(27),None);
        assert_eq!(option_for_api(28),Some(M_PURGE));
        assert_eq!(option_for_api(33),Some(M_PURGE));
        assert_eq!(option_for_api(34),Some(M_PURGE_ALL));
        assert_eq!(option_for_api(36),Some(M_PURGE_ALL));
        assert_eq!(parse_api(b"36\0",2),Some(36));
        assert_eq!(parse_api(b"36",2),None);
        assert_eq!(parse_api(b"36\0",0),None);
        assert_eq!(parse_api(b"36\0",-1),None);
        assert_eq!(parse_api(b"36x\0",3),None);
        assert_eq!(parse_api(b"42949672960\0",11),None);
    }
}
