use std::{ffi::c_char,os::fd::{FromRawFd,OwnedFd},time::{Duration,Instant}};
use wbd_platform::linux_virtual_tap::{OwnedVirtualTap,Ready};
use wbd_platform::virtual_lan::{VirtualLan,LanSubmit,LanReceive};
const TARGET:[u8;4]=[10,0,2,2];const PORT:u16=34320;const SPORT:u16=38320;
fn u16at(b:&[u8],p:usize)->u16{u16::from_be_bytes([b[p],b[p+1]])}
fn put16(b:&mut [u8],p:usize,v:u16){b[p..p+2].copy_from_slice(&v.to_be_bytes());}
fn sum(b:&[u8])->u16{
    let mut s=0u32;for c in b.chunks(2){s+=u16::from_be_bytes([c[0],*c.get(1).unwrap_or(&0)]) as u32;}
    while s>>16!=0{s=(s&65535)+(s>>16);} !(s as u16)
}
fn udp(src:[u8;4],p:&[u8])->Vec<u8>{
    let mut b=vec![0;28+p.len()];let len=b.len() as u16;b[0]=0x45;put16(&mut b,2,len);
    b[8]=64;b[9]=17;b[12..16].copy_from_slice(&src);b[16..20].copy_from_slice(&TARGET);
    let c=sum(&b[..20]);put16(&mut b,10,c);put16(&mut b,20,SPORT);put16(&mut b,22,PORT);
    put16(&mut b,24,8+p.len() as u16);b[28..].copy_from_slice(p);b
}
fn match_reply(ip:&[u8],src:[u8;4],want:&[u8])->bool{
    if ip.len()<28||ip[9]!=17||ip[12..16]!=TARGET||ip[16..20]!=src||u16at(ip,6)&0x3fff!=0{return false}
    let h=(ip[0]&15) as usize*4;if h+8>ip.len(){return false}let u=&ip[h..];
    u16at(u,0)==PORT&&u16at(u,2)==SPORT&&u16at(u,4) as usize==u.len()&&&u[8..]==want
}
fn inspect(fd:OwnedFd,name:&str,seed:&[u8;10],token:&str)->String{
    let tap=match OwnedVirtualTap::attach(fd,name,1500){
        Ok(t)=>t,Err(e)=>return format!(r#"{{"attach":"{:?}","lease_acquired":false,"udp_echoes":0,"owned_fd_closed":true}}"#,e)
    };
    let flags=tap.interface_flags();
    let mut mac:[u8;6]=seed[..6].try_into().unwrap();mac[0]=(mac[0]&0xfc)|2;
    let xid:[u8;4]=seed[6..].try_into().unwrap();
    let mut lan=match VirtualLan::establish(tap,mac,xid){
        Ok(l)=>l,Err(e)=>return format!(r#"{{"attach":"OK","interface_flags":{},"setup_error":"{:?}","lease_acquired":false,"udp_echoes":0,"owned_fd_closed":true}}"#,flags,e)
    };
    let lease=lan.lease();let gateway_mac=lan.gateway_mac();let mut scratch=vec![0;lan.rx_capacity()];
    let mut sends=0;let mut echoes=0;let mut datagrams=0;let mut filtered=0;let mut answered=0;let mut lengths=[0usize;3];let mut failure="NONE".to_owned();
    for i in 0..3{
        let payload=format!("h3420/{}/{}",token,i);let want=format!("reply/{}",payload);
        let packet=udp(lease.address,payload.as_bytes());let end=Instant::now()+Duration::from_secs(5);let mut next=Instant::now();
        while Instant::now()<end{
            if Instant::now()>=next{
                match lan.send_ipv4(&packet){
                    LanSubmit::Copied=>sends+=1,LanSubmit::WouldBlock|LanSubmit::Interrupted=>{},
                    e=>{failure=format!("send:{:?}",e);break}
                }
                next=Instant::now()+Duration::from_millis(1200);
            }
            match lan.wait_read(350){
                Ready::Timeout|Ready::Interrupted=>continue,
                Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}=>{},
                e=>{failure=format!("poll:{:?}",e);break}
            }
            match lan.receive(&mut scratch){
                LanReceive::Datagram(ip)=>{datagrams+=1;if match_reply(ip,lease.address,want.as_bytes()){echoes+=1;lengths[i]=ip.len();break}},
                LanReceive::Filtered=>filtered+=1,LanReceive::ArpAnswered=>answered+=1,
                LanReceive::WouldBlock|LanReceive::Interrupted=>{},
                e=>{failure=format!("receive:{:?}",e);break}
            }
        }
        if echoes!=i+1{break}
    }
    lan.stop();
    format!(r#"{{"attach":"OK","interface_flags":{},"lease_acquired":true,"lease":{{"address":{:?},"router":{:?},"server":{:?},"mask":{:?},"seconds":{}}},"gateway_mac":{:?},"accepted_ipv4_writes":{},"udp_echoes":{},"received_datagrams":{},"filtered_frames":{},"arp_answered":{},"echo_ip_lengths":{:?},"owned_fd_closed":true,"failure":"{}"}}"#,
        flags,lease.address,lease.gateway,lease.server,lease.mask,lease.seconds,gateway_mac,sends,echoes,datagrams,filtered,answered,lengths,failure)
}
#[no_mangle]
pub unsafe extern "C" fn h3427_run(fd:i32,name:*const u8,name_len:usize,seed:*const u8,token:*const u8,out:*mut c_char,cap:usize){
    let fd=unsafe{OwnedFd::from_raw_fd(fd)};
    let name=unsafe{std::slice::from_raw_parts(name,name_len)};
    let seed=unsafe{&*(seed as *const [u8;10])};
    let token=unsafe{std::slice::from_raw_parts(token,32)};
    let result=match (std::str::from_utf8(name),std::str::from_utf8(token)){
        (Ok(name),Ok(token)) if token.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b))=>inspect(fd,name,seed,token),
        _=>{drop(fd);r#"{"attach":"INVALID_ARGUMENT","lease_acquired":false,"udp_echoes":0,"owned_fd_closed":true}"#.to_owned()}
    };
    let bytes=result.as_bytes();if bytes.len()+1<=cap{unsafe{std::ptr::copy_nonoverlapping(bytes.as_ptr(),out.cast(),bytes.len());*out.add(bytes.len())=0;}}
}
