//! Ordinary erasure-channel qualification; real FixedStream and RS bytes.
//! No tunnel, network stack, clock, or credentials from the input model.
use super::*;
use crate::memory::Arena;
use std::collections::BTreeMap;
use std::time::Instant;
use wbd_types::buffer_contract::UniqueSealable;
use wbd_codec::fec_v2::{parse_repair,BackendUsed};

const BUDGET:usize=1400;
const NS_PER_US:u64=1000;
const FRAME:usize=1200;

#[derive(Clone, Debug, Eq, PartialEq)]
struct Symbol{ at:u64,block:u64,index:u8,repair:bool,wire:Vec<u8> }

fn drain(stream:&mut FixedStream,now:u64,limit:usize,idle:bool,wire:&mut Vec<Symbol>){
    let (sent,copied)=stream.poll_pipeline_rows(MonoNs(now),limit,idle,|data,block,index,_|{
        wire.push(Symbol{at:now,block,index,repair:true,wire:data.to_vec()});
        DriverProof::Staged
    }).unwrap();
    assert_eq!(copied,0);
    stream.settle_pipeline(&[DriverProof::Copied;32][..sent]).unwrap();
}

fn due_through(stream:&mut FixedStream,through:u64,wire:&mut Vec<Symbol>){
    for _ in 0..64 {
        let Some(next)=stream.next_deadline() else{return};
        if next.0>through {return}
        drain(stream,next.0,31,true,wire);
        assert_ne!(stream.next_deadline(),Some(next),"deadline must advance");
    }
    panic!("unexpected synthetic busy loop");
}

fn source(stream:&mut FixedStream,arena:&mut Arena,at:u64,id:usize,wire:&mut Vec<Symbol>){
    arena.drain_returns();
    let mut slab=arena.allocate().unwrap();
    for (i,b) in slab.writable()[14..14+FRAME].iter_mut().enumerate(){
        *b=id.wrapping_mul(157).wrapping_add(i.wrapping_mul(7)^(i>>2)) as u8;
    }
    assert!(stream.offer_source(slab,14..14+FRAME,MonoNs(at),|t,data|{
        wire.push(Symbol{at,block:t.block_id,index:t.index,repair:false,wire:data.to_vec()});
        true
    }).unwrap().source_enqueued);
    let rows=stream.pipeline_source_quota();
    if rows!=0 {drain(stream,at,rows,false,wire);}
}

fn build(profile:u8,timing:IdleRepairTiming)->(FixedStream,Arena){
    let mut s=FixedStream::new(profile,1,BUDGET).unwrap();
    s.enable_max_pipeline(2).unwrap();
    s.set_idle_repair_timing(timing);
    (s,Arena::new(3132,128,2048,128,512*1024).unwrap())
}

fn picture(profile:u8,spread:bool,times:&[u64])->Vec<Symbol>{
    picture_timing(profile,if spread{IdleRepairTiming::First}else{IdleRepairTiming::Original},times)
}

fn picture_timing(profile:u8,timing:IdleRepairTiming,times:&[u64])->Vec<Symbol>{
    picture_shape(profile,timing,None,times).0
}

fn picture_shape(profile:u8,timing:IdleRepairTiming,dense:Option<u8>,times:&[u64])->(Vec<Symbol>,u64) {
    let (mut stream,mut arena)=build(profile,timing);
    if let Some(choice)=dense{
        assert!(stream.set_dense_full_repair_profile(choice).is_some());
        use crate::runtime::fec2_owner::Class;
        assert_eq!(stream.owner.dense_full_repair_profile(Class::Small,16),None);
        assert_eq!(stream.owner.dense_full_repair_profile(Class::Medium,16),None);
        assert_eq!(stream.owner.dense_full_repair_profile(Class::Mtu,15),None);
    }
    let mut wire=Vec::new();
    for (i,at) in times.iter().copied().enumerate(){
        due_through(&mut stream,at,&mut wire);
        source(&mut stream,&mut arena,at,i,&mut wire);
    }
    due_through(&mut stream,times.last().unwrap()+
        if timing==IdleRepairTiming::PairHold{45_000_000}else{26_000_000},&mut wire);
    assert!(stream.next_deadline().is_none());
    assert_eq!(stream.report().outstanding_jobs,0);
    let trimmed=stream.owner.trimmed_full_mtu_blocks();
    assert!(stream.set_dense_full_repair_profile(4).is_none());
    stream.stop();arena.stop();arena.drain_returns();
    assert_eq!(arena.report().loaned,0);
    (wire,trimmed)
}

#[test]
fn h3132_one_early_repair_same_bytes_and_better_single_loss_window(){
    let times=[0,1_600_000,3_200_000,4_800_000,5_100_000];
    let a=picture(3,false,&times);
    let b=picture(3,true,&times);
    let mut ai:Vec<_>=a.iter().map(|p|(p.block,p.index,p.repair,p.wire.as_slice())).collect();
    let mut bi:Vec<_>=b.iter().map(|p|(p.block,p.index,p.repair,p.wire.as_slice())).collect();
    ai.sort_unstable();bi.sort_unstable();
    assert_eq!(ai,bi);
    assert_eq!(a.iter().filter(|s|s.repair).map(|s|(s.block,s.index,s.at)).collect::<Vec<_>>(),
        [(1,0,15_000_000),(1,1,15_000_000),(2,0,16_600_000)]);
    assert_eq!(b.iter().filter(|s|s.repair).map(|s|(s.block,s.index,s.at)).collect::<Vec<_>>(),
        [(1,0,6_000_000),(1,1,15_000_000),(2,0,16_600_000)]);
    // Same one missing source in both trials, plus a two-symbol
    // erasure at the old final turn. Verify recovered bytes, not counts.
    let mut c=Rs16::new();
    let mut score=Score::default();
    let lost=|s:&Symbol| !s.repair&&s.block==1&&s.index==1||s.at==15_000_000;
    assess(&mut c,&a,lost,&mut score,0);
    assert_eq!((score.source,score.unrecovered,score.repair),(5,1,3));
    let mut score=Score::default();
    assess(&mut c,&b,lost,&mut score,0);
    assert_eq!((score.source,score.unrecovered,score.repair),(5,0,3));
    assert_eq!(score.recovered_delays,vec![2_800_000]);
}

#[test]
fn h3132_full_and_single_repair_unmodified_with_no_middle_output(){
    let once=[0u64];
    assert_eq!(picture(3,false,&once),picture(3,true,&once));
    let dense=(0..32).map(|i|i*80_000).collect::<Vec<_>>();
    assert_eq!(picture(3,false,&dense),picture(3,true,&dense));
}

#[test]
fn h3133_short_tail_horizon_uses_same_repair_and_bounded_times(){
    let times=[0,1_600_000,3_200_000,4_800_000,5_100_000];
    let a=picture_timing(3,IdleRepairTiming::Original,&times);
    let b=picture_timing(3,IdleRepairTiming::Window,&times);
    assert_eq!(b.iter().filter(|s|s.repair).map(|s|(s.block,s.index,s.at)).collect::<Vec<_>>(),
        [(1,0,9_000_000),(1,1,12_000_000),(2,0,16_600_000)]);
    let semantic=|symbols:Vec<Symbol>|{
        let mut x:Vec<_>=symbols.into_iter().map(|s|(s.block,s.index,s.repair,s.wire)).collect();
        x.sort_unstable();x
    };
    assert_eq!(semantic(a),semantic(b));
    // Two 15-source Maximum blocks, then two further blocks while the
    // first pair could still be paced. Pending work must not be starved.
    let pressure=(0..60).map(|i|if i<30{i*70_000}else{7_000_000+(i-30)*70_000})
        .collect::<Vec<_>>();
    let a=picture_timing(6,IdleRepairTiming::Original,&pressure);
    let b=picture_timing(6,IdleRepairTiming::Window,&pressure);
    assert_eq!(a.iter().filter(|s|s.repair).count(),76);
    assert_eq!(semantic(a),semantic(b));
}
#[test]
fn h3134_hybrid_keeps_first_for_two_rows_and_window_for_many(){
    let sparse=[0,1_600_000,3_200_000,4_800_000,5_100_000];
    assert_eq!(picture_timing(3,IdleRepairTiming::First,&sparse),
        picture_timing(3,IdleRepairTiming::Hybrid,&sparse));
    let high=(0..14).map(|i|i/2*700_000+i%2*2_000).collect::<Vec<_>>();
    assert_eq!(picture_timing(6,IdleRepairTiming::Window,&high),
        picture_timing(6,IdleRepairTiming::Hybrid,&high));
}
#[test]
fn h3137_compact_keeps_same_rows_fills_the_short_gap_and_leaves_larger_blocks_unchanged(){
    let times=[0,1_600_000,3_200_000,4_800_000,5_100_000];
    let original=picture_timing(6,IdleRepairTiming::Original,&times);
    let compact=picture_timing(6,IdleRepairTiming::Compact,&times);
    let mut a:Vec<_>=original.iter().map(|s|(s.block,s.index,s.repair,&s.wire)).collect();
    let mut b:Vec<_>=compact.iter().map(|s|(s.block,s.index,s.repair,&s.wire)).collect();
    a.sort_unstable();b.sort_unstable();
    assert_eq!(a,b);
    assert_eq!(compact.iter().filter(|s|s.repair&&s.block==1).map(|s|s.at).collect::<Vec<_>>(),
        [7_000_000,8_000_000,9_000_000,10_000_000]);
    let full_and_near_full=(0..60).map(|i|i*70_000).collect::<Vec<_>>();
    assert_eq!(picture_timing(6,IdleRepairTiming::Original,&full_and_near_full),
               picture_timing(6,IdleRepairTiming::Compact,&full_and_near_full));
    let mut rs=Rs16::new();
    let lost=|s:&Symbol| s.block==1&&(!s.repair||s.at==15_000_000);
    let mut astat=Score::default();
    let mut bstat=Score::default();
    assess(&mut rs,&original,lost,&mut astat,0);
    assess(&mut rs,&compact,lost,&mut bstat,0);
    assert_eq!((astat.unrecovered,bstat.unrecovered,astat.bytes),(3,0,bstat.bytes));
    assert_eq!(bstat.recovered_delays.len(),3);
}

#[test]
fn h3138_only_full_mtu_uses_fewer_original_rs_rows(){
    let times=(0..37).map(|i|i*80_000).collect::<Vec<_>>();
    let (baseline,base_trimmed)=picture_shape(6,IdleRepairTiming::Original,None,&times);
    assert_eq!(base_trimmed,0);
    let map=|symbols:&[Symbol]|symbols.iter().map(|s|((s.block,s.index,s.repair),s.wire.clone())).collect::<BTreeMap<_,_>>();
    let base=map(&baseline);
    for (variant,want) in [(4,12),(5,16)]{
        let (wire,trimmed)=picture_shape(6,IdleRepairTiming::Original,Some(variant),&times);
        assert_eq!(trimmed,2);
        let reference=base.iter().filter(|((block,row,repair),_)|!*repair||*block>2||*row<want)
            .map(|(key,data)|(*key,data.clone())).collect::<BTreeMap<_,_>>();
        assert_eq!(map(&wire),reference);
        let mut score=Score::default();
        let mut codec=Rs16::new();
        assess(&mut codec,&wire,|s| !s.repair&&s.index==0,&mut score,0);
        assert_eq!((score.source,score.repair,score.unrecovered),(37,2*u64::from(want)+7,0));
    }
}

#[derive(Default)]
struct Score {
    source:u64,repair:u64,bytes:u64,unrecovered:u64,source_erased:u64,
    recovered_delays:Vec<u64>,paired_same_block:u64,native_blocks:u64,
}

type Block<'a>=(Vec<(&'a Symbol,bool)>,Vec<&'a Symbol>);
fn assess(codec:&mut Rs16,wire:&[Symbol],mut lost:impl FnMut(&Symbol)->bool,score:&mut Score,propagation_ns:u64){
    let mut blocks=BTreeMap::<u64,Block<'_>>::new();
    for s in wire {
        score.bytes+=s.wire.len() as u64;
        let dropped=lost(s);
        let (sources,repairs)=blocks.entry(s.block).or_default();
        if s.repair {score.repair+=1;if !dropped {repairs.push(s);}}
        else {score.source+=1;score.source_erased+=u64::from(dropped);sources.push((s,dropped));}
    }
    for (id,(mut sources,rs)) in blocks {
        sources.sort_unstable_by_key(|(s,_)|s.index);
        let missing=sources.iter().filter(|(_,l)|*l).count();
        if missing==0 {continue}
        if rs.len()<missing {score.unrecovered+=missing as u64;continue}
        let rows=rs.iter().map(|s|parse_repair(&s.wire,BUDGET).unwrap()).collect::<Vec<_>>();
        let source=sources.iter().map(|(s,l)|(!l).then_some(s.wire.as_slice())).collect::<Vec<_>>();
        let (got,backend)=codec.recover_missing(id,&source,&rows,BUDGET,BackendChoice::default()).unwrap();
        assert_eq!(got.len(),missing);
        score.native_blocks+=u64::from(backend==BackendUsed::NativeIsaL);
        let mut arrivals=sources.iter().filter(|(_,lost)|!*lost).map(|(s,_)|s.at)
            .chain(rs.iter().map(|s|s.at)).collect::<Vec<_>>();
        arrivals.sort_unstable();
        let at=arrivals[sources.len()-1];
        for (index,body) in got {
            let (s,missing)=sources[usize::from(index)];
            assert!(missing);assert_eq!(s.wire,body);
            score.recovered_delays.push(at.saturating_add(propagation_ns).saturating_sub(s.at));
        }
    }
}

/// Fixed point SplitMix64; no global RNG seed/packet payload/clock dependence.
fn mix(mut x:u64)->u64{
    x=x.wrapping_add(0x9e3779b97f4a7c15);
    x=(x^(x>>30)).wrapping_mul(0xbf58476d1ce4e5b9);
    x=(x^(x>>27)).wrapping_mul(0x94d049bb133111eb);
    x^(x>>31)
}
fn loss_map(wire:&[Symbol],seed:u64,p_bp:u64,rho:u64)->(Vec<bool>,u64){
    let mut same=0;
    let mut first=None::<(u64,u64,bool)>;
    let mut last_group=0;
    let mut at_ordinal=0u64;
    let erasures=wire.iter().map(|s|{
        if let Some((at,block,bad))=first.take(){
            if s.at-at<25*NS_PER_US{
                same+=u64::from(s.block==block);
                let g=mix(seed^at^at_ordinal.rotate_left(11));
                return if mix(g^8)%10000<rho {bad}else{mix(g^9)%10000<p_bp}
            }
        }
        at_ordinal=if last_group==s.at {at_ordinal+1}else{0};
        last_group=s.at;
        let g=mix(seed^s.at^at_ordinal.rotate_left(11));
        let bad=mix(g^7)%10000<p_bp;
        first=Some((s.at,s.block,bad));bad
    }).collect();
    (erasures,same)
}

#[cfg(all(target_os="linux",feature="m0_v4_embedded_go",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
fn exercise(count:usize,scenario:&str,timing:IdleRepairTiming,p_bp:u64,forward_ns:u64)->Score{
    let profile=if scenario=="dense-fixed6"||scenario.starts_with("short-"){6}else{3};
    let mut score=Score::default();
    let mut codec=Rs16::new();
    let (mut stream,mut arena)=build(profile,timing);
    let times:Vec<u64>=if scenario=="dense-fixed6" {
        (0..48).map(|i|i/2*135_000+i%2*2_000).collect()
    }else if matches!(scenario,"short-object"|"short-iid"|"short-clean"){
        (0..8).map(|i|i/2*270_000+i%2*2_000).collect()
    }else if scenario=="short-single"{
        vec![0]
    }else if scenario=="short-high"{
        (0..14).map(|i|i/2*700_000+i%2*2_000).collect()
    }else if scenario=="paired-input"{
        vec![0,2_000,1_600_000,1_602_000,3_400_000]
    }else{vec![0,1_600_000,3_200_000,4_800_000,5_100_000]};
    let mut wire=Vec::with_capacity(120);
    for trial in 0..count {
        let start=trial as u64*50_000_000;
        wire.clear();
        for (i,t) in times.iter().enumerate(){
            let at=start+t;
            due_through(&mut stream,at,&mut wire);
            source(&mut stream,&mut arena,at,i+trial*times.len(),&mut wire);
        }
        due_through(&mut stream,start+48_000_000,&mut wire);
        assert!(stream.next_deadline().is_none());
        let (loss,same)=if matches!(scenario,"clean"|"short-clean") {(vec![false;wire.len()],0)}
          else{loss_map(&wire,0x3132 ^ (trial as u64).rotate_left(15),p_bp,if matches!(scenario,"iid"|"short-iid"){0}else{9730})};
        score.paired_same_block+=same;
        let mut it=loss.into_iter();
        assess(&mut codec,&wire,|_|it.next().unwrap(),&mut score,forward_ns);
    }
    stream.stop();arena.stop();arena.drain_returns();
    assert_eq!(arena.report().loaned,0);
    score
}

#[cfg(all(target_os="linux",feature="m0_v4_embedded_go",any(target_arch="x86_64",target_arch="aarch64"),any(target_env="gnu",target_env="musl")))]
#[test]
#[ignore="same-runner ARM64 paired-erasure ABBA benchmark"]
fn h3132_idle_spread_arm_abba(){
    use crate::v4_embedded_go::owner_thread_cpu_ns;
    let count=std::env::var("H3132_TRIALS").ok().map_or(4000,|s|s.parse().unwrap());
    assert!(count>=20);
    let target=std::env::var_os("H3133_TARGET_400MS").is_some();
    let rtt_ms=if target{400}else{0};
    let p_bp=if target{2000}else{1820};
    // An open-loop impairment model: each direction has the same fixed
    // propagation time, with no ACK loss, queueing or TCP feedback modeled.
    let forward_ns=rtt_ms*500_000;
    let compact=std::env::var_os("H3137_COMPACT").is_some();
    let plans:&[(IdleRepairTiming,IdleRepairTiming)]=if compact{
        assert!(target);
        &[(IdleRepairTiming::Original,IdleRepairTiming::Compact),
          (IdleRepairTiming::Window,IdleRepairTiming::Compact)]
    }else if target{
        &[(IdleRepairTiming::Original,IdleRepairTiming::Window),
          (IdleRepairTiming::First,IdleRepairTiming::Window)]
    }else{&[(IdleRepairTiming::Original,IdleRepairTiming::First)]};
    let scenes:&[(&str,usize)]=if compact{
        &[("short-single",4),("short-object",3),("short-high",2),("dense-fixed6",1),("short-iid",1),("short-clean",1)]
    }else if target{
        &[("sparse",3),("paired-input",3),("short-high",2),
          ("dense-fixed6",1),("iid",1),("clean",1)]
    }else{&[("sparse",3),("paired-input",3),("dense-fixed6",1),("iid",1),("clean",1)]};
    for (comparison,&(a,b)) in plans.iter().enumerate(){
        for &(scenario,multiplier) in scenes {
            drop(exercise(20,scenario,a,p_bp,forward_ns));
            drop(exercise(20,scenario,b,p_bp,forward_ns));
            let trials=count*multiplier;
            for (leg,timing) in [a,b,b,a].into_iter().enumerate() {
                let t=Instant::now();let cpu=owner_thread_cpu_ns();
                let mut s=exercise(trials,scenario,timing,p_bp,forward_ns);
                let elapsed=t.elapsed().as_nanos();
                let cpu=owner_thread_cpu_ns()-cpu;
                s.recovered_delays.sort_unstable();
                let p95=s.recovered_delays.get(s.recovered_delays.len()*95/100).copied().unwrap_or(0);
                println!("H3132_ABBA comparison={} scenario={} leg={} variant={} schedule={:?} p_bp={} rtt_ms={} trials={} source={} repair={} protected_payload_bytes={} erased_source={} unrecovered={} recovered={} repair_p95_ns={} same_block_pairs={} native_blocks={} cpu_ns={} wall_ns={}",
                    comparison,scenario,leg,if leg==1||leg==2{"B"}else{"A"},timing,p_bp,rtt_ms,
                    trials,s.source,s.repair,s.bytes,s.source_erased,s.unrecovered,s.recovered_delays.len(),
                    p95,s.paired_same_block,s.native_blocks,cpu,elapsed);
            }
        }
    }
}

// Exact erasure probability conditional on the observed ordinary staging
// schedule. The synthetic pair model permits at most two adjacent symbols in
// one group. Cross-block pairs have isolated marginals within each block.
// This removes Monte Carlo noise when Maximum's residual loss is very rare.
fn h3140_dist(n:usize,pairs:usize)->Vec<f64>{
    let mut d=vec![1.0];
    let grow=|old:Vec<f64>,step:&[f64]|{
        let mut next=vec![0.0;old.len()+step.len()-1];
        for (i,p) in old.iter().enumerate(){for (j,q) in step.iter().enumerate(){next[i+j]+=p*q;}}
        next
    };
    for _ in 0..pairs{d=grow(d,&[0.79568,0.00864,0.19568]);}
    for _ in 0..n-2*pairs{d=grow(d,&[0.8,0.2]);}
    d
}
fn h3140_tail(d:&[f64],minimum:usize)->f64{d.iter().skip(minimum).sum()}
#[derive(Default)]
struct PairShape{k:usize,r:usize,pairs:usize,paired_sources:usize}
fn h3140_expected(wire:&[Symbol])->(usize,usize,usize,f64,f64,u64){
    let mut groups=BTreeMap::<u64,PairShape>::new();
    for s in wire{
        let b=groups.entry(s.block).or_default();
        if s.repair{b.r+=1}else{b.k+=1}
    }
    let mut i=0;
    let mut pairs=0;
    while i+1<wire.len(){
        if wire[i+1].at-wire[i].at<25_000{
            let (a,b)=(&wire[i],&wire[i+1]);
            if a.block==b.block {
                let row=groups.get_mut(&a.block).unwrap();
                row.pairs+=1;
                row.paired_sources+=usize::from(!a.repair)+usize::from(!b.repair);
                pairs+=1;
            }
            i+=2;
        }else{i+=1;}
    }
    let mut symbols=0;
    let mut parity=0;
    let mut missing=0.0;
    let mut failures=0.0;
    for b in groups.values(){
        assert!(b.k>0);
        let n=b.k+b.r;
        failures+=h3140_tail(&h3140_dist(n,b.pairs),b.r+1);
        // P(other in same group erased | source erased) = 0.9784.
        if b.paired_sources!=0{
            let d=h3140_dist(n-2,b.pairs-1);
            let joint=0.2*(0.0216*h3140_tail(&d,b.r)+
                           0.9784*h3140_tail(&d,b.r.saturating_sub(1)));
            missing+=b.paired_sources as f64*joint;
        }
        if b.k>b.paired_sources{
            missing+=(b.k-b.paired_sources) as f64*0.2*
                     h3140_tail(&h3140_dist(n-1,b.pairs),b.r);
        }
        symbols+=b.k;parity+=b.r;
    }
    let mut last=BTreeMap::new();
    for s in wire{
        let e=last.entry(s.block).or_insert((0u64,0u64));
        if s.repair{e.1=e.1.max(s.at)}else{e.0=e.0.max(s.at)}
    }
    let extra=last.values().map(|&(s,r)|r.saturating_sub(s)).max().unwrap_or(0);
    (symbols,parity,pairs,missing/symbols as f64*1e6,failures/groups.len() as f64*1e6,extra)
}

#[test]
fn h3140_equal_parity_pair_order_schedule(){
    // Several synthetic feed rhythms. None changes the probability model
    // or uses an application/server trace.
    for (scene,times) in [
        ("dense20", (0..960u64).map(|i|i*20_000).collect::<Vec<_>>()),
        ("dense35", (0..960u64).map(|i|i*35_000).collect()),
        ("paired", (0..960u64).map(|i|i/2*75_000+i%2*2_000).collect()),
        ("turn14", (0..960u64).map(|i|i/14*420_000+i%14*1_500).collect()),
        ("gaps", (0..960u64).map(|i|i*35_000+i/192*6_000_000).collect())
    ]{
        let original=picture_timing(6,IdleRepairTiming::Original,&times);
        let keys=|wire:&[Symbol]|{
            let mut map=BTreeMap::new();
            for f in wire{assert!(map.insert((f.block,f.index,f.repair),f.wire.clone()).is_none());}
            map
        };
        let base=keys(&original);
        for timing in [IdleRepairTiming::Original,IdleRepairTiming::PairAware,IdleRepairTiming::PairHold]{
            let candidate=if timing==IdleRepairTiming::Original{original.clone()}
                else{picture_timing(6,timing,&times)};
            let seen=keys(&candidate);
            assert!(base==seen,"{scene} {timing:?}: source/repair identity or original RS row bytes differ, baseline {} candidate {}",base.len(),seen.len());
            let (source,repair,pair,missing_ppm,block_ppm,tail)=h3140_expected(&candidate);
            println!("H3140_EXPECT scene={scene} timing={timing:?} source={source} repair={repair} same_block_pairs={pair} expected_unrecovered_ppm={missing_ppm:.9} expected_block_failure_ppm={block_ppm:.9} last_source_to_last_repair_ns={tail}");
        }
    }
}

#[test]
fn h3141_unused_tail_and_common_lifetime_preserve_planned_rows(){
    // Two fully formed Maximum blocks. No fictitious carrier copies in
    // advance; use the actual original row encoder when a slot is offered.
    let setup=|timing|{
        let (mut stream,mut arena)=build(6,timing);
        let mut wire=Vec::new();
        for i in 0..32usize{
            let at=i as u64*30_000;
            let mut slab=arena.allocate().unwrap();
            slab.writable()[14..14+FRAME].fill(i as u8);
            assert!(stream.offer_source(slab,14..14+FRAME,MonoNs(at),|t,body|{
                wire.push(Symbol{at,block:t.block_id,index:t.index,repair:false,wire:body.to_vec()});
                true
            }).unwrap().source_enqueued);
        }
        assert_eq!(stream.report().classes[2].r_planned,40);
        (stream,arena,wire)
    };
    let key=|wire:&[Symbol]|wire.iter()
        .map(|s|((s.block,s.index,s.repair),s.wire.clone()))
        .collect::<BTreeMap<_,_>>();
    let (mut original,mut a,mut gold)=setup(IdleRepairTiming::Original);
    drain(&mut original,1_000_000,2,true,&mut gold);
    assert_eq!(gold.len(),32);
    drain(&mut original,9_950_000,31,true,&mut gold);
    drain(&mut original,9_950_000,31,true,&mut gold);
    assert_eq!(gold.len(),72);
    original.stop();a.stop();a.drain_returns();

    for timing in [IdleRepairTiming::Fill,IdleRepairTiming::FillPair,IdleRepairTiming::FillPairLong,IdleRepairTiming::FillFair,IdleRepairTiming::FillFair16]{
        let (mut s,mut arena,mut wire)=setup(timing);
        // After reserving/processing all fresh sources, two vacant
        // carrier slots may take exactly two existing rows now.
        assert!(s.fill_after_sources());
        drain(&mut s,1_000_000,2,false,&mut wire);
        assert_eq!(wire.len(),34);
        drain(&mut s,9_950_000,31,true,&mut wire);
        drain(&mut s,9_950_000,31,true,&mut wire);
        assert_eq!(key(&wire),key(&gold));
        s.stop();arena.stop();arena.drain_returns();
    }
    let (mut expired,mut a,mut lost)=setup(IdleRepairTiming::Original);
    drain(&mut expired,15_000_000,31,true,&mut lost);
    assert_eq!((lost.len(),expired.report().classes[2].expired_jobs),(32,2));
    expired.stop();a.stop();a.drain_returns();

    let (mut delayed,mut a,mut survived)=setup(IdleRepairTiming::FillPairLong);
    drain(&mut delayed,15_000_000,31,true,&mut survived);
    drain(&mut delayed,15_000_000,31,true,&mut survived);
    assert_eq!(key(&survived),key(&gold));
    assert_eq!(delayed.report().classes[2].expired_jobs,0);
    delayed.stop();a.stop();a.drain_returns();

    let (mut old,mut a,mut beyond_bound)=setup(IdleRepairTiming::FillPairLong);
    drain(&mut old,40_000_000,31,true,&mut beyond_bound);
    assert_eq!((beyond_bound.len(),old.report().classes[2].expired_jobs),(32,2));
    old.stop();a.stop();a.drain_returns();
}


#[test]
fn h3142_one_queued_repair_opportunity_and_bounded_horizon(){
    let execute=|timing:IdleRepairTiming, delayed:bool|{
        let (mut stream,mut arena)=build(6,timing);
        let fair=timing.fair();
        let mut wire=Vec::new();
        assert_eq!(stream.pipeline_source_cap(),13);
        // Four full groups. Two active flights and two queued jobs.
        for i in 0..64usize{
            let at=i as u64*30_000;
            let mut slab=arena.allocate().unwrap();
            slab.writable()[14..14+FRAME].fill(i as u8);
            assert!(stream.offer_source(slab,14..14+FRAME,MonoNs(at),|t,body|{
                wire.push(Symbol{at,block:t.block_id,index:t.index,repair:false,wire:body.to_vec()});
                true
            }).unwrap().source_enqueued);
        }
        assert_eq!(stream.report().classes[2].r_planned,80);
        // Pending-only isn't two occupied flights.
        assert_eq!(stream.pipeline_source_cap(),13);
        drain(&mut stream,2_000_000,2,false,&mut wire);
        assert_eq!(stream.pipeline_source_cap(),if fair{12}else{13});
        assert_eq!(stream.pipeline_source_cap_for_slots(4),1);
        let at=if delayed{13_000_000}else{8_000_000};
        for _ in 0..4 {drain(&mut stream,at,31,false,&mut wire);}
        assert_eq!(stream.pipeline_source_cap(),13);
        let rows=wire.iter().filter(|s|s.repair).count();
        if !delayed||timing==IdleRepairTiming::FillFair16{assert_eq!(rows,80);}
        stream.stop();arena.stop();arena.drain_returns();
        wire.into_iter().map(|s|((s.block,s.index,s.repair),s.wire))
            .collect::<BTreeMap<_,_>>()
    };
    let gold=execute(IdleRepairTiming::Fill,false);
    assert_eq!(execute(IdleRepairTiming::FillFair,false),gold);
    assert_eq!(execute(IdleRepairTiming::FillFair16,false),gold);
    assert_eq!(execute(IdleRepairTiming::FillFair16,true),gold);
    assert!(execute(IdleRepairTiming::FillFair,true).len()<gold.len());
}


#[test]
fn h3144_equal_grade_queued_pressure_and_repair_identity(){
    use std::collections::BTreeMap;
    for (profile,normal,r) in [(3,20,8usize),(4,17,12usize)]{
        let execute=|timing:IdleRepairTiming,groups:usize|{
            let (mut stream,mut arena)=build(profile,timing);
            let mut wire=Vec::new();
            assert_eq!(stream.pipeline_source_cap(),normal);
            for i in 0..groups*16{
                let at=i as u64*30_000;
                let mut slab=arena.allocate().unwrap();
                slab.writable()[14..14+FRAME].fill(i as u8);
                assert!(stream.offer_source(slab,14..14+FRAME,MonoNs(at),|t,body|{
                    wire.push(Symbol{at,block:t.block_id,index:t.index,repair:false,wire:body.to_vec()});
                    true
                }).unwrap().source_enqueued);
            }
            assert_eq!(stream.report().classes[2].r_planned,(groups*r) as u64);
            // Ready-only does not reduce source admission before both
            // flight slots are occupied.
            assert_eq!(stream.pipeline_source_cap(),normal);
            let at=groups as u64*16*30_000;
            drain(&mut stream,at,2,false,&mut wire);
            let penalty=match timing{
                IdleRepairTiming::FillFairGraded=>if groups==6{3}else{2},
                IdleRepairTiming::FillFair|IdleRepairTiming::FillFairPair=>1,
                _=>0
            };
            assert_eq!(stream.pipeline_source_cap(),normal-penalty);
            assert!(stream.pipeline_source_cap_for_slots(4)>=1);
            for _ in 0..8{drain(&mut stream,at+1_000_000,31,false,&mut wire);}
            assert_eq!(stream.pipeline_source_cap(),normal);
            assert_eq!(wire.iter().filter(|s|s.repair).count(),groups*r);
            stream.stop();arena.stop();arena.drain_returns();
            wire.into_iter().map(|s|((s.block,s.index,s.repair),s.wire))
                .collect::<BTreeMap<_,_>>()
        };
        for groups in [4,6]{
            let gold=execute(IdleRepairTiming::Original,groups);
            for t in [IdleRepairTiming::FillFair,IdleRepairTiming::FillFairGraded,IdleRepairTiming::FillFairPair]{
                assert_eq!(execute(t,groups),gold);
            }
        }
    }
}


#[test]
fn h3147_product_default_keeps_shape_for_all_fixed_profiles_and_auto_revision(){
    for profile in 0..=6{
        let mut stream=FixedStream::new(profile,1,BUDGET).unwrap();
        stream.enable_max_pipeline(2).unwrap();
        stream.enable_product_pressure();
        assert_eq!(stream.product_pressure_name(),IdleRepairTiming::FillFairGraded);
        assert!(stream.fill_after_sources());
        let (n,d)=stream.profile.ratio();
        assert_eq!(stream.pipeline_source_cap(),31*d/(n+d));
        stream.quiescent_change((profile+1)%7,2,MonoNs(1)).unwrap();
        assert_eq!(stream.product_pressure_name(),IdleRepairTiming::FillFairGraded);
        assert!(stream.fill_after_sources());
        stream.stop();
    }
}
