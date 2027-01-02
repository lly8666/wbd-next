use std::{ffi::c_char,os::fd::{FromRawFd,OwnedFd},time::{Duration,Instant}};
use wbd_platform::linux_virtual_tap::{OwnedVirtualTap,Ready};
use wbd_platform::virtual_lan::{VirtualLan,LanSubmit,AuthorityReceive,ArpReply};
use std::{sync::mpsc,thread};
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
enum Event{Control(ArpReply),Armed,Done}
fn inspect(fd:OwnedFd,name:&str,seed:&[u8;10],token:&str)->String{
    let tap=match OwnedVirtualTap::attach(fd,name,1500){
        Ok(t)=>t,Err(e)=>return format!(r#"{{"attach":"{:?}","lease_acquired":false,"udp_echoes":0,"owned_fd_closed":true}}"#,e)
    };
    let flags=tap.interface_flags();
    let mut mac:[u8;6]=seed[..6].try_into().unwrap();mac[0]=(mac[0]&0xfc)|2;
    let xid:[u8;4]=seed[6..].try_into().unwrap();
    let lan=match VirtualLan::establish(tap,mac,xid){
        Ok(l)=>l,Err(e)=>return format!(r#"{{"attach":"OK","interface_flags":{},"setup_error":"{:?}","lease_acquired":false,"udp_echoes":0,"owned_fd_closed":true}}"#,flags,e)
    };
    let lease=lan.lease();let gateway_mac=lan.gateway_mac();
    let (mut cold,mut tx)=lan.split();
    let p0=format!("h3420/{}/0",token);let p1=format!("h3420/{}/1",token);let p2=format!("h3420/{}/2",token);
    let want0=format!("reply/{}",p0);let want1=format!("reply/{}",p1);let want2=format!("reply/{}",p2);
    let p0=udp(lease.address,p0.as_bytes());let p1=udp(lease.address,p1.as_bytes());let p2=udp(lease.address,p2.as_bytes());
    let mut buf=vec![0;cold.rx_capacity()];
    let end=Instant::now()+Duration::from_secs(5);let mut next=Instant::now();let mut cold_echo=false;
    let mut accepted=0usize;
    while Instant::now()<end{
        if Instant::now()>=next{
            match tx.send_ipv4(&p0){
                LanSubmit::Copied=>accepted+=1,LanSubmit::WouldBlock|LanSubmit::Interrupted=>{},
                _=>break,
            }
            next=Instant::now()+Duration::from_millis(1200);
        }
        match cold.wait_read(350){
            Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}=>{},
            Ready::Timeout|Ready::Interrupted=>continue,_=>break,
        }
        match cold.receive(&mut buf){
            AuthorityReceive::Datagram(ip)=>{if match_reply(ip,lease.address,want0.as_bytes()){cold_echo=true;break}},
            AuthorityReceive::ArpControl(a)=>{let _=tx.send_arp_control(a);},
            AuthorityReceive::Filtered|AuthorityReceive::WouldBlock|AuthorityReceive::Interrupted=>{},_=>break,
        }
    }
    if !cold_echo{
        let closed=cold.stop_with(tx).is_ok();
        return format!(r#"{{"attach":"OK","lease_acquired":true,"udp_echoes":0,"owned_fd_closed":{},"failure":"COLD_ECHO_FAILED"}}"#,closed)
    }
    // Exact real copied first item; invalid second admission stops batch;
    // third item remains untouched in TX, not scheduled or submitted.
    let prefix=tx.submit_batch(&[&p1,&[],&p2]);
    if prefix.accepted_prefix!=1||prefix.uncertain_index.is_some()||prefix.error!=Some(LanSubmit::NotGuestIpv4){
        let closed=cold.stop_with(tx).is_ok();
        return format!(r#"{{"attach":"OK","lease_acquired":true,"udp_echoes":1,"owned_fd_closed":{},"failure":"COPIED_PREFIX_MISMATCH"}}"#,closed)
    }
    accepted+=prefix.accepted_prefix;
    // Only readiness observed; no read after the earlier cold echo.
    let ready=matches!(cold.wait_read(1500),Ready::Events{readable:true,error:false,hangup:false,invalid:false,..});
    // Consuming transition: cold authority disappears; the same FD remains.
    // Any datagram queued by the kernel stays for the new sole reader.
    let steady=cold.into_steady();
    let binding=match steady.bind_virtual(tx,None){
        Ok(b)=>b,
        Err((read,write,error))=>{
            let closed=read.stop_with(write).is_ok();
            return format!(r#"{{"attach":"OK","lease_acquired":true,"udp_echoes":1,"owned_fd_closed":{},"readback_error":"{:?}","failure":"LINK_READBACK_NOT_VERIFIED"}}"#,closed,error)
        }
    };
    let (mut steady,mut tx,proof)=binding.into_parts();
    let binding_carrier_id=tx.carrier_id();
    let (event_tx,event_rx)=mpsc::channel::<Event>();
    let worker=thread::spawn(move||{
        let mut b=vec![0;steady.rx_capacity()];let mut first=false;let mut second=false;
        let mut filtered=0;let mut unexpected_early_tail=false;let mut lengths=[0usize;2];
        let mut waits=Vec::new();let mut armed=false;
        let end=Instant::now()+Duration::from_secs(10);
        while Instant::now()<end{
            if first&&!armed{
                // No read consumes across the transition other than this
                // unique steady thread. Arm the concurrent wait before TX2.
                armed=true;if event_tx.send(Event::Armed).is_err(){break}
            }
            let poll_start=Instant::now();
            let r=steady.wait_read(500);
            let poll_end=Instant::now();
            if armed{waits.push((poll_start,poll_end));}
            match r{
                Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}=>{},
                Ready::Timeout|Ready::Interrupted=>continue,
                _=>break,
            }
            match steady.receive(&mut b){
                AuthorityReceive::Datagram(ip)=>{
                    if !first&&match_reply(ip,lease.address,want1.as_bytes()){first=true;lengths[0]=ip.len();}
                    if !first&&match_reply(ip,lease.address,want2.as_bytes()){unexpected_early_tail=true;break}
                    if armed&&match_reply(ip,lease.address,want2.as_bytes()){second=true;lengths[1]=ip.len();break}
                }
                AuthorityReceive::ArpControl(a)=>{if event_tx.send(Event::Control(a)).is_err(){break}},
                AuthorityReceive::Filtered=>filtered+=1,
                AuthorityReceive::WouldBlock|AuthorityReceive::Interrupted=>{},
                _=>break,
            }
        }
        let _=event_tx.send(Event::Done);
        (steady,first,second,filtered,unexpected_early_tail,lengths,waits)
    });
    let mut tx_interval=None;let mut tx2_copied=false;let mut controls=0;
    let end=Instant::now()+Duration::from_secs(12);
    while Instant::now()<end{
        match event_rx.recv_timeout(Duration::from_millis(200)){
            Ok(Event::Control(reply))=>{if tx.send_arp_control(reply)==LanSubmit::Copied{controls+=1}},
            Ok(Event::Armed)=>{
                // Give the real reader a chance to enter the finite poll.
                // Overlap is measured below, not assumed from this delay.
                thread::sleep(Duration::from_millis(40));
                let a=Instant::now();let outcome=tx.submit_batch(&[&p2]);let z=Instant::now();
                tx_interval=Some((a,z));tx2_copied=outcome.accepted_prefix==1&&outcome.uncertain_index.is_none()&&outcome.error.is_none();
                if tx2_copied{accepted+=1}
            }
            Ok(Event::Done)=>break,
            Err(mpsc::RecvTimeoutError::Timeout)=>{},
            Err(mpsc::RecvTimeoutError::Disconnected)=>break,
        }
    }
    let joined=worker.join();
    match joined{
        Ok((steady,first,second,filtered,early,lengths,waits))=>{
            let overlap=tx_interval.map(|(a,z)|waits.iter().any(|(p,q)|*p<=a&&*q>a&&z>a)).unwrap_or(false);
            let closed=steady.stop_with(tx).is_ok();
            let echoes=1+first as usize+second as usize;
            let ok=closed&&echoes==3&&overlap&&tx2_copied&&!early;
            format!(r#"{{"attach":"OK","interface_flags":{},"lease_acquired":true,"guest":{:?},"gateway":{:?},"gateway_mac":{:?},"tap_ifindex":{},"tap_kernel_mtu":{},"tap_effective_mtu":{},"binding_id_matches":{},"upstream_mtu_unknown":{},"cold_echo":{},"cold_ready_without_read":{},"handoff_consumed":true,"batch_accepted_prefix":{},"batch_uncertain_none":{},"batch_error":"{:?}","steady_echo1":{},"steady_echo2":{},"early_tail":{},"accepted_ipv4_writes":{},"udp_echoes":{},"steady_echo_ip_lengths":{:?},"steady_filtered":{},"arp_controls_submitted":{},"wait_intervals":{},"actual_parallel_wait_write":{},"owned_fd_closed":{},"failure":"{}"}}"#,
                flags,lease.address,lease.gateway,gateway_mac,proof.tap().local().ifindex(),proof.tap().local().mtu(),proof.tap().effective_local_mtu(),proof.tap().carrier_id()==binding_carrier_id,proof.local_upstream_ceiling().is_none(),cold_echo,ready,prefix.accepted_prefix,prefix.uncertain_index.is_none(),prefix.error,
                first,second,early,accepted,echoes,lengths,filtered,controls,waits.len(),overlap,closed,if ok{"NONE"}else{"AUTHORITY_TEST_FAILED"})
        }
        Err(_)=>{drop(tx);r#"{"attach":"OK","lease_acquired":true,"udp_echoes":1,"owned_fd_closed":true,"failure":"STEADY_WORKER_PANIC"}"#.to_owned()}
    }
}
#[no_mangle]
pub unsafe extern "C" fn h3441_run(fd:i32,name:*const u8,name_len:usize,seed:*const u8,token:*const u8,out:*mut c_char,cap:usize){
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
