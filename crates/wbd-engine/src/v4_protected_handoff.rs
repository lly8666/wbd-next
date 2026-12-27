//! M0 normal-build private Go V4 Prepare control contract.
//! This is the future *production* owner-preparation function exercised by
//! the existing native Go credential-checked bridge. It is crate-private:
//! no public C caller may submit a self-consistent 248-byte bundle to install
//! an authenticated owner. Neither this versioned command nor cold248 proves
//! TLS authentication. Source trust MUST come from the same-process private
//! credential-checked Go EstablishServerV4 callback.
//! Actual normal product installer/capability remains disabled.
#![forbid(unsafe_code)]

use crate::cold_v4::{ExpectedRustOwner,UntrustedColdV4};
use crate::v4_owner_crypto::ProtectedScopedOwner;
use wbd_types::{LaneKey,TunnelKey};

pub(crate) const HANDOFF_V1_LEN:usize=32;
pub(crate) const HANDOFF_V6_LEN:usize=56;
pub(crate) fn handoff_len_valid(len:usize)->bool{
    matches!(len,HANDOFF_V1_LEN|HANDOFF_V6_LEN)
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct GoFlow {
    pub(crate) client_ip:[u8;4],
    pub(crate) server_ip:[u8;4],
    pub(crate) client_ip6:[u8;16],
    pub(crate) server_ip6:[u8;16],
    pub(crate) client_port:u16,
    pub(crate) server_port:u16,
}

impl GoFlow {
    pub(crate) fn is_ipv6(&self)->bool{self.client_ip6!=[0;16]}
    pub(crate) fn ipv4_tuple(&self,from_server:bool)->wbd_platform::ipv4_tcp::Ipv4Tuple<'_>{
        use wbd_platform::ipv4_tcp::Ipv4Tuple;
        if from_server{Ipv4Tuple{src_ip:&self.server_ip,dst_ip:&self.client_ip,
            src_port:self.server_port,dst_port:self.client_port}}
        else{Ipv4Tuple{src_ip:&self.client_ip,dst_ip:&self.server_ip,
            src_port:self.client_port,dst_port:self.server_port}}
    }
    pub(crate) fn ipv6_tuple(&self,from_server:bool)->wbd_platform::ipv6_tcp::Ipv6Tuple<'_>{
        use wbd_platform::ipv6_tcp::Ipv6Tuple;
        if from_server{Ipv6Tuple{src_ip:&self.server_ip6,dst_ip:&self.client_ip6,
            src_port:self.server_port,dst_port:self.client_port}}
        else{Ipv6Tuple{src_ip:&self.client_ip6,dst_ip:&self.server_ip6,
            src_port:self.client_port,dst_port:self.server_port}}
    }
    pub(crate) fn destination(&self,from_server:bool)->std::net::IpAddr{
        if self.is_ipv6(){(*self.ipv6_tuple(from_server).dst_ip).into()}
        else if from_server{self.client_ip.into()}else{self.server_ip.into()}
    }
    pub(crate) fn source(&self,from_server:bool)->std::net::IpAddr{
        self.destination(!from_server)
    }
    pub(crate) fn overhead(&self)->usize{if self.is_ipv6(){60}else{40}}
}

// Both Linux owner families select the authorized address pair once per
// attach/batch. The raw driver, XSK ring, generation and loan fences are shared.
#[cfg(all(any(target_os="linux",target_os="android"),any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl",target_os="android")))]
mod native_linux {
    use super::GoFlow;
    use wbd_platform::linux_raw_carrier::{ScopedRawIpv4Rx,ScopedRawIpv4Tx,RawTxError};
    use wbd_platform::linux_route_events::{RouteEvents,RouteEventSnapshot};
    use wbd_platform::ipv4_tcp::{Presentation,SackRange32};
    use wbd_types::buffer_contract::FrozenRecordHandle;
    #[cfg(any(target_os="android",test))]
    fn h3305_android_raw_sndbuf_request(on:bool,before:i32)->Option<i32>{
        (on&&before>0&&before<2_097_152).then_some(1_048_576)
    }
    #[cfg(test)]
    #[test]
    fn h3305_android_raw_sndbuf_cold_scope_no_unknown_or_large_shrink(){
        assert_eq!(h3305_android_raw_sndbuf_request(false,229376),None);
        assert_eq!(h3305_android_raw_sndbuf_request(true,-1),None);
        assert_eq!(h3305_android_raw_sndbuf_request(true,0),None);
        assert_eq!(h3305_android_raw_sndbuf_request(true,229376),Some(1_048_576));
        assert_eq!(h3305_android_raw_sndbuf_request(true,2_097_151),Some(1_048_576));
        assert_eq!(h3305_android_raw_sndbuf_request(true,2_097_152),None);
        assert_eq!(h3305_android_raw_sndbuf_request(true,4_194_304),None);
    }
    impl GoFlow {
        pub(crate) fn route_event(&self,events:&RouteEvents)->RouteEventSnapshot{
            if self.is_ipv6(){events.snapshot_ipv6()}else{events.snapshot()}
        }
        pub(crate) fn open_rx(&self,ifname:&str,index:u32,generation:u32,server:bool)
            ->Result<ScopedRawIpv4Rx,RawTxError>{
            if self.is_ipv6(){ScopedRawIpv4Rx::open_exact_ipv6_tuple(
                ifname,index,generation,self.ipv6_tuple(!server))}
            else{ScopedRawIpv4Rx::open_exact_tuple(
                ifname,index,generation,self.ipv4_tuple(!server))}
        }
        pub(crate) fn open_tx(&self,ifname:&str,index:u32,generation:u32,server:bool)
            ->Result<ScopedRawIpv4Tx,RawTxError>{
            self.open_tx_with_reason(ifname,index,generation,server,"initial")
        }
        /// Common unpublished TX socket path, Normal and Game, IPv4 and IPv6.
        /// The optional cold Android buffer change does not enable RAW credit,
        /// make a send receipt or change global socket/kernel configuration.
        pub(crate) fn open_tx_with_reason(&self,ifname:&str,index:u32,generation:u32,server:bool,_reason:&str)
            ->Result<ScopedRawIpv4Tx,RawTxError>{
            #[cfg(target_os="android")]
            {
                let open=||{
                    if self.is_ipv6(){
                        let t=self.ipv6_tuple(server);
                        ScopedRawIpv4Tx::open_android_raw_ipv6(
                            ifname,index,generation,(*t.src_ip).into(),(*t.dst_ip).into())
                    }else{
                        // Android does not presume a device exposes Linux XSK.
                        ScopedRawIpv4Tx::open(ifname,index,generation)
                    }
                };
                let mut raw=open()?;
                let mode=std::env::var_os("WBD_H3305_RAW_SNDBUF").and_then(|s|match s.to_str(){
                    Some("0")=>Some(false),Some("1")=>Some(true),_=>None
                });
                let Some(on)=mode.filter(|_|!server&&!raw.uses_l4()) else{return Ok(raw)};
                let before=raw.diagnostic_tx_socket().ok().map_or(-1,|s|s.sndbuf_effective_bytes);
                let request=h3305_android_raw_sndbuf_request(on,before);
                let (mut after,mut apply_ok,mut result)=if let Some(requested)=request{
                    match raw.configure_cold_tx_sndbuf(requested){
                        Ok(s)=>(s.sndbuf_effective_bytes,true,"adjusted"),
                        Err(_)=>(raw.diagnostic_tx_socket().ok().map_or(-1,|s|s.sndbuf_effective_bytes),
                            false,"set_or_readback_failed")
                    }
                }else if !on{
                    (before,before>0,"disabled")
                }else if before>=2_097_152{
                    (before,true,"already_large")
                }else{
                    (before,false,"unknown_before")
                };
                let adjusted=after;
                if request.is_some()&&after>0&&after<before{
                    // Kernel caps can make setsockopt reduce a larger default.
                    // Discard only this unpublished FD; don't try to set an
                    // effective readback (Linux doubles requested SO_SNDBUF).
                    let discarded_fd=raw.tx_readiness_fd();
                    drop(raw);
                    raw=match open(){
                        Ok(fd)=>fd,
                        Err(e)=>{
                            eprintln!("H3305_RAW_SNDBUF_COLD generation={} role=client fd={} reason={} enabled=1 requested=1048576 before_effective={} after_effective=-1 apply_ok=0 family={} port={} attempted=1 adjusted_effective={} result=clamped_shrink_fallback_open_failed",
                                generation,discarded_fd,_reason,before,if self.is_ipv6(){6}else{4},self.client_port,adjusted);
                            return Err(e)
                        }
                    };
                    after=raw.diagnostic_tx_socket().ok().map_or(-1,|s|s.sndbuf_effective_bytes);
                    apply_ok=false;result="clamped_shrink_fallback";
                }else if request.is_some()&&apply_ok&&after==before{
                    result="no_real_grow";
                }
                eprintln!("H3305_RAW_SNDBUF_COLD generation={} role=client fd={} reason={} enabled={} requested={} before_effective={} after_effective={} apply_ok={} family={} port={} attempted={} adjusted_effective={} result={}",
                    generation,raw.tx_readiness_fd(),_reason,u8::from(on),if on{1_048_576}else{0},before,after,
                    u8::from(apply_ok&&after>0),if self.is_ipv6(){6}else{4},self.client_port,
                    u8::from(request.is_some()),adjusted,result);
                return Ok(raw)
            }
            #[cfg(not(target_os="android"))]
            if self.is_ipv6(){
                let t=self.ipv6_tuple(server);
                ScopedRawIpv4Tx::open_l4_ipv6(ifname,index,generation,(*t.src_ip).into(),(*t.dst_ip).into())
            }else if std::env::var_os("WBD_M0_QOS_FIXTURE_RAW").as_deref()==Some(std::ffi::OsStr::new("1")){
                // Explicit IPv4 fixture control. Product and IPv6 remain L4.
                ScopedRawIpv4Tx::open(ifname,index,generation)
            }else{
                let (local,remote)=if server{(self.server_ip,self.client_ip)}else{(self.client_ip,self.server_ip)};
                ScopedRawIpv4Tx::open_l4(ifname,index,generation,local.into(),remote.into())
            }
        }
        pub(crate) fn tx_matches(&self,tx:&ScopedRawIpv4Tx,server:bool)->bool{
            if self.is_ipv6(){
                let t=self.ipv6_tuple(server);
                tx.ipv6_route_matches((*t.src_ip).into(),(*t.dst_ip).into())
            }else if !tx.uses_l4(){tx.uses_raw_ipv4()}
            else{
                let (local,remote)=if server{(self.server_ip,self.client_ip)}else{(self.client_ip,self.server_ip)};
                tx.l4_route_matches(local.into(),remote.into())
            }
        }
        pub(crate) fn send_one<H:FrozenRecordHandle>(&self,tx:&ScopedRawIpv4Tx,generation:u32,
            server:bool,record:&H,p:Presentation,game:bool)->bool{
            if self.is_ipv6(){
                tx.send_kernel_multimsg_ipv6(generation,std::slice::from_ref(record),
                    self.ipv6_tuple(server),std::slice::from_ref(&p)).outcome.accepted_prefix==1
            }else{
                let tuple=self.ipv4_tuple(server);
                let sent=if game{tx.send_game_one(generation,record,tuple,p)}
                    else{tx.send_one(generation,record,tuple,p)};
                sent.is_ok_and(|n|n==self.overhead()+record.bytes().len())
            }
        }
        pub(crate) fn send_ack(&self,tx:&ScopedRawIpv4Tx,generation:u32,server:bool,
            seq:u32,ack:u32,sacks:&[SackRange32])->Result<usize,RawTxError>{
            if self.is_ipv6(){tx.send_presentation_ack_sack_ipv6(
                generation,self.ipv6_tuple(server),seq,ack,sacks)}
            else{tx.send_presentation_ack_sack(
                generation,self.ipv4_tuple(server),seq,ack,sacks)}
        }
    }
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) struct PrivateGoV4Handoff {
    pub(crate) flow:GoFlow,
    pub(crate) rx_boundary:u32,
    pub(crate) peer_mss:u16,
    pub(crate) peer_mss_advertised:bool,
    // Exact Go protected transcript 0x0003 or private probe 0x0007.
    // Parsed bytes are NEVER alone authority to enable FEC2 in Rust.
    pub(crate) negotiated_features:u16,
}
impl PrivateGoV4Handoff {
    pub(crate) fn decode(wire:&[u8])->Result<Self,()> {
        if !handoff_len_valid(wire.len()) || &wire[..4]!=b"WBGH" ||
            usize::from(u16::from_be_bytes([wire[6],wire[7]]))!=wire.len(){return Err(())}
        // WBGH is process-private. V3/4 change address width only; no TLS,
        // feature authority, sequence boundary or CID interpretation changes.
        let v6=wire.len()==HANDOFF_V6_LEN;
        let version=u16::from_be_bytes([wire[4],wire[5]]);
        let tail=&wire[wire.len()-16..];
        let negotiated_features=match (v6,version){
            (false,1)|(true,3) if tail[11..].iter().all(|b|*b==0)=>3u16,
            (false,2)|(true,4) if tail[11..]==[0,7,0,0,0]=>7u16,
            _=>return Err(()),
        };
        let mut flow=GoFlow{
            client_ip:[0;4],server_ip:[0;4],client_ip6:[0;16],server_ip6:[0;16],
            client_port:u16::from_be_bytes([tail[0],tail[1]]),
            server_port:u16::from_be_bytes([tail[2],tail[3]]),
        };
        if flow.client_port==0||flow.server_port==0{return Err(())}
        if v6{
            flow.client_ip6.copy_from_slice(&wire[8..24]);
            flow.server_ip6.copy_from_slice(&wire[24..40]);
            for addr in [flow.client_ip6,flow.server_ip6]{
                let ip=std::net::Ipv6Addr::from(addr);
                if ip.is_unspecified()||ip.is_multicast()||ip.to_ipv4_mapped().is_some(){return Err(())}
            }
        }else{
            flow.client_ip.copy_from_slice(&wire[8..12]);
            flow.server_ip.copy_from_slice(&wire[12..16]);
            if [flow.client_ip,flow.server_ip].iter().any(|a|a[0]==0||a[0]>=224){return Err(())}
        }
        let peer_mss=u16::from_be_bytes([tail[8],tail[9]]);
        let peer_mss_advertised=tail[10]==1;
        if tail[10]>1||peer_mss<64||(!peer_mss_advertised && peer_mss!=if v6{1220}else{536}){
            return Err(())
        }
        Ok(Self{flow,
            rx_boundary:u32::from_be_bytes([tail[4],tail[5],tail[6],tail[7]]),
            peer_mss,peer_mss_advertised,negotiated_features,
        })
    }

    /// All original M1 RX/TX and real M3 AEAD/PN owners are constructed
    /// together BEFORE protected reply/Detach. No Active or business delivery
    /// is possible until caller later commits the *actual* Go TX boundary.
    /// Call only through private Go's verified session; command validity
    /// by itself is NOT authorization.
    pub(crate) fn prepare_scoped_owner(
        &self,cold:&UntrustedColdV4,generation:u32,owner_id:u64,
    )->Result<ProtectedScopedOwner,()>{
        self.prepare_scoped_owner_for_side(cold,generation,owner_id,true)
    }
    // Both original-Go TLS sides are cryptographically symmetric after real
    // verified post-reply/Detach. A caller may NEVER substitute server cold
    // into client owner or vice versa; the C entrypoint chooses the role.
    pub(crate) fn prepare_scoped_owner_for_side(
        &self,cold:&UntrustedColdV4,generation:u32,owner_id:u64,server:bool,
    )->Result<ProtectedScopedOwner,()>{
        if generation==0 || cold.identity().server!=server{return Err(())}
        let identity=cold.identity();
        let lane=LaneKey{
            tunnel:TunnelKey{slot:1,generation},
            slot:u32::from(identity.go_lane_id),generation,
        };
        let expected=ExpectedRustOwner{
            lane,owner_generation:generation,
            logical_epoch:identity.logical_epoch,
            tunnel_id:identity.tunnel_id,
            go_lane_id:identity.go_lane_id,server,
        };
        ProtectedScopedOwner::prepare_from_protected_go(
            cold,&expected,owner_id,self.rx_boundary,
            self.peer_mss,self.peer_mss_advertised,self.flow.is_ipv6(),
        ).map_err(|_|())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn valid()->[u8;HANDOFF_V1_LEN]{
        let mut a=[0u8;HANDOFF_V1_LEN];
        a[..4].copy_from_slice(b"WBGH");
        a[4..6].copy_from_slice(&1u16.to_be_bytes());
        a[6..8].copy_from_slice(&(HANDOFF_V1_LEN as u16).to_be_bytes());
        a[8..12].copy_from_slice(&[10,0,0,2]);
        a[12..16].copy_from_slice(&[10,0,1,1]);
        a[16..18].copy_from_slice(&41001u16.to_be_bytes());
        a[18..20].copy_from_slice(&443u16.to_be_bytes());
        a[20..24].copy_from_slice(&u32::MAX.to_be_bytes());
        a[24..26].copy_from_slice(&1360u16.to_be_bytes());
        a[26]=1;a
    }
    #[test]
    fn m0_normal_build_v4_go_private_handoff_version_and_scope(){
        let a=valid();let p=PrivateGoV4Handoff::decode(&a).unwrap();
        assert_eq!(p.flow.client_port,41001);
        assert_eq!(p.flow.server_port,443);
        assert_eq!(p.rx_boundary,u32::MAX);
        assert_eq!(p.negotiated_features,3);
        assert!(PrivateGoV4Handoff::decode(&a[..31]).is_err());
        // Mutate only fields whose zero value REALLY violates grammar.
        // Changing a valid, nonzero port/MTU or an exact RX boundary is not
        // automatically invalid; reject semantics, not arbitrary bytes.
        for index in [0usize,5,7,8,12,26]{
            let mut wrong=a;wrong[index]=0;
            assert!(PrivateGoV4Handoff::decode(&wrong).is_err(),"byte={index}");
        }
        let mut wrong=a;wrong[16..18].fill(0); // zero source port
        assert!(PrivateGoV4Handoff::decode(&wrong).is_err());
        let mut wrong=a;wrong[18..20].fill(0); // zero destination port
        assert!(PrivateGoV4Handoff::decode(&wrong).is_err());
        let mut wrong=a;wrong[24..26].fill(0); // zero original SYN MSS
        assert!(PrivateGoV4Handoff::decode(&wrong).is_err());
        let mut wrong=a;wrong[27]=1; // reserved extension
        assert!(PrivateGoV4Handoff::decode(&wrong).is_err());
        let mut wrong=a;wrong[26]=2;
        assert!(PrivateGoV4Handoff::decode(&wrong).is_err());
        let mut wrong=a;wrong[26]=0;
        assert!(PrivateGoV4Handoff::decode(&wrong).is_err()); // 1360 without MSS advertisement
        let mut fallback=a;fallback[24..26].copy_from_slice(&536u16.to_be_bytes());
        fallback[26]=0;
        assert!(PrivateGoV4Handoff::decode(&fallback).is_ok());
    }
    #[test]
    fn m0_private_v4_real_go_fec2_bit2_handoff_is_metadata_not_permission(){
        let mut a=valid();
        a[4..6].copy_from_slice(&2u16.to_be_bytes());
        a[27..29].copy_from_slice(&7u16.to_be_bytes());
        let parsed=PrivateGoV4Handoff::decode(&a).unwrap();
        assert_eq!(parsed.negotiated_features,7);
        assert_eq!(parsed.flow.client_port,41001);
        assert_eq!(parsed.rx_boundary,u32::MAX);
        for index in [28usize,29,30,31]{
            let mut bad=a;bad[index]^=1;
            assert!(PrivateGoV4Handoff::decode(&bad).is_err(),"byte={index}");
        }
        let mut bad=a;bad[4..6].copy_from_slice(&1u16.to_be_bytes());
        assert!(PrivateGoV4Handoff::decode(&bad).is_err(),"V1 reserved dirty");
        let mut bad=a;bad[27..29].copy_from_slice(&3u16.to_be_bytes());
        assert!(PrivateGoV4Handoff::decode(&bad).is_err(),"V2 no bit2");
        let mut bad=a;bad[27..29].copy_from_slice(&15u16.to_be_bytes());
        assert!(PrivateGoV4Handoff::decode(&bad).is_err(),"V2 unknown bits");
    }
    #[test]
    fn ipv6_handoff_preserves_both_full_addresses_and_verified_feature_boundary(){
        let old=valid();
        let mut a=[0;HANDOFF_V6_LEN];
        a[..8].copy_from_slice(&old[..8]);a[5]=3;a[7]=56;
        a[8..24].copy_from_slice(&[0xfd,9,1,2,3,4,5,6,7,8,9,10,1,2,3,4]);
        a[24..40].copy_from_slice(&[0xfd,8,1,2,3,4,5,6,7,8,9,10,1,2,3,4]);
        a[40..].copy_from_slice(&old[16..]);
        let h=PrivateGoV4Handoff::decode(&a).unwrap();
        assert!(h.flow.is_ipv6());assert_eq!(h.flow.client_ip,[0;4]);
        assert_eq!(&h.flow.ipv6_tuple(false).src_ip[..],&a[8..24]);
        assert_eq!(&h.flow.ipv6_tuple(true).src_ip[..],&a[24..40]);
        assert_eq!((h.flow.client_port,h.rx_boundary,h.negotiated_features),(41001,u32::MAX,3));
        a[5]=4;assert!(PrivateGoV4Handoff::decode(&a).is_err());
        a[52]=7;a[50]=0;a[48..50].copy_from_slice(&1220u16.to_be_bytes());
        assert_eq!(PrivateGoV4Handoff::decode(&a).unwrap().negotiated_features,7);
        for (n,v) in [(5,2),(7,32),(8,255),(24,255),(50,2),(55,1)]{
            let mut bad=a;bad[n]=v;assert!(PrivateGoV4Handoff::decode(&bad).is_err());
        }
        a[48..50].copy_from_slice(&536u16.to_be_bytes());
        assert!(PrivateGoV4Handoff::decode(&a).is_err());
    }
}
