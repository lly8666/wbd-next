use super::*;
use crate::memory::Arena;
use wbd_types::buffer_contract::UniqueSealable;

fn owner(mode:FecMode, bytes:usize)->Fec2Owner {
    Fec2Owner::new(mode,Profile::Strong,ConfigRevision(1),
        Limits{pending_bytes:bytes,pending_jobs:64,max_frame:1536}).unwrap()
}
fn arena(id:u32,count:usize,slab:usize)->Arena {
    Arena::new(id,count,slab,1,10_000_000).unwrap()
}
fn push(owner:&mut Fec2Owner,a:&mut Arena,n:usize,at:u64)->Accepted {
    let mut b=a.allocate().unwrap();
    b.writable()[..n].fill(0x5a);
    owner.push_source(b,0..n,MonoNs(at),|ready| {
        assert_eq!(ready.frame.len(),n);
        assert!(ready.frame.iter().all(|&x|x==0x5a));
        true
    }).unwrap()
}
fn drain(o:&mut Fec2Owner,at:u64) {
    while let Some(job)=o.take_parity(MonoNs(at)).unwrap() {
        let r=job.r;
        o.finish_parity(job,r,true);
    }
}
#[test]
fn r1_fec2_f2_sched_zero_one_sixteen_32_33_first_ready() {
    let mut o=owner(FecMode::Normal,PENDING_BYTES_DEFAULT);
    let mut a=arena(901,64,256);
    assert_eq!(o.on_due(MonoNs(0)).unwrap(),0);
    assert_eq!(o.report().queued_jobs,0);
    let mut seen=Vec::new();
    for i in 0..16 {
        let mut b=a.allocate().unwrap();
        b.writable()[0]=i;
        let outcome=o.push_source(b,0..1,MonoNs(i as u64),|s| {
            seen.push((s.ticket.unwrap().index,s.frame[0]));
            true
        }).unwrap();
        assert_eq!(outcome.ticket.unwrap().block_id,1);
        assert_eq!(outcome.closed_full,i==15);
    }
    assert_eq!(seen,(0..16u8).map(|x|(x,x)).collect::<Vec<_>>());
    assert_eq!(o.report().classes[0].k_hist[16],1);
    let mut job=o.take_parity(MonoNs(16)).unwrap().unwrap();
    assert_eq!((job.k,job.r,job.source_count()),(16,16,16));
    for i in 0..16 {assert_eq!(job.source(i).unwrap(),&[i as u8]);}
    o.finish_parity(job,15,true);
    assert_eq!(o.report().classes[0].r_sent,15);
    assert_eq!(a.report().loaned,0);
    for i in 0..33 {
        let t=100+i as u64;
        let outcome=push(&mut o,&mut a,1,t);
        if i==15||i==31 {assert!(outcome.closed_full);}
    }
    assert_eq!(o.report().classes[0].full,3);
    assert_eq!(o.report().queued_jobs,2);
    drain(&mut o,200);
    o.on_due(MonoNs(6_000_200)).unwrap();
    assert_eq!(o.report().classes[0].k_hist[1],1);
    drain(&mut o,6_000_200);
    o.stop(); a.stop(); assert!(a.quiesced());
}
#[test]
fn r1_fec2_f2_sched_sparse_absolute_deadline_and_profile_revision() {
    let mut o=owner(FecMode::Normal,PENDING_BYTES_DEFAULT);
    let mut a=arena(902,8,256);
    assert_eq!(o.deadline_span_ns(Class::Small),6_000_000);
    let first=push(&mut o,&mut a,1,0).ticket.unwrap();
    assert_eq!(first.deadline,MonoNs(6_000_000));
    o.on_due(MonoNs(5_999_999)).unwrap();
    assert_eq!(o.report().classes[0].closed,0);
    let again=push(&mut o,&mut a,1,5_999_999).ticket.unwrap();
    assert_eq!((again.block_id,again.index,again.deadline),
        (first.block_id,1,first.deadline));
    o.change_policy(FecMode::Normal,Profile::Maximum,ConfigRevision(2),1536,
        MonoNs(5_999_999)).unwrap();
    let j=o.take_parity(MonoNs(5_999_999)).unwrap().unwrap();
    assert_eq!((j.k,j.r,j.revision),(2,2,ConfigRevision(1)));
    o.finish_parity(j,2,true);
    let new=push(&mut o,&mut a,1,6_000_000).ticket.unwrap();
    assert_eq!((new.index,new.revision),(0,ConfigRevision(2)));
    assert_ne!(new.block_id,first.block_id);
    o.on_due(new.deadline).unwrap();
    let j=o.take_parity(new.deadline).unwrap().unwrap();
    assert_eq!((j.k,j.r),(1,2));
    o.finish_parity(j,2,true);
    o.stop();a.stop();assert!(a.quiesced());
}
#[test]
fn r1_fec2_f2_sched_rtt_caps_min_trusted_and_no_update_under_two_seconds() {
    let mut normal=owner(FecMode::Normal,PENDING_BYTES_DEFAULT);
    let mut game=owner(FecMode::Game,PENDING_BYTES_DEFAULT);
    assert!(normal.trusted_rtt(&[None,Some(600_000_000),Some(150_000_000)],MonoNs(0)).unwrap());
    assert!(game.trusted_rtt(&[Some(600_000_000),Some(10_000_000)],MonoNs(0)).unwrap());
    assert_eq!(normal.deadline_span_ns(Class::Small),6_000_000); // no lambda yet
    assert_eq!(game.deadline_span_ns(Class::Small),3_000_000);
    assert!(!game.trusted_rtt(&[Some(600_000_000)],MonoNs(1_999_999_999)).unwrap());
    assert!(game.trusted_rtt(&[Some(600_000_000)],MonoNs(2_000_000_000)).unwrap());
    let mut a=arena(903,8,256);
    let t=push(&mut game,&mut a,1,2_000_000_000).ticket.unwrap();
    assert_eq!(t.deadline,MonoNs(2_003_000_000));
    assert_eq!(game.on_due(MonoNs(2_003_000_000)).unwrap(),1);
    drain(&mut game,2_003_000_000);
    game.stop();a.stop();assert!(a.quiesced());
}
#[test]
fn r1_fec2_f2_sched_partial_30mbps_three_logical_class_rates() {
    // Each class receives *source* 10 Mbps (30Mbps total); never multiply
    // Game source PPS by lane count, and do not count parity as source.
    for mode in [FecMode::Normal,FecMode::Game] {
        let mut o=owner(mode,PENDING_BYTES_DEFAULT);
        o.trusted_rtt(&[Some(150_000_000)],MonoNs(0)).unwrap();
        let mut small=arena(904,64,256);
        let mut medium=arena(905,64,512);
        let mut big=arena(906,64,1536);
        let mut arrivals=Vec::new();
        for (size,step) in [(200usize,160_000u64),(500,400_000),(1200,960_000)] {
            let mut t=0;
            while t<=275_000_000 {
                arrivals.push((t,size));
                t+=step;
            }
        }
        arrivals.sort_unstable();
        for (t,size) in arrivals {
            o.on_due(MonoNs(t)).unwrap();
            drain(&mut o,t);
            let a=if size==200 {&mut small} else if size==500 {&mut medium} else {&mut big};
            push(&mut o,a,size,t);
        }
        let spans=[
            o.deadline_span_ns(Class::Small),
            o.deadline_span_ns(Class::Medium),
            o.deadline_span_ns(Class::Mtu)];
        assert!(spans[0]>=2_000_000 && spans[0]<=4_000_000,"{spans:?}");
        assert!((7_500_000..=10_500_000).contains(&spans[1]),"{spans:?}");
        if mode==FecMode::Normal {
            assert!((19_000_000..=24_000_000).contains(&spans[2]),"{spans:?}");
        } else {
            assert_eq!(spans[2],12_000_000);
        }
        o.on_due(MonoNs(300_000_000)).unwrap();
        drain(&mut o,300_000_000);
        let stats=o.report().classes;
        assert!(stats[2].partial>0 && stats[0].k_hist[16]>0,
            "mixed 30Mbps class split has partial and full: {stats:?}");
        assert!(stats.iter().all(|s|s.accepted>200 && s.closed>0));
        o.stop();
        assert_eq!(small.report().loaned,0);
        assert_eq!(medium.report().loaned,0);
        assert_eq!(big.report().loaned,0);
    }
}
#[test]
fn r1_fec2_f2_mem_expiry_is_independent_of_forming_t_and_stop_preserves_loan() {
    let mut o=owner(FecMode::Game,PENDING_BYTES_DEFAULT);
    let mut a=arena(907,16,256);
    push(&mut o,&mut a,3,0);
    o.on_due(MonoNs(3_000_000)).unwrap();
    let retained=o.take_parity(MonoNs(3_000_000)).unwrap().unwrap();
    assert_eq!(o.report().outstanding_jobs,1);
    assert!(o.report().charged_bytes>0);
    o.stop();
    a.stop();
    assert_eq!(o.report().queued_jobs,0);
    assert_eq!(a.report().loaned,1);
    assert!(!a.quiesced()); // Stop cannot reclaim an external encoder loan
    drop(retained);
    assert_eq!(o.report().outstanding_jobs,0);
    assert!(a.quiesced());
    let mut p=owner(FecMode::Game,PENDING_BYTES_DEFAULT);
    let mut b=arena(908,16,256);
    push(&mut p,&mut b,1,0);
    p.on_due(MonoNs(3_000_000)).unwrap();
    assert_eq!(p.report().queued_jobs,1);
    p.on_due(MonoNs(8_000_001)).unwrap(); // 5ms post CLOSE, NOT T
    assert_eq!(p.report().classes[0].expired_jobs,1);
    assert_eq!(p.report().outstanding_jobs,0);
    p.stop();b.stop();assert!(b.quiesced());
}
#[test]
fn r1_fec2_f2_mem_pressure_source_first_ready_no_out_of_range_index() {
    let mut o=owner(FecMode::Normal,500);
    let mut a=arena(909,16,256);
    let first=push(&mut o,&mut a,1,0);
    assert_eq!(first.ticket.unwrap().index,0);
    assert!(first.fec_retained);
    let second=push(&mut o,&mut a,1,1);
    assert!(second.source_enqueued && !second.fec_retained);
    assert_eq!(second.ticket.unwrap().index,0);
    assert_ne!(first.ticket.unwrap().block_id,second.ticket.unwrap().block_id);
    assert_eq!(o.report().classes[0].k_hist[1],2);
    assert_eq!(o.report().classes[0].unknown_capacity,1);
    drain(&mut o,1);
    o.stop();a.stop();assert!(a.quiesced());
}
#[test]
fn r1_fec2_f2_sched_off_is_immediate_and_uses_no_encoder_timer() {
    let mut o=owner(FecMode::Off,PENDING_BYTES_DEFAULT);
    let mut a=arena(910,8,256);
    for i in 0..4 {
        let accepted=push(&mut o,&mut a,16,i);
        assert_eq!(accepted.ticket,None);
        assert!(!accepted.fec_retained && accepted.source_enqueued);
    }
    assert_eq!(o.next_deadline(),None);
    assert_eq!(o.report().charged_bytes,0);
    assert_eq!(o.report().classes[0].accepted,0);
    o.stop();a.stop();assert!(a.quiesced());
}
#[test]
fn r1_fec2_f2_sched_game_source_single_logical_offer_no_lane_barrier() {
    // The already-accepted Game013 GameTx handles bounded per-lane key queues;
    // FEC2 only offers ONE original logical shard to its callback.
    let mut o=owner(FecMode::Game,PENDING_BYTES_DEFAULT);
    let mut a=arena(911,8,256);
    let mut shared_calls=0;
    let mut b=a.allocate().unwrap();
    b.writable()[..32].fill(7);
    let out=o.push_source(b,0..32,MonoNs(0),|view| {
        shared_calls+=1;
        assert_eq!(view.ticket.unwrap().index,0);
        assert_eq!(view.frame,&[7u8;32]);
        // Real per-lane AEAD and transport are delegated; no shared key,
        // nonce or ciphertext, and a blocked lane cannot gate this callback.
        true
    }).unwrap();
    assert_eq!(shared_calls,1);
    assert!(out.source_enqueued);
    o.on_due(MonoNs(3_000_000)).unwrap();
    drain(&mut o,3_000_000);
    o.stop();a.stop();assert!(a.quiesced());
}
#[test]
fn r1_fec2_f2_sched_profile_k1_to16_all_seven_and_unknown_completion() {
    let ps=[
        (Profile::Light,2),(Profile::Mild,4),(Profile::Medium,6),
        (Profile::Balanced,8),(Profile::High,12),(Profile::Strong,16),
        (Profile::Maximum,20),
    ];
    for (p,expected) in ps {
        assert_eq!(p.redundancy(16),expected);
        for k in 1..=16 {
            assert!((1..=20).contains(&p.redundancy(k)));
        }
        assert!(p.redundancy(1)>=1 && p.redundancy(1)<=2);
        assert_eq!(p.redundancy(0),0);
    }
    let mut o=owner(FecMode::Normal,PENDING_BYTES_DEFAULT);
    let mut a=arena(912,32,256);
    push(&mut o,&mut a,1,0);
    o.on_due(MonoNs(6_000_000)).unwrap();
    let j=o.take_parity(MonoNs(6_000_000)).unwrap().unwrap();
    o.finish_parity(j,0,false);
    assert_eq!(o.report().classes[0].r_sent,0);
    assert_eq!(o.report().classes[0].unknown_capacity,1);
    o.stop();a.stop();assert!(a.quiesced());
}

#[test]
fn r1_fec2_f2_mem_borrow_all_sources_no_second_copy() {
    let mut o=owner(FecMode::Normal,PENDING_BYTES_DEFAULT);
    let mut a=arena(913,8,256);
    for n in 1..=3 { push(&mut o,&mut a,n,n as u64); }
    o.on_due(MonoNs(6_000_001)).unwrap();
    let mut job=o.take_parity(MonoNs(6_000_001)).unwrap().unwrap();
    assert_eq!((job.k,job.r),(3,3));
    job.with_sources(|sources| {
        assert_eq!(sources.iter().map(|s|s.len()).collect::<Vec<_>>(),vec![1,2,3]);
        assert!(sources.iter().all(|s|s.iter().all(|x|*x==0x5a)));
    });
    assert_eq!(job.charge_bytes(),128 + 3 * (256+48));
    o.finish_parity(job,2,true);
    assert_eq!(o.report().classes[0].r_sent,2);
    o.stop();a.stop();assert!(a.quiesced());
}
#[test]
fn r1_fec2_f2_sched_policy_revision_replay_does_not_close_live_block() {
    let mut o=owner(FecMode::Normal,PENDING_BYTES_DEFAULT);
    let mut a=arena(914,8,256);
    let ticket=push(&mut o,&mut a,1,0).ticket.unwrap();
    assert_eq!(o.change_policy(FecMode::Normal,Profile::Strong,ConfigRevision(0),
        1536,MonoNs(0)),Err(FecError::StalePolicy));
    assert_eq!(o.change_policy(FecMode::Normal,Profile::Maximum,ConfigRevision(1),
        1536,MonoNs(0)),Err(FecError::StalePolicy));
    assert_eq!(o.change_policy(FecMode::Normal,Profile::Strong,ConfigRevision(1),
        1536,MonoNs(0)),Ok(()));
    let next=push(&mut o,&mut a,1,1).ticket.unwrap();
    assert_eq!((ticket.block_id,next.block_id,next.index),(1,1,1));
    assert_eq!(o.report().classes[0].closed,0);
    o.change_policy(FecMode::Off,Profile::Strong,ConfigRevision(2),1536,MonoNs(1)).unwrap();
    let old=o.take_parity(MonoNs(1)).unwrap().unwrap();
    assert_eq!((old.k,old.revision),(2,ConfigRevision(1)));
    o.finish_parity(old,0,false);
    assert!(push(&mut o,&mut a,1,2).ticket.is_none());
    assert_eq!(o.next_deadline(),None);
    o.stop();a.stop();assert!(a.quiesced());
}
#[test]
fn r1_fec2_f2_sched_sparse_rate_minimum_not_long_maximum() {
    let mut o=owner(FecMode::Normal,PENDING_BYTES_DEFAULT);
    let mut a=arena(915,8,256);
    o.trusted_rtt(&[Some(600_000_000)],MonoNs(0)).unwrap();
    let first=push(&mut o,&mut a,1,0).ticket.unwrap();
    o.on_due(first.deadline).unwrap();
    drain(&mut o,first.deadline.0);
    // At 1pps observed, lambda*C < 1, so new block expires at Tmin=4ms.
    let t=push(&mut o,&mut a,1,1_000_000_000).ticket.unwrap();
    assert_eq!(o.deadline_span_ns(Class::Small),4_000_000);
    assert_eq!(t.deadline,MonoNs(1_004_000_000));
    o.on_due(t.deadline).unwrap();
    drain(&mut o,t.deadline.0);
    o.stop();a.stop();assert!(a.quiesced());
}

#[test]
fn h3313_mtu_group_fill_exact_selector_and_rate_band(){
    use std::ffi::OsStr;
    assert!(!Fec2Owner::mtu_group_fill_selected(None));
    for v in ["0","true","","01"," 1"]{assert!(!Fec2Owner::mtu_group_fill_selected(Some(OsStr::new(v))))}
    assert!(Fec2Owner::mtu_group_fill_selected(Some(OsStr::new("1"))));
    let rate=|pps:u64|Rate{lambda_q16:Some(pps*65_536),previous_raw_q16:Some(pps*65_536),
        latest_raw_q16:Some(pps*65_536),..Default::default()};
    for pps in [0,1875,1999,3750,6000]{assert!(!rate(pps).stable_single_mtu_band(8_000_000))}
    for pps in [2000,3000,3749]{assert!(rate(pps).stable_single_mtu_band(8_000_000))}
    assert!(!rate(999).stable_single_mtu_band(16_000_000));
    assert!(rate(1000).stable_single_mtu_band(16_000_000));
    assert!(!rate(1875).stable_single_mtu_band(16_000_000));
    let mut r=rate(3000);r.previous_raw_q16=None;
    assert!(!r.stable_single_mtu_band(8_000_000));
    r.previous_raw_q16=Some(6000*65_536);
    assert!(!r.stable_single_mtu_band(8_000_000));
    r.previous_raw_q16=Some(3000*65_536);r.lambda_q16=Some(6000*65_536);
    assert!(!r.stable_single_mtu_band(8_000_000));
}
#[test]
fn h3313_mtu_group_fill_preserves_old_deadline_and_finishes_other_slot(){
    let mut o=owner(FecMode::Game,PENDING_BYTES_DEFAULT);
    o.mtu_group_fill=true;o.set_interleave_depth(2);
    let mut a=arena(933,128,1536);
    let first=push(&mut o,&mut a,1024,0).ticket.unwrap();
    let second=push(&mut o,&mut a,1024,1_000_000).ticket.unwrap();
    assert_ne!(first.block_id,second.block_id);
    assert_eq!((first.deadline.0,second.deadline.0),(3_000_000,4_000_000));
    // Candidate becomes eligible while both existing slots are populated.
    let r=&mut o.rate[Class::Mtu.index()];
    r.lambda_q16=Some(3000*65_536);r.previous_raw_q16=r.lambda_q16;r.latest_raw_q16=r.lambda_q16;
    o.refresh_mtu_want_single();
    let tail=push(&mut o,&mut a,1024,3_100_000).ticket.unwrap();
    assert_eq!((tail.block_id,tail.index,tail.deadline),(second.block_id,1,second.deadline));
    assert!(!o.mtu_single_open);assert!(o.open[4].is_none());
    let tail=push(&mut o,&mut a,1024,3_200_000).ticket.unwrap();
    assert_eq!((tail.block_id,tail.index,tail.deadline),(second.block_id,2,second.deadline));
    let fresh=push(&mut o,&mut a,1024,4_000_000).ticket.unwrap();
    assert!(o.mtu_single_open);assert_eq!(o.mtu_depth_switches,1);
    assert_ne!(fresh.block_id,second.block_id);
    assert_eq!(fresh.deadline.0,12_000_000);
    assert_eq!(o.interleave_depth,2); // two repair-flight configuration remains
    assert!(o.open[5].is_none());
}
#[test]
fn h3313_mtu_group_fill_continuous_real_windows_and_recovery(){
    let mut o=owner(FecMode::Game,PENDING_BYTES_DEFAULT);
    o.mtu_group_fill=true;o.set_interleave_depth(2);
    let mut a=arena(934,128,1536);
    let mut now=0;
    for i in 0..2000{
        push(&mut o,&mut a,1024,now);
        if now<500_000_000{assert!(!o.mtu_single_open)}
        if i%64==0{assert!(o.open[4].is_some()||o.open[5].is_some()||o.report().classes[2].closed>0);}
        drain(&mut o,now);now+=333_333;
    }
    assert!(o.mtu_single_open);assert!(o.mtu_single_blocks>0);
    assert!(o.report().classes[2].full>0);assert_eq!(o.interleave_depth,2);
    assert!(o.rate[2].stable_single_mtu_band(8_000_000));
    // Actual high-rate windows move outside the P1-only band. The
    // existing single block is completed, then original P2 reopens.
    for _ in 0..3500{
        push(&mut o,&mut a,1024,now);drain(&mut o,now);now+=166_666;
    }
    assert!(!o.mtu_single_open);assert!(o.mtu_depth_switches>=2);
    assert!(o.mtu_dual_blocks>0);
}
#[test]
fn h3313_mtu_group_fill_off_and_small_medium_unchanged(){
    let mut off=owner(FecMode::Game,PENDING_BYTES_DEFAULT);
    let mut enabled=owner(FecMode::Game,PENDING_BYTES_DEFAULT);
    off.mtu_group_fill=false;enabled.mtu_group_fill=true;
    off.set_interleave_depth(2);enabled.set_interleave_depth(2);
    for o in [&mut off,&mut enabled]{
        for r in &mut o.rate{
            r.lambda_q16=Some(3000*65_536);r.previous_raw_q16=r.lambda_q16;r.latest_raw_q16=r.lambda_q16;
        }
        o.refresh_mtu_want_single();
    }
    let mut a=arena(935,128,1536);let mut b=arena(936,128,1536);
    for (i,n) in [64,400,64,400,64,400].into_iter().enumerate(){
        let t0=push(&mut off,&mut a,n,i as u64).ticket.unwrap();
        let t1=push(&mut enabled,&mut b,n,i as u64).ticket.unwrap();
        assert_eq!((t0.block_id,t0.index,t0.deadline),(t1.block_id,t1.index,t1.deadline));
    }
    let plain0=push(&mut off,&mut a,1024,10).ticket.unwrap();
    let plain1=push(&mut off,&mut a,1024,11).ticket.unwrap();
    assert_ne!(plain0.block_id,plain1.block_id);assert_eq!(plain0.deadline.0,8_000_010);
    let active0=push(&mut enabled,&mut b,1024,10).ticket.unwrap();
    let active1=push(&mut enabled,&mut b,1024,11).ticket.unwrap();
    assert_eq!(active0.deadline,plain0.deadline);
    assert_eq!(active1.block_id,active0.block_id);assert_eq!(active1.index,1);
    assert_eq!(enabled.interleave_depth,2);
}

#[test]
fn h3313_mtu_group_fill_cached_rate_and_trusted_rtt_refresh(){
    let mut o=owner(FecMode::Game,PENDING_BYTES_DEFAULT);
    o.mtu_group_fill=true;o.set_interleave_depth(2);
    let r=&mut o.rate[Class::Mtu.index()];
    r.lambda_q16=Some(3000*65_536);r.previous_raw_q16=r.lambda_q16;r.latest_raw_q16=r.lambda_q16;
    o.refresh_mtu_want_single();
    assert!(o.mtu_want_single); // 8ms startup cap, stable 3000pps
    assert!(o.trusted_rtt(&[Some(600_000_000)],MonoNs(0)).unwrap());
    assert!(!o.mtu_want_single); // 12ms cap: P2 can now fill
    assert!(!o.trusted_rtt(&[None],MonoNs(1_000_000)).unwrap());
    assert!(!o.mtu_want_single); // rate-limited non-update
    assert!(o.trusted_rtt(&[None],MonoNs(2_000_000_000)).unwrap());
    assert!(o.mtu_want_single);
    o.mtu_group_fill=false;o.refresh_mtu_want_single();
    assert!(!o.mtu_want_single);
}
