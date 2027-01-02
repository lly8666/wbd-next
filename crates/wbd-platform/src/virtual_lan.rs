//! Standalone ordinary IPv4 guest LAN on an authorized TAP. The platform
//! creator retains link lifecycle and routing. This owner alone consumes
//! frames; DHCP acquisition and gateway ARP are local standard protocols.
//! No host route changes, new descriptors, tunnel protocol or forwarding service.
//! Bounded initial lease only: expiry closes data admission; caller must stop
//! and reacquire. No DHCP renewal, IPv6, VLAN, local peer ARP cache, or multicast.
use super::linux_virtual_tap::{OwnedVirtualTap,TapRx,TapTx,TapLateControl,Ready,Receive,Submit,EthernetFrame,TapLinkObservation,LocalLinkObservation,LinkObserveError};
use std::time::{Duration,Instant};
use std::sync::atomic::{AtomicBool,Ordering};

type Ip=[u8;4];type Mac=[u8;6];
const BROADCAST:Mac=[255;6];
const ALL:Ip=[255;4];
const ZERO:Ip=[0;4];

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct Lease{pub address:Ip,pub gateway:Ip,pub mask:Ip,pub server:Ip,pub seconds:u32}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum SetupError{Cancelled,InvalidIdentity,DiscoverTimeout,RequestTimeout,Nak,InvalidLease,ArpTimeout,Read(i32),End,Transmit(Submit),Poll(Ready)}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum LanSubmit { Copied, WouldBlock, Interrupted, Uncertain{reported:usize,expected:usize}, Failed(i32), NotGuestIpv4, UnsupportedDestination, LeaseExpired }
#[derive(Debug,PartialEq,Eq)]
pub enum LanReceive<'a>{Datagram(&'a[u8]),Filtered,ArpAnswered,ArpNotAnswered(Submit),WouldBlock,Interrupted,End,Failed(i32),BufferTooSmall,Malformed,LeaseExpired}

#[derive(Clone,Copy,Debug,Default)]
struct Dhcp {kind:u8,addr:Ip,server:Option<Ip>,router:Option<Ip>,mask:Option<Ip>,seconds:Option<u32>}
fn u16at(b:&[u8],p:usize)->u16{u16::from_be_bytes([b[p],b[p+1]])}
fn put16(b:&mut [u8],p:usize,v:u16){b[p..p+2].copy_from_slice(&v.to_be_bytes());}
fn sum(b:&[u8])->u16{
    let mut s=0u32;
    for c in b.chunks(2){s+=u16::from_be_bytes([c[0],*c.get(1).unwrap_or(&0)]) as u32;}
    while s>>16!=0{s=(s&65535)+(s>>16);} !(s as u16)
}
fn eth(dst:Mac,src:Mac,kind:u16)->[u8;14]{
    let mut b=[0;14];b[..6].copy_from_slice(&dst);b[6..12].copy_from_slice(&src);put16(&mut b,12,kind);b
}
fn ip_header(b:&[u8])->Option<usize>{
    if b.len()<20||b[0]>>4!=4||u16at(b,2) as usize!=b.len(){return None}
    let h=(b[0]&15) as usize*4;
    if h<20||h>b.len()||sum(&b[..h])!=0{return None}Some(h)
}
fn is_unicast(a:Ip)->bool{a!=ZERO&&a!=ALL&&a[0]!=0&&a[0]!=127&&a[0]<224}
fn valid_mac(a:Mac)->bool{a!=[0;6]&&(a[0]&1)==0}
fn same_net(a:Ip,b:Ip,m:Ip)->bool{(u32::from_be_bytes(a)^u32::from_be_bytes(b))&u32::from_be_bytes(m)==0}
fn valid_lease(l:Lease)->bool{
    let m=u32::from_be_bytes(l.mask);let host=!m;
    let a=u32::from_be_bytes(l.address)&host;
    let g=u32::from_be_bytes(l.gateway)&host;
    m!=0&&host>=3&&host&host.wrapping_add(1)==0&&a!=0&&a!=host&&g!=0&&g!=host&&is_unicast(l.address)&&is_unicast(l.gateway)
        &&is_unicast(l.server)&&l.address!=l.gateway&&same_net(l.address,l.gateway,l.mask)&&l.seconds>0
}
fn dhcp_frame(mac:Mac,xid:[u8;4],offer:Option<Dhcp>)->[u8;342]{
    let mut f=[0u8;342];f[..14].copy_from_slice(&eth(BROADCAST,mac,0x0800));
    f[14]=0x45;put16(&mut f,16,328);f[22]=64;f[23]=17;f[30..34].fill(255);
    let c=sum(&f[14..34]);put16(&mut f,24,c);
    put16(&mut f,34,68);put16(&mut f,36,67);put16(&mut f,38,308);
    let d=&mut f[42..];d[0]=1;d[1]=1;d[2]=6;d[4..8].copy_from_slice(&xid);
    put16(d,10,0x8000);d[28..34].copy_from_slice(&mac);
    d[236..240].copy_from_slice(&[99,130,83,99]);
    let mut i=240;
    d[i..i+3].copy_from_slice(&[53,1,if offer.is_some(){3}else{1}]);i+=3;
    d[i..i+3].copy_from_slice(&[61,7,1]);d[i+3..i+9].copy_from_slice(&mac);i+=9;
    if let Some(o)=offer{
        d[i..i+2].copy_from_slice(&[50,4]);d[i+2..i+6].copy_from_slice(&o.addr);i+=6;
        d[i..i+2].copy_from_slice(&[54,4]);d[i+2..i+6].copy_from_slice(&o.server.unwrap());i+=6;
    }
    d[i..i+7].copy_from_slice(&[55,4,1,3,6,51,255]);f
}
fn dhcp_message(f:EthernetFrame<'_>,mac:Mac,xid:[u8;4])->Option<Dhcp>{
    if f.destination()!=BROADCAST&&f.destination()!=mac{return None}
    let ip=f.ip_packet().ok()??;let h=ip_header(ip)?;
    if ip[9]!=17||u16at(ip,6)&0x3fff!=0||h+8+240>ip.len(){return None}
    let u=&ip[h..];if u16at(u,0)!=67||u16at(u,2)!=68||u16at(u,4) as usize!=u.len(){return None}
    let d=&u[8..];if d[0]!=2||d[1]!=1||d[2]!=6||d[4..8]!=xid||d[28..34]!=mac||d[236..240]!=[99,130,83,99]{return None}
    let mut o=Dhcp{addr:d[16..20].try_into().unwrap(),..Dhcp::default()};
    let mut i=240;
    while i<d.len(){
        let tag=d[i];i+=1;if tag==255{return Some(o)}if tag==0{continue}if i>=d.len(){return None}
        let n=d[i] as usize;i+=1;if i+n>d.len(){return None}let v=&d[i..i+n];i+=n;
        match tag{
            53 if n==1=>o.kind=v[0],
            54 if n==4=>o.server=Some(v.try_into().unwrap()),
            1 if n==4=>o.mask=Some(v.try_into().unwrap()),
            3 if n>=4&&n%4==0=>o.router=Some(v[..4].try_into().unwrap()),
            51 if n==4=>o.seconds=Some(u32::from_be_bytes(v.try_into().unwrap())),
            _=>{}
        }
    }None
}
fn arp_packet(mac:Mac,addr:Ip,dst:Mac,target_mac:Mac,target:Ip,op:u16)->[u8;42]{
    let mut f=[0u8;42];f[..14].copy_from_slice(&eth(dst,mac,0x0806));
    put16(&mut f,14,1);put16(&mut f,16,0x0800);f[18]=6;f[19]=4;put16(&mut f,20,op);
    f[22..28].copy_from_slice(&mac);f[28..32].copy_from_slice(&addr);f[32..38].copy_from_slice(&target_mac);f[38..42].copy_from_slice(&target);f
}
fn arp_payload(f:EthernetFrame<'_>)->Option<&[u8]>{
    let p=f.payload();
    if f.ethertype()!=0x0806||p.len()<28||p.len()>46||u16at(p,0)!=1||u16at(p,2)!=0x0800||p[4]!=6||p[5]!=4||p[8..14]!=f.source()||!valid_mac(f.source()){return None}Some(p)
}
fn arp_answer(f:EthernetFrame<'_>,mac:Mac,l:Lease)->Option<[u8;42]>{
    let p=arp_payload(f)?;
    if u16at(p,6)!=1||p[24..28]!=l.address||p[14..18]!=l.gateway||(f.destination()!=BROADCAST&&f.destination()!=mac){return None}
    Some(arp_packet(mac,l.address,f.source(),f.source(),l.gateway,2))
}
fn poll_rx(t:&mut OwnedVirtualTap)->Result<bool,SetupError>{
    match t.wait_ready(true,false,350){
        Ready::Timeout|Ready::Interrupted=>Ok(false),
        Ready::Events{readable,error:false,hangup:false,invalid:false,..}=>Ok(readable),
        x=>Err(SetupError::Poll(x))
    }
}
fn initiate(t:&mut OwnedVirtualTap,f:&[u8])->Result<(),SetupError>{
    match t.submit_frame(f){Submit::Accepted|Submit::WouldBlock|Submit::Interrupted=>Ok(()),x=>Err(SetupError::Transmit(x))}
}
fn setup_cancelled(cancel:Option<&AtomicBool>)->Result<(),SetupError>{
    if cancel.is_some_and(|c|c.load(Ordering::Acquire)){Err(SetupError::Cancelled)}else{Ok(())}
}
fn dhcp_stage(t:&mut OwnedVirtualTap,buf:&mut [u8],mac:Mac,xid:[u8;4],offer:Option<Dhcp>,cancel:Option<&AtomicBool>)->Result<Dhcp,SetupError>{
    let end=Instant::now()+Duration::from_secs(18);let mut next=Instant::now();
    let request=dhcp_frame(mac,xid,offer);
    while Instant::now()<end{
        setup_cancelled(cancel)?;
        if Instant::now()>=next{initiate(t,&request)?;next=Instant::now()+Duration::from_secs(2);}
        if !poll_rx(t)?{continue}
        setup_cancelled(cancel)?;
        match t.receive(buf){
            Receive::Frame(f)=>if let Some(r)=dhcp_message(f,mac,xid){
                if r.kind==6&&offer.is_some(){return Err(SetupError::Nak)}
                if let Some(o)=offer{
                    if r.kind==5&&r.addr==o.addr&&r.server==o.server{return Ok(r)}
                }else if r.kind==2&&is_unicast(r.addr)&&r.server.map(is_unicast)==Some(true){return Ok(r)}
            },
            Receive::Failed(e)=>return Err(SetupError::Read(e)),Receive::End=>return Err(SetupError::End),
            _=>{},
        }
    }
    setup_cancelled(cancel)?;
    Err(if offer.is_some(){SetupError::RequestTimeout}else{SetupError::DiscoverTimeout})
}
fn resolve(t:&mut OwnedVirtualTap,buf:&mut [u8],mac:Mac,l:Lease,cancel:Option<&AtomicBool>)->Result<Mac,SetupError>{
    let end=Instant::now()+Duration::from_secs(10);let mut next=Instant::now();
    let request=arp_packet(mac,l.address,BROADCAST,[0;6],l.gateway,1);
    while Instant::now()<end{
        setup_cancelled(cancel)?;
        if Instant::now()>=next{initiate(t,&request)?;next=Instant::now()+Duration::from_secs(1);}
        if !poll_rx(t)?{continue}
        setup_cancelled(cancel)?;
        match t.receive(buf){
            Receive::Frame(f)=>{
                if let Some(answer)=arp_answer(f,mac,l){initiate(t,&answer)?;}
                if let Some(p)=arp_payload(f){
                    if u16at(p,6)==2&&p[14..18]==l.gateway&&p[18..24]==mac&&p[24..28]==l.address&&f.destination()==mac{return Ok(f.source())}
                }
            }
            Receive::Failed(e)=>return Err(SetupError::Read(e)),Receive::End=>return Err(SetupError::End),_=>{}
        }
    }
    setup_cancelled(cancel)?;
    Err(SetupError::ArpTimeout)
}
/// Single packet owner. Control frames consumed in the same RX path; no
/// second reader. The caller supplies one scratch buffer per receive.
pub struct VirtualLan{tap:OwnedVirtualTap,mac:Mac,router_mac:Mac,lease:Lease,expires:Instant}
impl VirtualLan{
    pub fn establish(tap:OwnedVirtualTap,mac:Mac,xid:[u8;4])->Result<Self,SetupError>{
        Self::establish_inner(tap,mac,xid,None)
    }
    /// Optional setup cancellation. The caller sets the flag and waits for
    /// this owning synchronous operation to return before system cleanup;
    /// no FD revocation while a syscall runs, bounded existing 350ms poll.
    pub fn establish_with_cancel(tap:OwnedVirtualTap,mac:Mac,xid:[u8;4],cancel:&AtomicBool)->Result<Self,SetupError>{
        Self::establish_inner(tap,mac,xid,Some(cancel))
    }
    fn establish_inner(mut tap:OwnedVirtualTap,mac:Mac,xid:[u8;4],cancel:Option<&AtomicBool>)->Result<Self,SetupError>{
        setup_cancelled(cancel)?;
        if !valid_mac(mac)||mac[0]&2==0||xid==[0;4]{return Err(SetupError::InvalidIdentity)}
        let mut buf=vec![0;tap.rx_capacity()];
        let o=dhcp_stage(&mut tap,&mut buf,mac,xid,None,cancel)?;
        let a=dhcp_stage(&mut tap,&mut buf,mac,xid,Some(o),cancel)?;
        let lease=Lease{address:a.addr,server:a.server.ok_or(SetupError::InvalidLease)?,
            gateway:a.router.or(o.router).ok_or(SetupError::InvalidLease)?,mask:a.mask.or(o.mask).ok_or(SetupError::InvalidLease)?,
            seconds:a.seconds.or(o.seconds).ok_or(SetupError::InvalidLease)?};
        if !valid_lease(lease){return Err(SetupError::InvalidLease)}
        let expires=Instant::now()+Duration::from_secs(lease.seconds as u64);
        let router_mac=resolve(&mut tap,&mut buf,mac,lease,cancel)?;
        setup_cancelled(cancel)?;
        Ok(Self{tap,mac,router_mac,lease,expires})
    }
    pub fn lease(&self)->Lease{self.lease}
    pub fn gateway_mac(&self)->Mac{self.router_mac}
    pub fn rx_capacity(&self)->usize{self.tap.rx_capacity()}
    pub fn wait_read(&mut self,ms:u16)->Ready{self.tap.wait_ready(true,false,ms)}
    pub fn send_ipv4(&mut self,ip:&[u8])->LanSubmit{
        if Instant::now()>=self.expires{return LanSubmit::LeaseExpired}
        if ip_header(ip).is_none()||ip[12..16]!=self.lease.address{return LanSubmit::NotGuestIpv4}
        let dst:Ip=ip[16..20].try_into().unwrap();
        // Route only to learned next hop; no arbitrary on-link peer resolution.
        if !is_unicast(dst)||(same_net(dst,self.lease.address,self.lease.mask)&&dst!=self.lease.gateway){return LanSubmit::UnsupportedDestination}
        let h=eth(self.router_mac,self.mac,0x0800);
        match self.tap.submit_ip(&h,ip){
            Submit::Accepted=>LanSubmit::Copied,Submit::WouldBlock=>LanSubmit::WouldBlock,Submit::Interrupted=>LanSubmit::Interrupted,
            Submit::Uncertain{reported,expected}=>LanSubmit::Uncertain{reported,expected},Submit::Failed(e)=>LanSubmit::Failed(e),
            Submit::Rejected(_)=>LanSubmit::NotGuestIpv4,
        }
    }
    pub fn receive<'a>(&mut self,buf:&'a mut [u8])->LanReceive<'a>{
        if Instant::now()>=self.expires{return LanReceive::LeaseExpired}
        match self.tap.receive(buf){
            Receive::Frame(f)=>{
                if let Some(answer)=arp_answer(f,self.mac,self.lease){
                    if f.source()!=self.router_mac{return LanReceive::Filtered}
                    return match self.tap.submit_frame(&answer){Submit::Accepted=>LanReceive::ArpAnswered,x=>LanReceive::ArpNotAnswered(x)}
                }
                if f.ethertype()!=0x0800||f.destination()!=self.mac||f.source()!=self.router_mac{return LanReceive::Filtered}
                match f.ip_packet(){
                    Ok(Some(ip)) if ip_header(ip).is_some()&&ip[16..20]==self.lease.address=>LanReceive::Datagram(ip),
                    Ok(Some(ip)) if ip_header(ip).is_some()=>LanReceive::Filtered,
                    _=>LanReceive::Malformed,
                }
            }
            Receive::WouldBlock=>LanReceive::WouldBlock,Receive::Interrupted=>LanReceive::Interrupted,
            Receive::End=>LanReceive::End,Receive::Failed(e)=>LanReceive::Failed(e),Receive::BufferTooSmall=>LanReceive::BufferTooSmall,
            Receive::Malformed(_)|Receive::OversizeOrTruncated=>LanReceive::Malformed,
        }
    }
    pub fn stop(self){self.tap.stop();}
}

/// Immutable link identity and initial lease deadline, copied once at split.
/// No mutable per-packet shared route state. A later renewal/reconfiguration
/// must coordinate both authorities separately; this prototype expires only.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
struct Link{mac:Mac,router_mac:Mac,lease:Lease,expires:Instant}
impl Link{
    fn header(self,ip:&[u8])->Result<[u8;14],LanSubmit>{
        if Instant::now()>=self.expires{return Err(LanSubmit::LeaseExpired)}
        if ip_header(ip).is_none()||ip[12..16]!=self.lease.address{return Err(LanSubmit::NotGuestIpv4)}
        let dst:Ip=ip[16..20].try_into().unwrap();
        if !is_unicast(dst)||(same_net(dst,self.lease.address,self.lease.mask)&&dst!=self.lease.gateway){return Err(LanSubmit::UnsupportedDestination)}
        Ok(eth(self.router_mac,self.mac,0x0800))
    }
}
fn map_submit(s:Submit)->LanSubmit{
    match s{
        Submit::Accepted=>LanSubmit::Copied,Submit::WouldBlock=>LanSubmit::WouldBlock,Submit::Interrupted=>LanSubmit::Interrupted,
        Submit::Uncertain{reported,expected}=>LanSubmit::Uncertain{reported,expected},Submit::Failed(e)=>LanSubmit::Failed(e),
        Submit::Rejected(_)=>LanSubmit::NotGuestIpv4,
    }
}
/// Single low-rate control output; only the TX authority may submit it.
/// Its private immutable link identity prevents reuse on a different link.
#[derive(Debug,PartialEq,Eq)]
pub struct ArpReply {link:Link,bytes:[u8;42]}
#[derive(Debug,PartialEq,Eq)]
pub enum AuthorityReceive<'a>{
    Datagram(&'a[u8]),Filtered,ArpControl(ArpReply),WouldBlock,Interrupted,End,
    Failed(i32),BufferTooSmall,Malformed,LeaseExpired,
}
struct RxAuthority {tap:TapRx,link:Link}
pub struct ColdRx{rx:RxAuthority}
pub struct SteadyRx{rx:RxAuthority}
pub struct TxAuthority {tap:TapTx,link:Link,late_issued:bool}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct LanBatchOutcome{pub accepted_prefix:usize,pub uncertain_index:Option<usize>,pub error:Option<LanSubmit>}
fn failed_item(index:usize,result:LanSubmit)->LanBatchOutcome{
    // Existing M4 raw-carrier conservative contract: after actual syscall,
    // EINTR, other errno or short copy mark one uncertain item; EAGAIN
    // does not. Admission rejection had no syscall. Tail is untouched.
    let uncertain=matches!(result,LanSubmit::Interrupted|LanSubmit::Failed(_)|LanSubmit::Uncertain{..});
    LanBatchOutcome{accepted_prefix:index,uncertain_index:if uncertain{Some(index)}else{None},error:Some(result)}
}
impl VirtualLan{
    pub fn split(self)->(ColdRx,TxAuthority){
        let link=Link{mac:self.mac,router_mac:self.router_mac,lease:self.lease,expires:self.expires};
        let (read,write)=self.tap.split();
        (ColdRx{rx:RxAuthority{tap:read,link}},TxAuthority{tap:write,link,late_issued:false})
    }
}
impl RxAuthority{
    fn receive<'a>(&mut self,buf:&'a mut [u8])->AuthorityReceive<'a>{
        if Instant::now()>=self.link.expires{return AuthorityReceive::LeaseExpired}
        match self.tap.receive(buf){
            Receive::Frame(f)=>{
                if let Some(bytes)=arp_answer(f,self.link.mac,self.link.lease){
                    if f.source()!=self.link.router_mac{return AuthorityReceive::Filtered}
                    return AuthorityReceive::ArpControl(ArpReply{link:self.link,bytes})
                }
                if f.ethertype()!=0x0800||f.destination()!=self.link.mac||f.source()!=self.link.router_mac{return AuthorityReceive::Filtered}
                match f.ip_packet(){
                    Ok(Some(ip)) if ip_header(ip).is_some()&&ip[16..20]==self.link.lease.address=>AuthorityReceive::Datagram(ip),
                    Ok(Some(ip)) if ip_header(ip).is_some()=>AuthorityReceive::Filtered,
                    _=>AuthorityReceive::Malformed,
                }
            }
            Receive::WouldBlock=>AuthorityReceive::WouldBlock,Receive::Interrupted=>AuthorityReceive::Interrupted,
            Receive::End=>AuthorityReceive::End,Receive::Failed(e)=>AuthorityReceive::Failed(e),Receive::BufferTooSmall=>AuthorityReceive::BufferTooSmall,
            Receive::Malformed(_)|Receive::OversizeOrTruncated=>AuthorityReceive::Malformed,
        }
    }
}
macro_rules! read_authority {
    ($name:ident)=>{
        impl $name{
            pub fn lease(&self)->Lease{self.rx.link.lease}
            pub fn rx_capacity(&self)->usize{self.rx.tap.rx_capacity()}
            /// Readiness does not consume any frame. Caller may cease
            /// polling or reading after this finite synchronous call.
            pub fn wait_read(&mut self,ms:u16)->Ready{self.rx.tap.wait_read(ms)}
            pub fn receive<'a>(&mut self,buf:&'a mut [u8])->AuthorityReceive<'a>{self.rx.receive(buf)}
            /// Both owner workers must return before joining their rights.
            pub fn stop_with(self,tx:TxAuthority)->Result<(),(Self,TxAuthority)>{
                let link=self.rx.link;let tx_link=tx.link;let late_issued=tx.late_issued;
                match self.rx.tap.stop_with(tx.tap){
                    Ok(())=>Ok(()),
                    Err((read,write))=>Err((Self{rx:RxAuthority{tap:read,link}},TxAuthority{tap:write,link:tx_link,late_issued})),
                }
            }
        }
    };
}
read_authority!(ColdRx);
read_authority!(SteadyRx);
impl ColdRx{
    /// Consumes the sole cold read authority without polling or reading.
    /// Call only after the actual cold consumer has stopped issuing reads
    /// and its synchronous call has returned. No frame is prefetched, no
    /// descriptor closure/reopen, no dup, and no second read authority.
    pub fn into_steady(self)->SteadyRx{SteadyRx{rx:self.rx}}
}
/// Cold proof of this actual single descriptor and its acquired ordinary
/// virtual IPv4 lease. No raw physical carrier identity or route PMTU.
/// Optional upstream local-link observation may only be supplied from the
/// authorized system's selected-upstream callback; it tightens the ceiling,
/// never claims that network's end-to-end PMTU.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct VirtualLinkProof{tap:TapLinkObservation,lease:Lease,gateway_mac:Mac,expires:Instant,upstream:Option<LocalLinkObservation>}
impl VirtualLinkProof{
    pub fn tap(self)->TapLinkObservation{self.tap}
    pub fn lease(self)->Lease{self.lease}
    pub fn gateway_mac(self)->Mac{self.gateway_mac}
    pub fn local_upstream_ceiling(self)->Option<LocalLinkObservation>{self.upstream}
    pub fn current(self)->bool{Instant::now()<self.expires}
    pub fn allows_destination(self,dst:Ip)->bool{
        self.current()&&is_unicast(dst)&&(!same_net(dst,self.lease.address,self.lease.mask)||dst==self.lease.gateway)
    }
}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum BindingError{WrongAuthority,Expired,Readback(LinkObserveError)}
/// Holds the sole returned steady RX and sole DATA TX immediately after
/// the real cold handoff. No Clone, no production activation, no fake
/// ownership from bytes alone. The two authorities stay available on error
/// so the outer owner can close the same pair before system cleanup.
pub struct VirtualCarrierBinding{rx:SteadyRx,tx:TxAuthority,proof:VirtualLinkProof}
impl VirtualCarrierBinding{
    pub fn proof(&self)->VirtualLinkProof{self.proof}
    pub fn late_guard_issued(&self)->bool{self.tx.late_issued}
    pub fn verify_same_link(&self)->Result<(),BindingError>{self.tx.verify_same_link(self.proof)}
    pub fn create_late_guard(&mut self,template:LateAckTemplate)->Result<LateAckAuthority,LateAckError>{self.tx.create_late_guard(self.proof,template)}
    pub fn into_parts(self)->(SteadyRx,TxAuthority,VirtualLinkProof){(self.rx,self.tx,self.proof)}
    pub fn stop(self)->Result<(),Self>{
        let proof=self.proof;
        match self.rx.stop_with(self.tx){Ok(())=>Ok(()),Err((rx,tx))=>Err(Self{rx,tx,proof})}
    }
}
impl SteadyRx{
    pub fn bind_virtual(self,tx:TxAuthority,upstream:Option<LocalLinkObservation>)->Result<VirtualCarrierBinding,(Self,TxAuthority,BindingError)>{
        if self.rx.link!=tx.link{return Err((self,tx,BindingError::WrongAuthority))}
        if Instant::now()>=self.rx.link.expires{return Err((self,tx,BindingError::Expired))}
        let tap=match self.rx.tap.observe_same_link(&tx.tap){
            Ok(t)=>t,Err(e)=>return Err((self,tx,BindingError::Readback(e)))
        };
        let proof=VirtualLinkProof{tap,lease:self.rx.link.lease,gateway_mac:self.rx.link.router_mac,expires:self.rx.link.expires,upstream};
        Ok(VirtualCarrierBinding{rx:self,tx,proof})
    }
}

impl TxAuthority{
    pub fn carrier_id(&self)->u64{self.tap.carrier_id()}
    /// Caller invokes only at existing low-rate link/owner refresh boundary, never per packet.
    /// No route lookup. A changed real link/MTU invalidates this immutable proof.
    pub fn verify_same_link(&self,proof:VirtualLinkProof)->Result<(),BindingError>{
        if !proof.current(){return Err(BindingError::Expired)}
        if proof.tap.carrier_id()!=self.tap.carrier_id()||proof.lease!=self.link.lease||proof.gateway_mac!=self.link.router_mac{return Err(BindingError::WrongAuthority)}
        let live=self.tap.observe_link().map_err(BindingError::Readback)?;
        if live!=proof.tap{return Err(BindingError::Readback(LinkObserveError::Changed))}
        Ok(())
    }
    pub(crate) fn l3_budget(&self)->usize{self.tap.l3_budget()}
    /// Only the existing isolated adapter uses this borrowed split IPv4
    /// boundary. Validate the true header + payload total and guest route.
    pub(crate) fn send_ipv4_parts(&mut self,header:&[u8],payload:&[u8])->LanSubmit{
        if Instant::now()>=self.link.expires{return LanSubmit::LeaseExpired}
        let n=match header.len().checked_add(payload.len()){Some(n)=>n,None=>return LanSubmit::NotGuestIpv4};
        if header.len()<20||header[0]>>4!=4||n>self.tap.l3_budget()||u16at(header,2) as usize!=n{return LanSubmit::NotGuestIpv4}
        let ihl=(header[0]&15) as usize*4;
        if ihl<20||ihl>header.len()||sum(&header[..ihl])!=0||header[12..16]!=self.link.lease.address{return LanSubmit::NotGuestIpv4}
        let dst:Ip=header[16..20].try_into().unwrap();
        if !is_unicast(dst)||(same_net(dst,self.link.lease.address,self.link.lease.mask)&&dst!=self.link.lease.gateway){return LanSubmit::UnsupportedDestination}
        let h=eth(self.link.router_mac,self.link.mac,0x0800);
        map_submit(self.tap.submit_ipv4_parts(&h,header,payload))
    }
    pub fn lease(&self)->Lease{self.link.lease}
    pub fn send_ipv4(&mut self,ip:&[u8])->LanSubmit{
        match self.link.header(ip){
            Ok(h)=>map_submit(self.tap.submit_ip(&h,ip)),Err(e)=>e,
        }
    }
    /// One writev per exact datagram; no sendmmsg claim. Only the true copied
    /// prefix is counted; uncertain item never contributes accepted credit.
    /// Caller retains untouched suffix, and planned L3 rather than L2 bytes
    /// are used for existing M4 accounting. No retry inside this boundary.
    pub fn submit_batch(&mut self,packets:&[&[u8]])->LanBatchOutcome{
        for (i,p) in packets.iter().enumerate(){
            let r=self.send_ipv4(p);
            if r!=LanSubmit::Copied{return failed_item(i,r)}
        }
        LanBatchOutcome{accepted_prefix:packets.len(),uncertain_index:None,error:None}
    }
    pub fn send_arp_control(&mut self,reply:ArpReply)->LanSubmit{
        if reply.link!=self.link{return LanSubmit::UnsupportedDestination}
        if Instant::now()>=self.link.expires{return LanSubmit::LeaseExpired}
        map_submit(self.tap.submit_frame(&reply.bytes))
    }
    pub fn wait_write(&mut self,ms:u16)->Ready{self.tap.wait_write(ms)}
}

/// Failure of the exact original fixed pure-ACK builder or local syscall.
/// This capability has no entry accepting arbitrary DATA/frozen payload.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum ControlSubmitError{Envelope(crate::ipv4_tcp::PacketError),Lan(LanSubmit)}
impl SteadyRx{
    /// Narrow same-FD synchronous ARP control capability. Only a standard
    /// reply produced by this link's own receive path can be submitted.
    pub fn submit_arp_control(&mut self,reply:ArpReply)->LanSubmit{
        if reply.link!=self.rx.link{return LanSubmit::UnsupportedDestination}
        if Instant::now()>=self.rx.link.expires{return LanSubmit::LeaseExpired}
        map_submit(self.rx.tap.control_frame(&reply.bytes))
    }
    /// Original fixed pure presentation ACK/SACK builder only, no DATA API,
    /// allocations or cross-worker mailbox. The caller retains actual prior
    /// authenticated evidence and updates ACK state only on real success.
    pub fn submit_pure_ack(&mut self,tuple:crate::ipv4_tcp::Ipv4Tuple<'_>,seq32:u32,ack32:u32,sacks:&[crate::ipv4_tcp::SackRange32],
        mtu:usize)->Result<usize,ControlSubmitError>{
        let mut scratch=[0u8;80];
        // Original ScopedRawIpv4Tx presentation ACK uses IPID43/Legacy.
        let packet=crate::ipv4_tcp::build_presentation_ack_sack(tuple,seq32,ack32,43,
            crate::ipv4_tcp::PacketPersona::Legacy,mtu,sacks,&mut scratch);
        // Actual stack data only; existing builder uses caller borrowed sacks.
        let packet=packet.map_err(ControlSubmitError::Envelope)?;
        let h=self.rx.link.header(packet).map_err(ControlSubmitError::Lan)?;
        match map_submit(self.rx.tap.control_ip(&h,packet)){
            LanSubmit::Copied=>Ok(packet.len()),e=>Err(ControlSubmitError::Lan(e))
        }
    }
}

/// Actual original detached cold TCP semantic identity supplied only by the
/// genuine same-DSO cold owner. No record/payload or arbitrary packet writer.
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub struct LateAckTemplate{pub src:Ip,pub dst:Ip,pub src_port:u16,pub dst_port:u16,pub seq32:u32,pub ack32:u32}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum LateAckError{AlreadyIssued,WrongScope,Exhausted,InvalidPacket,Submit(LanSubmit)}
/// Finite post-Detach original Go ACK guard. Not Clone, no reader and no
/// DATA operation. The original Go timer and MarshalSegment generate each
/// actual packet (including original changing IPv4 IP-ID/checksum); Rust
/// never reconstructs or replays one frozen entire IPv4 datagram.
pub struct LateAckAuthority{tap:TapLateControl,link:Link,template:LateAckTemplate,mtu:usize,remaining:u8}
fn valid_late_ack(packet:&[u8],template:LateAckTemplate,mtu:usize)->bool{
    // IPv4+20-byte TCP header only. Original late ACK window is zero,
    // unlike the two immediate cold repeats with window 65535.
    if packet.len()!=40||packet[34..36]!=[0,0]{return false}
    let tuple=crate::ipv4_tcp::Ipv4Tuple{src_ip:&template.src,dst_ip:&template.dst,src_port:template.src_port,dst_port:template.dst_port};
    let trusted=crate::rx_ipv4_tcp::TrustedRx{tuple,persona:crate::ipv4_tcp::PacketPersona::Legacy,mtu,authenticated_options:None};
    match crate::rx_ipv4_tcp::parse_ack_packet(packet,trusted,false){
        Ok(a)=>a.seq32==template.seq32&&a.ack32==template.ack32&&a.sacks().is_empty(),
        Err(_)=>false,
    }
}
impl TxAuthority{
    /// One lifetime issuance on the actual immutable link identity, only
    /// after the genuine cold owner has captured its detached semantics.
    pub fn create_late_guard(&mut self,proof:VirtualLinkProof,template:LateAckTemplate)->Result<LateAckAuthority,LateAckError>{
        if self.late_issued{return Err(LateAckError::AlreadyIssued)}
        if proof.tap.carrier_id()!=self.carrier_id()||!proof.current()||proof.lease!=self.link.lease
            ||proof.gateway_mac!=self.link.router_mac||template.src!=proof.lease.address
            ||!proof.allows_destination(template.dst)||template.src_port==0||template.dst_port==0{
            return Err(LateAckError::WrongScope)
        }
        let mtu=proof.tap.effective_local_mtu().min(proof.upstream.map_or(usize::MAX,|u|u.mtu() as usize));
        if mtu<40{return Err(LateAckError::WrongScope)}
        self.late_issued=true;
        Ok(LateAckAuthority{tap:self.tap.late_control(),link:self.link,template,mtu,remaining:6})
    }
}
impl LateAckAuthority{
    pub fn remaining(&self)->u8{self.remaining}
    /// At most the six original timer invocations, not six successful
    /// syscalls. Every actual occurrence uses the original caller-supplied
    /// whole packet, exact local receipt, never a suffix retry.
    pub fn submit(&mut self,packet:&[u8])->Result<usize,LateAckError>{
        if self.remaining==0{return Err(LateAckError::Exhausted)}
        self.remaining-=1;
        if !valid_late_ack(packet,self.template,self.mtu){return Err(LateAckError::InvalidPacket)}
        let h=self.link.header(packet).map_err(LateAckError::Submit)?;
        match map_submit(self.tap.submit_ip(&h,packet)){
            LanSubmit::Copied=>Ok(packet.len()),e=>Err(LateAckError::Submit(e))
        }
    }
    /// Registry must first revoke access, fence any synchronous submission
    /// and join its original Go timer. Dropping this returned unique value
    /// then releases the final extra FD hold, not the RX/TX authorities.
    pub fn revoke(self){drop(self)}
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn late_guard_rejects_steady_window_or_payload(){
        let template=LateAckTemplate{src:[192,0,2,2],dst:[192,0,2,1],src_port:1234,dst_port:5678,seq32:9,ack32:10};
        let t=crate::ipv4_tcp::Ipv4Tuple{src_ip:&template.src,dst_ip:&template.dst,src_port:1234,dst_port:5678};
        let mut b=[0u8;80];
        let a=crate::ipv4_tcp::build_presentation_ack(t,9,10,1,crate::ipv4_tcp::PacketPersona::Legacy,1500,&mut b).unwrap();
        // Existing steady pure ACK builder uses 65535, and must not be
        // accepted as the real detached late-window-zero control.
        assert!(!valid_late_ack(a,template,1500));
        assert!(!valid_late_ack(&[0u8;41],template,1500));
    }
    #[test]fn accepted_prefix_uncertainty_contract(){
        for (r,u) in [(LanSubmit::WouldBlock,None),(LanSubmit::Interrupted,Some(2)),
            (LanSubmit::Failed(5),Some(2)),(LanSubmit::Uncertain{reported:8,expected:74},Some(2)),
            (LanSubmit::NotGuestIpv4,None),(LanSubmit::LeaseExpired,None)]{
            assert_eq!(failed_item(2,r),LanBatchOutcome{accepted_prefix:2,uncertain_index:u,error:Some(r)});
        }
    }
    #[test]fn standard_discovery_request(){
        let mac=[2,1,2,3,4,5];let x=[1,2,3,4];
        let d=dhcp_frame(mac,x,None);assert_eq!(d.len(),342);assert_eq!(sum(&d[14..34]),0);
        assert_eq!(&d[42+4..42+8],&x);assert_eq!(&d[42+240..42+243],&[53,1,1]);
        let o=Dhcp{addr:[192,168,1,2],server:Some([192,168,1,1]),..Dhcp::default()};
        let r=dhcp_frame(mac,x,Some(o));assert_eq!(&r[42+240..42+243],&[53,1,3]);
        assert_eq!(&r[42+252..42+258],&[50,4,192,168,1,2]);
    }
    #[test]fn lease_and_arp_boundaries(){
        let mut l=Lease{address:[192,168,1,2],gateway:[192,168,1,1],mask:[255,255,255,0],server:[192,168,1,1],seconds:300};
        assert!(valid_lease(l));l.mask=[255,255,0,255];assert!(!valid_lease(l));l.mask=[255,255,255,0];
        let a=[2,0,0,0,0,1];let b=[2,0,0,0,0,2];
        let req=arp_packet(a,l.gateway,BROADCAST,[0;6],l.address,1);
        let f=EthernetFrame::parse(&req,1500).unwrap();let resp=arp_answer(f,b,l).unwrap();
        assert_eq!(&resp[..6],&a);assert_eq!(&resp[22..28],&b);assert_eq!(&resp[28..32],&l.address);assert_eq!(u16at(&resp,20),2);
    }
}
