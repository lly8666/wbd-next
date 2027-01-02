use std::{ffi::{c_char,CStr},os::fd::{FromRawFd,OwnedFd}};
use wbd_platform::linux_tun_sink::ScopedTunSink;
extern "C" { fn getuid()->u32; }
#[no_mangle] pub extern "C" fn h3436_rust_uid()->u32{unsafe{getuid()}}
#[no_mangle] pub unsafe extern "C" fn h3436_rust_attach(fd:i32,name:*const c_char,ip:*mut u8)->i32{
 if fd<0{return -1}
 let owned=OwnedFd::from_raw_fd(fd);
 if name.is_null()||ip.is_null(){return -2}
 let Ok(name)=CStr::from_ptr(name).to_str() else{return -3};
 // Isolated OS-FD attachment only. No WBD authentication owner or authenticated packet method.
 let sink=match ScopedTunSink::from_owned_fd(owned,1,name){Ok(s)=>s,Err((_e,_owned))=>return -4};
 let outcome=match sink.owned_local_ipv4(){Ok(addr)=>{std::ptr::copy_nonoverlapping(addr.as_ptr(),ip,4);1},Err(_)=>0};
 drop(sink);outcome
}
