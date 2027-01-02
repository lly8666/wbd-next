use super::*;
use std::time::{Duration,Instant};
unsafe extern "C"{fn fcntl(fd:i32,cmd:i32,...)->i32;}
fn real_fd()->Option<i32>{std::env::var("H3448_REGISTRY_FD").ok()?.parse().ok()}
fn register(fd:i32)->u64{
    let mut h=0;
    assert_eq!(unsafe{wbd_m0_android_virtual_cold_register_fd_v1(fd,b"h3448tap".as_ptr(),8,1460,&mut h)},OK);
    assert_ne!(h,0);
    h
}
fn establish(h:u64)->(i32,VirtualColdInfoV1){
    let mut info=VirtualColdInfoV1::default();
    let rc=unsafe{wbd_m0_android_virtual_cold_establish_v1(h,[2,0x34,0x48,0,0,1].as_ptr(),[0x34,0x48,0,1].as_ptr(),&mut info,std::mem::size_of_val(&info))};
    (rc,info)
}
fn checksum(b:&[u8])->u16{
    let mut acc=0u32;
    for c in b.chunks(2){acc+=u32::from(u16::from_be_bytes([c[0],*c.get(1).unwrap_or(&0)]));}
    while acc>>16!=0{acc=(acc&0xffff)+(acc>>16)}
    !(acc as u16)
}
// Ordinary UDP nonce fixture, not M4 and not synthetic auth.
fn plain_udp(i:VirtualColdInfoV1,payload:&[u8])->Vec<u8>{
    let n=28+payload.len();
    let mut b=vec![0;n];b[0]=0x45;b[2..4].copy_from_slice(&(n as u16).to_be_bytes());b[8]=64;b[9]=17;
    b[12..16].copy_from_slice(&i.guest);b[16..20].copy_from_slice(&i.gateway);
    let sum=checksum(&b[..20]);b[10..12].copy_from_slice(&sum.to_be_bytes());
    b[20..22].copy_from_slice(&41348u16.to_be_bytes());b[22..24].copy_from_slice(&34348u16.to_be_bytes());
    b[24..26].copy_from_slice(&((8+payload.len()) as u16).to_be_bytes());b[28..].copy_from_slice(payload);b
}
#[test]
fn h3448_real_registry_owned_tap_pre_auth(){
    let Some(fd)=real_fd()else{return};
    assert_eq!(std::env::var("H3448_REGISTRY_MODE").as_deref(),Ok("normal"));
    let h=register(fd);let (rc,info)=establish(h);assert_eq!(rc,OK);
    assert_eq!(info.version,1);assert_eq!(info.gateway,[192,0,2,1]);assert!(info.host_ifindex>0);
    assert_eq!(info.host_mtu,1460);assert_eq!(info.consumer_cap,1460);assert!(info.carrier_id>0);
    let body=b"h3448-private-registry";
    let p=plain_udp(info,body);
    assert_eq!(unsafe{wbd_m0_android_virtual_cold_submit_ipv4_v1(h,p.as_ptr(),p.len())},OK);
    let mut buf=[0u8;1460];let mut found=false;
    for _ in 0..250 {
        let r=wbd_m0_android_virtual_cold_poll_read_v1(h,10);assert!(r>=0);
        let mut n=0;
        let r=unsafe{wbd_m0_android_virtual_cold_read_v1(h,buf.as_mut_ptr(),buf.len(),&mut n)};
        assert!(r>=0);
        if r==PACKET&&n==28+body.len()&&buf[9]==17&&buf[12..16]==info.gateway&&buf[16..20]==info.guest&&&buf[28..n]==body{found=true;break;}
    }
    assert!(found,"actual private UDP peer echo");
    assert_eq!(wbd_m0_android_virtual_cold_quiesce_rx_v1(h),OK);
    assert_eq!(wbd_m0_android_virtual_cold_poll_read_v1(h,5),STAGE);
    // Original cold TX remains after physical reader cutoff.
    assert_eq!(unsafe{wbd_m0_android_virtual_cold_submit_ipv4_v1(h,p.as_ptr(),p.len())},OK);
    let scope=VirtualLateScopeV1{src:info.guest,dst:info.gateway,src_port:41348,dst_port:34348,seq32:1,ack32:2};
    // Deliberately nonexistent original protected entry: native validation
    // rejects, no fake authenticated owner or public readiness.
    assert_ne!(unsafe{wbd_m0_android_virtual_cold_consume_entry_v1(h,0,&scope,std::mem::size_of_val(&scope))},OK);
    // Independently exercise Rust owner move in the same registry without
    // activating any Entry, and verify same-FD Stop after bind.
    {let s=lookup(h).unwrap();let mut st=s.phase.lock().unwrap();make_binding(&mut *st).unwrap();assert!(matches!(*st,Phase::Bound(_)));}
    assert_eq!(unsafe{wbd_m0_android_virtual_cold_submit_ipv4_v1(h,p.as_ptr(),p.len())},STAGE);
    assert_eq!(wbd_m0_android_virtual_cold_stop_v1(h),OK);
    assert_eq!(unsafe{fcntl(fd,1)},-1);
    assert_eq!(wbd_m0_android_virtual_cold_poll_read_v1(h,5),UNKNOWN);
    eprintln!("H3448_REAL_REGISTRY guest={:?} gateway={:?} actual_mtu={} ifindex={} udp_echo=true quiesced_read_rejected=true cold_tx_preserved=true invalid_entry_rejected=true same_binding_move=true fd_closed=true handle_removed=true",info.guest,info.gateway,info.host_mtu,info.host_ifindex);
}
#[test]
fn h3448_real_registry_cancel_dora(){
    let Some(fd)=real_fd()else{return};
    assert_eq!(std::env::var("H3448_REGISTRY_MODE").as_deref(),Ok("cancel"));
    let h=register(fd);
    let worker=std::thread::spawn(move||establish(h).0);
    // Wait until actual DORA setup owns the descriptor outside mutex.
    let deadline=Instant::now()+Duration::from_secs(1);
    loop{
        let s=lookup(h).unwrap();let p=s.phase.lock().unwrap();
        if matches!(*p,Phase::Establishing){break}
        drop(p);assert!(Instant::now()<deadline);std::thread::sleep(Duration::from_millis(5));
    }
    std::thread::sleep(Duration::from_millis(40));let now=Instant::now();
    assert_eq!(wbd_m0_android_virtual_cold_stop_v1(h),OK);
    let ms=now.elapsed().as_millis();assert!(ms<1200,"actual setup cancel join {ms}");
    assert_eq!(worker.join().unwrap(),CANCELLED);
    assert_eq!(unsafe{fcntl(fd,1)},-1);
    assert_eq!(wbd_m0_android_virtual_cold_poll_read_v1(h,5),UNKNOWN);
    eprintln!("H3448_REAL_CANCEL no_dhcp_response=true actual_setup_join_ms={ms} fd_closed=true handle_removed=true");
}
