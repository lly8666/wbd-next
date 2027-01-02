#![cfg(all(any(all(target_os="linux",target_env="gnu"),target_os="android"),any(target_arch="x86_64",target_arch="aarch64")))]
use std::{os::fd::{OwnedFd,FromRawFd},time::{Instant,Duration}};
use wbd_platform::{ipv4_tcp::{self,Ipv4Tuple,Presentation,PacketPersona,SackRange32},
    rx_ipv4_tcp::TrustedRx,linux_virtual_tap::{OwnedVirtualTap,Ready},
    virtual_lan::{VirtualLan,LanSubmit},linux_raw_carrier::RawReadyEntry,
    virtual_scatter_adapter::{self,FrozenItem,AdapterReceive,VirtualRxStatus}};
use wbd_types::{BufferKey,LaneKey,RecordPn,SeqOffset,TunnelKey};
use wbd_types::buffer_contract::{BufferOrigin,FrozenMetadata,FrozenRecordHandle};
const GUEST:[u8;4]=[192,0,2,2];const GW:[u8;4]=[192,0,2,1];
const MAC:[u8;6]=[2,0x34,0x33,0,0,2];
#[derive(Clone)]
struct Record{wire:Vec<u8>,seq:u64,pn:u64}
impl FrozenRecordHandle for Record{
    fn origin(&self)->BufferOrigin{BufferOrigin{owner_arena:1,key:BufferKey{slot:2,generation:1}}}
    fn metadata(&self)->FrozenMetadata{FrozenMetadata{lane:LaneKey{tunnel:TunnelKey{slot:3,generation:1},slot:4,generation:1},
        seq:SeqOffset(self.seq),pn:RecordPn(self.pn),carrier_snapshot:1}}
    fn bytes(&self)->&[u8]{&self.wire}
}
fn record(size:usize,seq:u64,pn:u64)->Record{Record{wire:(0..size).map(|i|((i+pn as usize)&255) as u8).collect(),seq,pn}}
fn tuple(out:bool)->Ipv4Tuple<'static>{
    if out{Ipv4Tuple{src_ip:&GUEST,dst_ip:&GW,src_port:34331,dst_port:34332}}
    else{Ipv4Tuple{src_ip:&GW,dst_ip:&GUEST,src_port:34332,dst_port:34331}}
}
fn present(n:u16)->Presentation{Presentation{ack32:77,advertised_window:4096,ip_id:n,persona:PacketPersona::Legacy}}
fn frame(dst:[u8;6],src:[u8;6],ip:&[u8])->Vec<u8>{let mut v=Vec::with_capacity(14+ip.len());v.extend(dst);v.extend(src);v.extend([0x08,0]);v.extend(ip);v}
fn hex(x:&[u8])->String{x.iter().map(|b|format!("{b:02x}")).collect()}
#[test]
#[ignore="only root-owned isolated test namespace fixture supplies fd"]
fn h3433_virtual_scatter_actor(){
    let status=std::fs::read_to_string("/proc/self/status").unwrap();
    assert!(status.lines().any(|x|x.starts_with("Uid:")&&x.split_whitespace().skip(1).all(|v|v=="65534")));
    for k in ["CapEff:","CapPrm:","CapBnd:"]{assert!(status.lines().any(|x|x.starts_with(k)&&x.split_whitespace().nth(1)==Some("0000000000000000")));}
    println!("ACTOR_UID=65534 CAPS=0");
    let raw=std::env::var("H3433_FD").unwrap().parse::<i32>().unwrap();
    let fd=unsafe{OwnedFd::from_raw_fd(raw)};
    let tap=OwnedVirtualTap::attach(fd,"h3433tap",1500).unwrap();
    assert_eq!(tap.interface_flags()&0x1003,0x1002);
    let lan=VirtualLan::establish(tap,MAC,[1,2,3,4]).unwrap();
    assert_eq!(lan.lease().address,GUEST);assert_eq!(lan.lease().gateway,GW);
    let gm=lan.gateway_mac();
    let (cold,tx)=lan.split();let steady=cold.into_steady();
    let mut binding=match steady.bind_virtual(tx,None){
        Ok(b)=>b,Err((rx,tx,error))=>{assert!(rx.stop_with(tx).is_ok());panic!("actual LINK readback failed: {error:?}")}
    };
    let late_template=wbd_platform::virtual_lan::LateAckTemplate{src:GUEST,dst:GW,src_port:34331,dst_port:34332,seq32:9000,ack32:9100};
    let mut late=binding.create_late_guard(late_template).unwrap();assert!(binding.late_guard_issued());
    let (mut rx,mut tx,proof)=binding.into_parts();
    assert_eq!(proof.tap().local().mtu(),2000);assert!(proof.tap().local().ifindex()>0);
    assert_eq!(proof.tap().effective_local_mtu(),1500);assert_eq!(proof.tap().carrier_id(),tx.carrier_id());
    assert!(tx.verify_same_link(proof).is_ok());

    assert_eq!(tx.create_late_guard(proof,late_template).err(),Some(wbd_platform::virtual_lan::LateAckError::AlreadyIssued));
    assert_eq!(proof.lease().address,GUEST);assert_eq!(proof.local_upstream_ceiling(),None);
    assert!(proof.allows_destination(GW));assert!(!proof.allows_destination([192,0,2,3]));
    println!("H3441_ACTUAL_BOUND_TAP name=h3433tap ifindex={} mtu={} effective={} scope={} upstream=UNKNOWN",
        proof.tap().local().ifindex(),proof.tap().local().mtu(),proof.tap().effective_local_mtu(),proof.tap().carrier_id());
    let records=[record(7,0xffff_fffe,99),record(1600,100,100),record(511,200,101)];
    let presentations=[present(11),present(12),present(13)];
    let ts=[1,1,8,10,0,0,0,1,0,0,0,2];
    let item0=FrozenItem{tuple:tuple(true),presentation:present(11),record:&records[0],authenticated_options:None,mtu:1500};
    let item2=FrozenItem{tuple:tuple(true),presentation:present(13),record:&records[2],authenticated_options:Some(&ts),mtu:1500};
    let mut contiguous=[0u8;2000];let mut scratch=[0u8;80];
    for item in [&item0,&item2]{
        let b=ipv4_tcp::build(item.tuple,item.presentation,item.record,item.authenticated_options,item.mtu,&mut contiguous).unwrap();
        println!("EXPECT_OUT {}",hex(&frame(gm,MAC,b)));
    }
    let o=virtual_scatter_adapter::send_original_ready(&mut tx,&records,tuple(true),&presentations,None,1500,&mut scratch);
    assert_eq!(o.outcome.accepted_prefix,1);assert_eq!(o.outcome.uncertain_index,None);
    assert_eq!(o.signal,wbd_platform::linux_batch::KernelSendSignal::MtuExceeded);
    assert_eq!(o.outcome.error,Some(wbd_platform::TxError::IoFailed));
    println!("REAL_PREFIX 1 NO_UNCERTAIN MTU_PRECHECK");
    assert_eq!(virtual_scatter_adapter::send_frozen(&mut tx,&item2,&mut scratch),Ok(()));
    assert_eq!(records[0].metadata().pn,RecordPn(99));assert_eq!(records[2].metadata().pn,RecordPn(101));

    let incoming=record(37,12345,102);let large=record(1600,567,103);
    let b=ipv4_tcp::build(tuple(false),present(14),&large,None,2000,&mut contiguous).unwrap();
    println!("IN_FRAME {}",hex(&frame(MAC,gm,b)));
    let b=ipv4_tcp::build(tuple(false),present(15),&incoming,None,1500,&mut contiguous).unwrap();
    println!("IN_FRAME {}",hex(&frame(MAC,gm,b)));
    let mut bad=b.to_vec();let last=bad.len()-1;bad[last]^=1;
    let a=ipv4_tcp::build_presentation_ack(tuple(false),55,333,16,PacketPersona::Legacy,1500,&mut contiguous).unwrap();
    println!("IN_FRAME {}",hex(&frame(MAC,gm,a)));
    let mut bad_ack=a.to_vec();bad_ack[36]^=1;
    let sack=SackRange32{start:200,end:220};
    let a=ipv4_tcp::build_presentation_ack_sack(tuple(false),55,333,17,PacketPersona::Legacy,1500,&[sack],&mut contiguous).unwrap();
    println!("IN_FRAME {}",hex(&frame(MAC,gm,a)));println!("IN_FRAME {}",hex(&frame(MAC,gm,a)));
    println!("IN_FRAME {}",hex(&frame(MAC,gm,&bad)));
    println!("IN_FRAME {}",hex(&frame(MAC,gm,&bad_ack)));
    let slot_data=ipv4_tcp::build(tuple(false),present(19),&incoming,None,1500,&mut contiguous).unwrap();
    println!("IN_SLOT_FRAME {}",hex(&frame(MAC,gm,slot_data)));
    let slot_ack=ipv4_tcp::build_presentation_ack(tuple(false),55,333,20,PacketPersona::Legacy,1500,&mut contiguous).unwrap();
    println!("IN_SLOT_FRAME {}",hex(&frame(MAC,gm,slot_ack)));
    println!("ACTOR_RX_READY");
    let mut buf=vec![0;rx.rx_capacity()];let mut idx=0;let deadline=Instant::now()+Duration::from_secs(10);
    let trusted=TrustedRx{tuple:tuple(false),persona:PacketPersona::Legacy,mtu:1500,authenticated_options:None};
    let mut sacks=[SackRange32{start:0,end:0};4];sacks[0]=sack;
    while idx<7&&Instant::now()<deadline{
        match rx.wait_read(300){
            Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}=>{},
            Ready::Timeout|Ready::Interrupted=>continue,
            x=>panic!("poll {x:?}"),
        }
        let ptr=buf.as_ptr();
        match virtual_scatter_adapter::receive_ready(&mut rx,&mut buf,trusted,idx!=4){
            AdapterReceive::Filtered|AdapterReceive::WouldBlock|AdapterReceive::Interrupted=>continue,
            AdapterReceive::ArpControl(a)=>{assert_eq!(tx.send_arp_control(a),LanSubmit::Copied);continue},
            AdapterReceive::Malformed if idx==0=>{println!("RX_OVERSIZE_REJECTED");},
            AdapterReceive::Ready{entry,ciphertext}=>{
                match idx{
                    1=>{assert_eq!(entry,RawReadyEntry::Unauthenticated{cipher_len:37,seq32:12345,ack32:77});
                        let c=ciphertext.unwrap();assert_eq!(c,incoming.bytes());assert_eq!(c.as_ptr(),ptr.wrapping_add(54));println!("RX_ORIGINAL_DATA_CURSOR");}
                    2=>{assert_eq!(entry,RawReadyEntry::PureAck{ack32:333});assert!(ciphertext.is_none());println!("RX_PURE_ACK");}
                    3=>{assert_eq!(entry,RawReadyEntry::PureAckSack{ack32:333,sacks,count:1});assert!(ciphertext.is_none());println!("RX_ORIGINAL_SACK");}
                    4|6=>{assert_eq!(entry,RawReadyEntry::Rejected);assert!(ciphertext.is_none());println!("RX_REJECTED_{}",idx);}
                    5=>{assert_eq!(entry,RawReadyEntry::Unauthenticated{cipher_len:37,seq32:12345,ack32:77});
                        let c=ciphertext.unwrap();assert_eq!(c,&bad[40..]);assert_ne!(c,incoming.bytes());println!("RX_CORRUPT_DATA_STILL_UNAUTHENTICATED_ORIGINAL_FAST");}
                    _=>panic!("unexpected entry {entry:?} at {idx}"),
                }
            },
            r=>panic!("unexpected {r:?} at {idx}"),
        }
        idx+=1;
    }

    assert_eq!(idx,7);
    // Virtual M4 ready-slot producer: real data, pure ACK, gateway ARP.
    // The first two consume existing caller slots; control reply is fixed,
    // direct and does not occupy M1 or alter DATA prefix accounting.
    let mut slots_storage=[[0u8;2048];3];let end=Instant::now()+Duration::from_secs(4);
    let mut slot_count=0;let mut arp_done=0;let mut frame_count=0;
    while Instant::now()<end&&(slot_count<2||arp_done<1){
        if !matches!(rx.wait_read(300),Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}){continue}
        let mut slots:[&mut[u8];3]=slots_storage.each_mut().map(|s|&mut s[..]);
        let out=virtual_scatter_adapter::receive_original_slots(&mut rx,&mut slots,trusted,true);
        assert!(out.read_attempts<=3&&out.control_failed==0);assert!(matches!(out.status,VirtualRxStatus::AtCap|VirtualRxStatus::WouldBlock|VirtualRxStatus::Interrupted));
        for i in 0..out.observed{
            match slot_count{
                0=>{assert_eq!(out.entry(i),Some(RawReadyEntry::Unauthenticated{cipher_len:37,seq32:12345,ack32:77}));assert_eq!(&slots[i][..37],incoming.bytes());}
                1=>assert_eq!(out.entry(i),Some(RawReadyEntry::PureAck{ack32:333})),
                _=>panic!("extra M1 slot"),
            }
            slot_count+=1;
        }
        arp_done+=out.control_copied;frame_count+=out.frames_consumed;
    }
    assert_eq!(slot_count,2);assert_eq!(arp_done,1);assert!(frame_count>=3);
    println!("H3441_DIRECT_RX_ARP_COPIED");
    println!("H3441_M1_PREFIX_SLOTS 2 CONTROL_NOT_SLOT 1 ACTUAL_FRAMES {}",frame_count);
    // Fixture-only two-way synchronization. No such barrier or timestamps
    // exist in the product carrier. Each role issues its independent actual
    // submission calls; root peer compares every original full frame.
    const N:usize=32;
    let mut records=Vec::new();
    for i in 0..N{
        let r=record(101+i,100000+i as u64*200,1000+i as u64);
        let pres=present(300+i as u16);
        let out=ipv4_tcp::build(tuple(true),pres,&r,None,1500,&mut contiguous).unwrap();
        println!("EXPECT_CONCURRENT_DATA {}",hex(&frame(gm,MAC,out)));
        records.push(r);
        let ss=[SackRange32{start:900+i as u32,end:950+i as u32}];
        let sacks=if i%2==0{&ss[..0]}else{&ss[..]};
        let a=ipv4_tcp::build_presentation_ack_sack(tuple(true),500+i as u32,700+i as u32,43,
            PacketPersona::Legacy,1500,sacks,&mut contiguous).unwrap();
        println!("EXPECT_CONCURRENT_CONTROL {}",hex(&frame(gm,MAC,a)));
    }
    let barrier=std::sync::Arc::new(std::sync::Barrier::new(2));
    let other=barrier.clone();
    let worker=std::thread::spawn(move||{
        let mut times=Vec::with_capacity(N);let mut control_ok=0;
        for i in 0..N{
            let ss=[SackRange32{start:900+i as u32,end:950+i as u32}];
            let sacks=if i%2==0{&ss[..0]}else{&ss[..]};
            other.wait();
            let start=Instant::now();
            let n=rx.submit_pure_ack(tuple(true),500+i as u32,700+i as u32,sacks,1500);
            let end=Instant::now();
            if n==Ok(if i%2==0{40}else{52}){control_ok+=1}else{eprintln!("CONTROL_FIXTURE_ERROR {n:?}");}
            times.push((start,end));
        }
        (rx,times,control_ok)
    });
    let mut tx_times=Vec::with_capacity(N);let mut data_ok=0;
    for (i,r) in records.iter().enumerate(){
        let item=FrozenItem{tuple:tuple(true),presentation:present(300+i as u16),record:r,authenticated_options:None,mtu:1500};
        barrier.wait();
        let start=Instant::now();
        let copied=virtual_scatter_adapter::send_frozen(&mut tx,&item,&mut scratch);
        if copied==Ok(()){data_ok+=1}else{eprintln!("DATA_FIXTURE_ERROR {copied:?}");}
        tx_times.push((start,Instant::now()));
    }
    let (mut rx,rx_times,control_ok)=worker.join().unwrap();
    assert_eq!(data_ok,N);assert_eq!(control_ok,N);
    let overlaps=tx_times.iter().zip(rx_times.iter()).filter(|((a,b),(x,y))|*a<*y&&*x<*b).count();
    assert!(overlaps>0,"no actual submission call intervals overlapped");
    println!("H3441_CONCURRENT_SUBMIT_CALL_OVERLAPS {} DATA {} CONTROL {}",overlaps,N,N);
    // Sole read authority returned from worker; wait for peer's independent
    // capture confirmation before allowing descriptor Stop.
    let end=Instant::now()+Duration::from_secs(5);
    let mut confirmed=false;
    while Instant::now()<end{
        if !matches!(rx.wait_read(250),Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}){continue}
        match rx.receive(&mut buf){
            wbd_platform::virtual_lan::AuthorityReceive::Datagram(ip) if ip.len()>=28&&ip[9]==17&&&ip[28..]==b"H3441-ROOT-EXACT"=>{confirmed=true;break},
            wbd_platform::virtual_lan::AuthorityReceive::Filtered|wbd_platform::virtual_lan::AuthorityReceive::WouldBlock=>{},
            x=>panic!("capture confirmation fixture {x:?}"),
        }
    }
    assert!(confirmed);println!("H3441_INDEPENDENT_PEER_CONFIRMED");
    // Local standard pure-ACK test bytes only; actual original Go timer
    // and marshaler were measured separately by H3437B. These fixture
    // packets exercise the narrow cap and exact full-frame receipt.
    let mut late_buf=[0u8;80];
    for i in 0..6{
        let n=ipv4_tcp::build_presentation_ack(tuple(true),late_template.seq32,late_template.ack32,900+i,
            PacketPersona::Legacy,1500,&mut late_buf).unwrap().len();
        // Fixture-specific detached window zero rather than existing
        // steady pure ACK builder's 65535; recalc standard checksum.
        late_buf[34..36].fill(0);late_buf[36..38].fill(0);
        let mut sum=ipv4_tcp::sum_words(&late_buf[12..20])+6+(n-20) as u64+ipv4_tcp::sum_words(&late_buf[20..n]);
        while sum>>16!=0{sum=(sum&65535)+(sum>>16);}
        late_buf[36..38].copy_from_slice((!(sum as u16)).to_be_bytes().as_slice());
        println!("EXPECT_LATE_FIXED {}",hex(&frame(gm,MAC,&late_buf[..n])));
        assert_eq!(late.submit(&late_buf[..n]),Ok(40));
    }
    assert_eq!(late.remaining(),0);
    assert_eq!(late.submit(&late_buf[..40]),Err(wbd_platform::virtual_lan::LateAckError::Exhausted));
    println!("H3441_LATE_FIXED_SIX_COPIED_SEVENTH_REJECTED");
    let end=Instant::now()+Duration::from_secs(5);let mut late_confirmed=false;
    while Instant::now()<end{
        if !matches!(rx.wait_read(250),Ready::Events{readable:true,error:false,hangup:false,invalid:false,..}){continue}
        match rx.receive(&mut buf){
            wbd_platform::virtual_lan::AuthorityReceive::Datagram(ip) if ip.len()>=28&&ip[9]==17&&&ip[28..]==b"H3441-LATE-EXACT"=>{late_confirmed=true;break},
            wbd_platform::virtual_lan::AuthorityReceive::Filtered|wbd_platform::virtual_lan::AuthorityReceive::WouldBlock=>{},
            x=>panic!("late guard capture confirmation fixture {x:?}"),
        }
    }
    assert!(late_confirmed);
    assert_eq!(tx.verify_same_link(proof),Err(wbd_platform::virtual_lan::BindingError::Readback(wbd_platform::linux_virtual_tap::LinkObserveError::Changed)));
    println!("H3441_ACTUAL_TAP_MTU_CHANGE_INVALIDATES_PROOF");
    let (rx,tx)=match rx.stop_with(tx){Err(pair)=>pair,Ok(())=>panic!("false close with outstanding late control cap")};
    println!("H3441_STOP_FENCED_WHILE_LATE_CAP_HELD");
    // In actual product this point follows Go context cancel/done and
    // same-DSO registry revoke fence. Fixture is already synchronous.
    late.revoke();
    assert!(rx.stop_with(tx).is_ok());println!("ACTOR_STOP_CLOSED");

}

#[test]
#[ignore="only root-owned isolated test namespace fixture supplies fd"]
fn h3441_cancel_dora_actor(){
    use std::sync::{Arc,atomic::{AtomicBool,Ordering}};
    let status=std::fs::read_to_string("/proc/self/status").unwrap();
    assert!(status.lines().any(|x|x.starts_with("Uid:")&&x.split_whitespace().skip(1).all(|v|v=="65534")));
    for k in ["CapEff:","CapPrm:","CapBnd:"]{assert!(status.lines().any(|x|x.starts_with(k)&&x.split_whitespace().nth(1)==Some("0000000000000000")));}
    let raw=std::env::var("H3433_FD").unwrap().parse::<i32>().unwrap();
    let tap=OwnedVirtualTap::attach(unsafe{OwnedFd::from_raw_fd(raw)},"h3433tap",1500).unwrap();
    let cancel=Arc::new(AtomicBool::new(false));let c=Arc::clone(&cancel);
    let signal=std::thread::spawn(move||{
        std::thread::sleep(Duration::from_millis(100));c.store(true,Ordering::Release);
    });
    let start=Instant::now();
    let result=VirtualLan::establish_with_cancel(tap,MAC,[4,3,2,1],&cancel);
    signal.join().unwrap();
    assert!(matches!(result,Err(wbd_platform::virtual_lan::SetupError::Cancelled)));
    let elapsed=start.elapsed().as_millis();assert!(elapsed<2000);
    println!("H3441_DORA_CANCELLED_UID65534_CAPS0_FD_DROPPED elapsed_ms={elapsed}");
}
