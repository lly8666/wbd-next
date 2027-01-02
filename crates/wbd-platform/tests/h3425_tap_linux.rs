#![cfg(all(target_os="linux",target_env="gnu",any(target_arch="x86_64",target_arch="aarch64")))]
use std::io::Write;
use std::os::fd::{FromRawFd,OwnedFd};
use std::time::{Duration,Instant};
use wbd_platform::linux_virtual_tap::{OwnedVirtualTap,Receive,Submit,Ready};

fn checksum(bytes:&[u8])->u16{
    let mut sum=0u32;
    for x in bytes.chunks(2){sum+=u16::from_be_bytes([x[0],*x.get(1).unwrap_or(&0)]) as u32;}
    while sum>>16!=0{sum=(sum&0xffff)+(sum>>16);}
    !(sum as u16)
}
fn udp(payload:&[u8])->Vec<u8>{
    let len=(28+payload.len()) as u16;
    let mut v=vec![0;len as usize];
    v[0]=0x45;v[2..4].copy_from_slice(&len.to_be_bytes());v[8]=64;v[9]=17;
    v[12..16].copy_from_slice(&[192,0,2,2]);v[16..20].copy_from_slice(&[192,0,2,1]);
    let sum=checksum(&v[..20]);v[10..12].copy_from_slice(&sum.to_be_bytes());
    v[20..22].copy_from_slice(&34325u16.to_be_bytes());v[22..24].copy_from_slice(&34324u16.to_be_bytes());
    v[24..26].copy_from_slice(&(len-20).to_be_bytes());v[28..].copy_from_slice(payload);
    v
}
#[test]
#[ignore = "requires exclusive authorized TAP transfer from isolated Linux fixture"]
fn h3425_owned_tap_actor(){
    let report=std::fs::read_to_string("/proc/self/status").unwrap();
    let lookup=|key:&str|report.lines().find(|line|line.starts_with(key)).unwrap().split(':').nth(1).unwrap().trim();
    assert!(lookup("Uid:").split_whitespace().all(|u|u=="65534"));
    assert_eq!(lookup("CapEff:"),"0000000000000000");
    assert_eq!(lookup("CapPrm:"),"0000000000000000");
    assert_eq!(lookup("CapBnd:"),"0000000000000000");
    println!("ACTOR_UID=65534 CAP_EFF=0 CAP_PRM=0 CAP_BND=0");
    let raw:i32=std::env::var("H3425_FD").unwrap().parse().unwrap();
    assert!(raw>=3);
    // SAFETY: fixture explicitly transfers this inherited descriptor and
    // closes its own copy. This test becomes its sole read/write consumer.
    let fd=unsafe{OwnedFd::from_raw_fd(raw)};
    let mut tap=OwnedVirtualTap::attach(fd,"h3425tap",1500).unwrap();
    assert_eq!(tap.interface_name(),"h3425tap");
    println!("TAP_REAL_NAME={} FLAGS={:#06x} BUDGET={}",tap.interface_name(),tap.interface_flags(),tap.l3_budget());
    let mut buf=[0u8;1515];
    assert_eq!(tap.receive(&mut buf[..1514]),Receive::BufferTooSmall);
    let deadline=Instant::now()+Duration::from_secs(3);
    loop{
        match tap.receive(&mut buf){
            Receive::WouldBlock=>break,
            Receive::Frame(_)|Receive::Malformed(_)|Receive::Interrupted|Receive::OversizeOrTruncated=>{},
            other=>panic!("unexpected initial input: {other:?}"),
        }
        assert!(Instant::now()<deadline);
    }
    println!("ACTOR_READY EAGAIN_CONFIRMED");std::io::stdout().flush().unwrap();
    let deadline=Instant::now()+Duration::from_secs(10);
    let mut oversize=0;
    let mut replies=0;
    while replies<3||oversize<1{
        assert!(Instant::now()<deadline,"replies={replies} oversize={oversize}");
        let ready=tap.wait_ready(true,false,250);
        match ready{
            Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}=>{},
            Ready::Timeout|Ready::Interrupted=>continue,
            _=>panic!("unexpected readiness {ready:?}"),
        }
        match tap.receive(&mut buf){
            Receive::OversizeOrTruncated=>{oversize+=1;println!("OVERSIZE_NOT_DELIVERED");},
            Receive::Frame(frame)=>{
                let Ok(Some(ip))=frame.ip_packet() else {continue};
                if ip.len()<28||ip[9]!=17||ip[12..16]!=[192,0,2,1]||ip[16..20]!=[192,0,2,2]||
                    ip[20..24]!=[0x86,0x14,0x86,0x15]||!ip[28..].starts_with(b"H3425-IN-"){
                    continue
                }
                assert_eq!(&ip[28..],format!("H3425-IN-{replies}").as_bytes());
                let mut header=[0u8;14];
                header[..6].copy_from_slice(&frame.source());header[6..12].copy_from_slice(&frame.destination());
                header[12..].copy_from_slice(&0x0800u16.to_be_bytes());
                let reply=udp(format!("H3425-OUT-{replies}").as_bytes());
                let sent=if replies==1{
                    // Contiguous and vectored syscall variants, one frame each.
                    let mut whole=header.to_vec();whole.extend_from_slice(&reply);
                    tap.submit_frame(&whole)
                }else{tap.submit_ip(&header,&reply)};
                assert_eq!(sent,Submit::Accepted);
                println!("ACTOR_PACKET_{replies}_COPIED");
                replies+=1;
            },
            Receive::WouldBlock|Receive::Interrupted|Receive::Malformed(_)=>{},
            other=>panic!("unexpected receive {other:?}"),
        }
    }
    tap.stop();
    println!("ACTOR_STOP_CLOSED");
}
