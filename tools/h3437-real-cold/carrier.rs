// Isolated cold/steady ownership ABI fixture; no M4 entry or protocol keys.
use std::os::fd::{FromRawFd,OwnedFd};
use wbd_platform::linux_virtual_tap::{OwnedVirtualTap,Ready};
use wbd_platform::virtual_lan::{VirtualLan,ColdRx,SteadyRx,TxAuthority,AuthorityReceive,ArpReply,LanSubmit};
struct Cold {rx:ColdRx,buf:Vec<u8>,arp:Option<ArpReply>}
struct Steady {rx:SteadyRx,buf:Vec<u8>,arp:Option<ArpReply>}
fn ready(r:Ready)->i32{match r{
 Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}=>1,
 Ready::Timeout|Ready::Interrupted=>0,
 _=>-2
}}
fn submitted(r:LanSubmit)->i32{match r{
 LanSubmit::Copied=>0,LanSubmit::WouldBlock=>1,LanSubmit::Interrupted=>2,_=>-3
}}
#[no_mangle]
pub unsafe extern "C" fn h3437_open(fd:i32,name:*const u8,n:usize,out_rx:*mut *mut Cold,out_tx:*mut *mut TxAuthority,lease:*mut u8)->i32{
 if fd<3||name.is_null()||out_rx.is_null()||out_tx.is_null()||lease.is_null()||n==0||n>15{return -1}
 // Authorised inherited fd is consumed exactly once.
 let fd=unsafe{OwnedFd::from_raw_fd(fd)};
 let Ok(name)=std::str::from_utf8(unsafe{std::slice::from_raw_parts(name,n)})else{return -2};
 let tap=match OwnedVirtualTap::attach(fd,name,1460){Ok(v)=>v,Err(e)=>{eprintln!("H3437_ATTACH {e:?}");return -3}};
 let lan=match VirtualLan::establish(tap,[2,0x34,0x37,0,0,1],[0x34,0x37,0x01,0x01]){Ok(v)=>v,Err(e)=>{eprintln!("H3437_LAN {e:?}");return -4}};
 let l=lan.lease();let (rx,tx)=lan.split();let cap=rx.rx_capacity();
 unsafe{std::ptr::copy_nonoverlapping(l.address.as_ptr(),lease,4);std::ptr::copy_nonoverlapping(l.gateway.as_ptr(),lease.add(4),4);
 out_rx.write(Box::into_raw(Box::new(Cold{rx,buf:vec![0;cap],arp:None})));out_tx.write(Box::into_raw(Box::new(tx)));}
 0
}
#[no_mangle]
pub unsafe extern "C" fn h3437_cold_poll(c:*mut Cold,ms:u16)->i32{let Some(c)=c.as_mut()else{return -1};ready(c.rx.wait_read(ms))}
#[no_mangle]
pub unsafe extern "C" fn h3437_cold_receive(c:*mut Cold,out:*mut u8,cap:usize,len:*mut usize)->i32{
 let Some(c)=c.as_mut()else{return -1};
 if out.is_null()||len.is_null()||c.arp.is_some(){return -1}
 match c.rx.receive(&mut c.buf){
  AuthorityReceive::Datagram(ip)=>{if ip.len()>cap{return -3}std::ptr::copy_nonoverlapping(ip.as_ptr(),out,ip.len());len.write(ip.len());1}
  AuthorityReceive::ArpControl(a)=>{c.arp=Some(a);2}
  AuthorityReceive::WouldBlock|AuthorityReceive::Interrupted|AuthorityReceive::Filtered=>0,
  x=>{eprintln!("H3437_RX {x:?}");-4}
 }
}
#[no_mangle]
pub unsafe extern "C" fn h3437_control(c:*mut Cold,t:*mut TxAuthority)->i32{
 let (Some(c),Some(t))=(c.as_mut(),t.as_mut())else{return -1};
 let Some(a)=c.arp.take()else{return -1};submitted(t.send_arp_control(a))
}
#[no_mangle]
pub unsafe extern "C" fn h3437_tx(t:*mut TxAuthority,ip:*const u8,n:usize)->i32{
 let Some(t)=t.as_mut()else{return -1};if ip.is_null()||n<20||n>1460{return -1}
 submitted(t.send_ipv4(std::slice::from_raw_parts(ip,n)))
}
#[no_mangle]
pub unsafe extern "C" fn h3437_wait_write(t:*mut TxAuthority,ms:u16)->i32{
 let Some(t)=t.as_mut()else{return -1};
 match t.wait_write(ms){Ready::Events{writable:true,error:false,hangup:false,invalid:false,..}=>1,Ready::Timeout|Ready::Interrupted=>0,_=>-2}
}
#[no_mangle]
pub unsafe extern "C" fn h3437_into_steady(c:*mut Cold)->*mut Steady{
 if c.is_null()||(*c).arp.is_some(){return std::ptr::null_mut()}
 let Cold{rx,buf,arp} = *Box::from_raw(c);
 Box::into_raw(Box::new(Steady{rx:rx.into_steady(),buf,arp}))
}
// Test receipt only. The steady datagram itself never goes to Go.
// Match the fixture payload + exact complete IPv4/TCP tuple and sequence.
#[no_mangle]
pub unsafe extern "C" fn h3437_steady_expect(s:*mut Steady,t:*mut TxAuthority,peer:*const u8,guest:*const u8,peer_port:u16,guest_port:u16,seq:u32,marker:*const u8,marker_len:usize)->i32{
 let (Some(s),Some(t))=(s.as_mut(),t.as_mut())else{return -1};
 if peer.is_null()||guest.is_null()||marker.is_null(){return -1}
 let peer=std::slice::from_raw_parts(peer,4);let guest=std::slice::from_raw_parts(guest,4);let marker=std::slice::from_raw_parts(marker,marker_len);
 for _ in 0..200{
  match s.rx.receive(&mut s.buf){
   AuthorityReceive::ArpControl(a)=>{s.arp=Some(a);if submitted(t.send_arp_control(s.arp.take().unwrap()))!=0{return -2}}
   AuthorityReceive::Datagram(ip)=>{
    if ip.len()<40||ip[9]!=6||&ip[12..16]!=peer||&ip[16..20]!=guest{continue}
    let hl=usize::from(ip[0]&15)*4;if ip.len()<hl+20{continue}
    let tcp=&ip[hl..];let tl=usize::from(tcp[12]>>4)*4;if tcp.len()<tl||tl<20{continue}
    if u16::from_be_bytes([tcp[0],tcp[1]])!=peer_port||u16::from_be_bytes([tcp[2],tcp[3]])!=guest_port{continue}
    let isq=u32::from_be_bytes(tcp[4..8].try_into().unwrap());
    if isq==seq&&&tcp[tl..]==marker{return 1}
   }
   AuthorityReceive::WouldBlock|AuthorityReceive::Interrupted|AuthorityReceive::Filtered=>{},
   x=>{eprintln!("H3437_STEADY_RX {x:?}");return -3}
  }
  match s.rx.wait_read(10){Ready::Timeout|Ready::Interrupted|Ready::Events{..}=>{},_=>return -4}
 }
 0
}
#[no_mangle]
pub unsafe extern "C" fn h3437_stop_cold(c:*mut Cold,t:*mut TxAuthority)->i32{
 if c.is_null()||t.is_null(){return -1}
 let c=*Box::from_raw(c);let t=*Box::from_raw(t);
 if c.rx.stop_with(t).is_ok(){0}else{-2}
}
#[no_mangle]
pub unsafe extern "C" fn h3437_stop_steady(s:*mut Steady,t:*mut TxAuthority)->i32{
 if s.is_null()||t.is_null(){return -1}
 let s=*Box::from_raw(s);let t=*Box::from_raw(t);
 if s.rx.stop_with(t).is_ok(){0}else{-2}
}
