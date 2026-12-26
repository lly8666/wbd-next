// H3284 standalone Windows MSVC System allocator oracle. Not product code.
// No global allocator switch, no EmptyWorkingSet, no HeapCompact, no kernel buffer edits.
#![cfg(target_os="windows")]
use std::{ffi::c_void,mem::{self,MaybeUninit},ptr,thread,time::{Duration,Instant},hint::black_box};
type Handle=*mut c_void;
#[repr(C)] struct HeapOptimize {version:u32,flags:u32}
#[repr(C)] struct MemoryCountersEx {
    cb:u32, faults:u32, peak_working:usize, working:usize,
    peak_paged:usize,paged:usize,peak_nonpaged:usize,nonpaged:usize,
    pagefile:usize,peak_pagefile:usize,private_usage:usize,
}
#[link(name="kernel32")] extern "system" {
    fn GetProcessHeap()->Handle;
    fn GetCurrentProcess()->Handle;
    fn HeapQueryInformation(heap:Handle,cls:u32,info:*mut c_void,len:usize,ret:*mut usize)->i32;
    fn HeapSetInformation(heap:Handle,cls:u32,info:*mut c_void,len:usize)->i32;
    fn HeapValidate(heap:Handle,flags:u32,mem:*const c_void)->i32;
    fn GetLastError()->u32;
}
#[link(name="psapi")] extern "system" {
    fn GetProcessMemoryInfo(process:Handle,pmc:*mut MemoryCountersEx,cb:u32)->i32;
}
fn memory()->MemoryCountersEx {
    let mut m=MaybeUninit::<MemoryCountersEx>::zeroed();
    unsafe {
        let p=m.as_mut_ptr();
        (*p).cb=mem::size_of::<MemoryCountersEx>() as u32;
        assert_ne!(GetProcessMemoryInfo(GetCurrentProcess(),p,(*p).cb),0);
        m.assume_init()
    }
}
fn sample(arm:&str,pattern:&str,phase:&str,cycle:u32,bytes:usize) {
    let m=memory();
    println!("{{\"arm\":\"{}\",\"pattern\":\"{}\",\"phase\":\"{}\",\"cycle\":{},\"pid\":{},\"live_test_bytes\":{},\"private_bytes\":{},\"working_set_bytes\":{},\"process_commit_bytes\":{}}}",
        arm,pattern,phase,cycle,std::process::id(),bytes,m.private_usage,m.working,m.pagefile);
}
fn optimize(heap:Handle,arm:&str,cycle:u32) {
    let mut info=HeapOptimize{version:1,flags:0};
    let t=Instant::now();
    let ok=if arm=="optimize" {
        unsafe{HeapSetInformation(heap,3,(&mut info as *mut HeapOptimize).cast(),mem::size_of::<HeapOptimize>())}
    } else { 1 };
    let err=if ok==0{unsafe{GetLastError()}}else{0};
    println!("{{\"arm\":\"{}\",\"phase\":\"operation\",\"cycle\":{},\"api_called\":{},\"success\":{},\"win_error\":{},\"elapsed_us\":{}}}",
        arm,cycle,arm=="optimize",ok!=0,err,t.elapsed().as_micros());
    assert_ne!(ok,0,"documented OptimizeResources failed");
}
fn payload(i:usize,n:usize)->Vec<u8> {
    let v=(i%241+1) as u8;
    let b=vec![v;n];black_box(&b);
    b
}
fn verify(rows:&[(usize,Vec<u8>)]) {
    for (i,b) in rows {
        let mark=(i%241+1) as u8;
        assert!(b.iter().all(|x|*x==mark));
    }
}
fn main() {
    assert_eq!(mem::size_of::<HeapOptimize>(),8);
    assert_eq!(mem::size_of::<MemoryCountersEx>(),80);
    let mut args=std::env::args().skip(1);
    let arm=args.next().expect("control/optimize");
    let pattern=args.next().expect("mixed/small");
    assert!(matches!(arm.as_str(),"control"|"optimize") && matches!(pattern.as_str(),"small"|"mixed"));
    let heap=unsafe{GetProcessHeap()};assert!(!heap.is_null());
    let mut compat=0u32;let mut ret=0usize;
    let ok=unsafe{HeapQueryInformation(heap,0,(&mut compat as *mut u32).cast(),4,&mut ret)};
    assert_ne!(ok,0);assert_eq!(ret,4);
    let base=payload(2,8192);
    assert_ne!(unsafe{HeapValidate(heap,0,base.as_ptr().cast())},0,"real default Rust Vec allocation not in process heap");
    drop(base);
    println!("{{\"arm\":\"{}\",\"pattern\":\"{}\",\"phase\":\"abi\",\"heap_compat\":{},\"heap_size_abi\":{},\"memory_abi\":{},\"rust_vec_process_heap_valid\":true}}",
        arm,pattern,compat,mem::size_of::<HeapOptimize>(),mem::size_of::<MemoryCountersEx>());
    let mut long_lived:Vec<(usize,Vec<u8>)>=Vec::new();
    for i in 0..64{long_lived.push((i,payload(i,65536)));}
    verify(&long_lived);
    let live_base=long_lived.iter().map(|x|x.1.len()).sum::<usize>();
    sample(&arm,&pattern,"warm_baseline",0,live_base);
    for cycle in 1..=2 {
        let sizes:&[(usize,usize)]=if pattern=="small"{
            &[(512,8192),(1024,8192),(2048,16384),(4096,4096),(8192,1024)]
        }else{
            &[(512,8192),(2048,8192),(4096,4096),(32768,512),(131072,128),(524288,16)]
        };
        let mut ephemeral:Vec<(usize,Vec<u8>)>=Vec::with_capacity(sizes.iter().map(|x|x.1).sum());
        let mut count=0usize;let mut loaded_bytes=0usize;
        let alloc_start=Instant::now();
        for &(n,c) in sizes {
            for _ in 0..c {
                count+=1;
                let i=count+cycle as usize*100000;
                ephemeral.push((i,payload(i,n)));loaded_bytes+=n;
            }
        }
        let alloc_us=alloc_start.elapsed().as_micros();
        verify(&ephemeral);verify(&long_lived);
        println!("{{\"arm\":\"{}\",\"pattern\":\"{}\",\"phase\":\"allocated\",\"cycle\":{},\"alloc_count\":{},\"alloc_bytes\":{},\"alloc_us\":{}}}",
            arm,pattern,cycle,count,loaded_bytes,alloc_us);
        sample(&arm,&pattern,"loaded",cycle,live_base+loaded_bytes);
        // Keep sparse live blocks during first idle, exactly model real
        // retained owners without freeing any live buffer behind their handles.
        let retained:Vec<_>=ephemeral.drain(..).enumerate().filter_map(|(i,x)|if i%64==0{Some(x)}else{None}).collect();
        drop(ephemeral);
        let retained_bytes=retained.iter().map(|x|x.1.len()).sum::<usize>();
        sample(&arm,&pattern,"free_partial",cycle,live_base+retained_bytes);
        thread::sleep(Duration::from_secs(3));
        sample(&arm,&pattern,"idle_before",cycle,live_base+retained_bytes);
        optimize(heap,&arm,cycle);
        sample(&arm,&pattern,"idle_after_immediate",cycle,live_base+retained_bytes);
        thread::sleep(Duration::from_secs(3));
        sample(&arm,&pattern,"idle_after",cycle,live_base+retained_bytes);
        verify(&retained);verify(&long_lived);
        drop(retained);
        sample(&arm,&pattern,"free_all_ephemeral",cycle,live_base);
        thread::sleep(Duration::from_secs(1));
        assert_ne!(unsafe{HeapValidate(heap,0,ptr::null())},0);
    }
    verify(&long_lived);drop(long_lived);
    sample(&arm,&pattern,"end",0,0);
}
