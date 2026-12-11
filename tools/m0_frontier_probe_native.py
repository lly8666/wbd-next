"""Opt-in lab witness. All edits are made on the existing synthetic CI source only."""

def frontier_windows(route,flow):
    p=r'''
    #[derive(Clone,Copy)]
    pub(crate) struct FrontierSeed{
        ordinal:u64,owner:u64,flow:u64,pre:u32,seq:u32,len:u16,ts:Option<(u32,u32)>,pn:u64,begin:u64,
    }
    static FRONTIER_REQUESTED:OnceLock<bool>=OnceLock::new();
    static FRONTIER_ROWS:Mutex<[Option<(FrontierSeed,u32,u64)>;3]>=Mutex::new([None;3]);

    fn frontier_requested()->bool{
        *FRONTIER_REQUESTED.get_or_init(||std::env::var("WBD_M0_ORIGINAL_FRONTIER").as_deref()==Ok("1"))
    }
    fn frontier_covers(pre:u32,seq:u32,len:u16)->bool{pre.wrapping_sub(seq)<u32::from(len)}
    fn frontier_advance(pre:u32,seq:u32,len:u16,after:u32)->bool{
        frontier_covers(pre,seq,len)&&(1..0x8000_0000).contains(&after.wrapping_sub(pre))
    }
    #[test]
    fn m0_windows_real_frontier_fill_bounds(){
        assert!(!frontier_advance(100,10,20,110)); // below frontier
        assert!(!frontier_advance(100,102,20,110)); // entirely ahead/OOO
        assert!(!frontier_advance(100,99,5,100)); // actual frontier did not move
        assert!(!frontier_advance(100,99,5,99)); // old/invalid snapshot
        assert!(frontier_advance(100,99,5,200)); // existing OOO bytes may then become contiguous
        assert!(frontier_advance(1,u32::MAX-2,8,5)); // serial wrap
    }

    pub(crate) fn post_frontier_seed(p:&super::super::ipv4::Packet,
        ready:impl FnOnce()->Option<(u32,bool)>)->Option<FrontierSeed>{
        if !frontier_requested()||app_gap_name().is_none(){return None}
        let owner=super::ack::owner();
        if owner==0||p.tuple.src.ip().octets()!=INNER_FROM||p.tuple.dst.ip().octets()!=INNER_TO
            ||p.tuple.src.port()!=5402||p.tuple.dst.port()!=54393{return None}
        let (pre,_)=ready()?;
        let s=&p.segment;
        let len=u16::try_from(s.payload.len()).ok()?;
        if s.flags&0x10==0||s.flags&0x27!=0||!frontier_covers(pre,s.seq,len){return None}
        let at=stamp();
        in_head(|h|{
            let w=h.watch(at)?;
            let at_scope=w.id;
            if w.tag.0!=owner||w.tag.2!=pre||at_scope==0||at_scope>3{return None}
            let ts=super::super::pktkit::vtcp::options::get_timestamp(&s.options);
            // Attest PN only for the pre-existing exact FEC->native inbox->owner
            // ticket for this actual object. A missing ticket is source unknown,
            // not evidence of FEC reconstruction or absence on the network.
            let pn=ts.and_then(|(tv,te)|{
                let (ticket,true)=HEAD_OWNER.with(|x|x.get())? else{return None};
                if ticket.0!=at_scope{return None}
                let c=w.c.get(ticket.1.checked_sub(1)?)?.as_ref()?;
                if c.leg!=Leg::Owner||c.src.key!=(s.seq,len,tv,te){return None}
                Some(c.src.pn)
            }).unwrap_or(0);
            Some(FrontierSeed{ordinal:at_scope as u64,owner,flow:w.tag.1,pre,seq:s.seq,len,ts,pn,begin:at})
        })
    }
    pub(crate) fn post_frontier_done(s:FrontierSeed,after:Option<(u32,bool)>){
        let Some((after,_))=after else{return};
        if s.owner!=super::ack::owner()||!frontier_advance(s.pre,s.seq,s.len,after){return}
        // Only a successful owner call which actually advances the interval
        // can consume this slot; duplicates, errors and speculative dispatch
        // don't. Even if the normal observer already closed, s is a value.
        if let Ok(mut rows)=FRONTIER_ROWS.lock(){
            let row=&mut rows[s.ordinal as usize-1];
            if row.is_none(){*row=Some((s,after,stamp()));}
        }
    }
    pub(super) fn frontier_stop(){
        if !frontier_requested(){return}
        let Some(p)=path()else{return};
        let Ok(rows)=FRONTIER_ROWS.lock()else{return};
        let n=rows.iter().flatten().count();
        let written=(||->std::io::Result<()>{
            use std::io::Write;
            let f=std::fs::OpenOptions::new().write(true).create_new(true).open(p.with_extension("frontier.bin"))?;
            let mut f=std::io::BufWriter::new(f);
            writeln!(f,"WFR1 {n}")?;
            for &(s,after,done) in rows.iter().flatten(){
                let (tv,te)=s.ts.unwrap_or((0,0));
                writeln!(f,"{} {} {} {} {} {} {} {} {} {} {} {} {}",
                    s.ordinal,s.owner,s.flow,s.pre,s.seq,s.len,u8::from(s.ts.is_some()),tv,te,s.pn,s.begin,done,after)?;
            }
            f.flush()
        })().is_ok();
        eprintln!("WBD_M0_FRONTIER_WIN_STOP captured={} written={}",n,u8::from(written));
    }

'''
    edit(route, [
        ("        ack::stop();\n", "        ack::stop();\n        post::frontier_stop();\n"),
        ("    pub(crate) struct Seed{key:PostKey,us:u64,ticket:Option<Ticket>}",p+"    pub(crate) struct Seed{key:PostKey,us:u64,ticket:Option<Ticket>}"),
        ("    post_ack_seed,post_down_app_event_open,", "    post_frontier_done,post_frontier_seed,post_ack_seed,post_down_app_event_open,"),
    ])
    edit(flow, [
        ("        self.middle.receive(p,&mut out.tunnel)?;\n        #[cfg(target_os=\"windows\")]\n        if let Some((scope,start))=before{",
         "        #[cfg(target_os=\"windows\")]\n"
         "        let frontier=super::route4::post_frontier_seed(p,||self.middle.conn.m0_w1q_recv_readiness());\n"
         "        self.middle.receive(p,&mut out.tunnel)?;\n"
         "        #[cfg(target_os=\"windows\")]\n"
         "        if let Some(seed)=frontier{super::route4::post_frontier_done(seed,self.middle.conn.m0_w1q_recv_readiness());}\n"
         "        #[cfg(target_os=\"windows\")]\n        if let Some((scope,start))=before{"),
    ])


def frontier_linux(emb,origin):
    p=r'''
const FRONT_CAP:usize=32;
const FRONT_PIN:usize=8;
const FRONT_AHEAD:u32=1_048_576;
static FRONT_REQUESTED:OnceLock<bool>=OnceLock::new();
#[derive(Clone,Copy)]
struct FrontCopy {k:Key,pn:u64,at:u64,kind:u8}
fn front_requested()->bool{
    *FRONT_REQUESTED.get_or_init(||std::env::var("WBD_M0_ORIGINAL_FRONTIER").as_deref()==Ok("1"))
}
fn front_near(seq:u32,len:u32,head:u32)->bool{
    seq.wrapping_sub(head)<=FRONT_AHEAD || head.wrapping_sub(seq)<len
}
fn front_slot(count:usize)->usize{
    if count<FRONT_CAP{count}else{FRONT_PIN+(count-FRONT_CAP)%(FRONT_CAP-FRONT_PIN)}
}
#[test]
fn m0_linux_frontier_native_copy_window(){
    assert!(front_near(100,20,103));
    assert!(front_near(103,20,100));
    assert!(front_near(u32::MAX-10,20,2));
    assert!(!front_near(80,20,100));
    assert!(!front_near(1_000+FRONT_AHEAD+1,20,1_000));
    assert_eq!((front_slot(7),front_slot(31),front_slot(32),front_slot(56)),(7,31,8,8));
}
pub(crate) fn frontier_copy(gen:u32,h:&[u8],n:usize,ts:(u32,u32),pn:u64,at:u64,rto_tagged:bool){
    // Called only after the real Linux L4 copied-prefix check. Keep first
    // eight and latest twenty-four sends per already bounded slow-head
    // decision, not indefinite per-packet traces or a packet recorder.
    if !front_requested()||mode()!=2||gen==0||pn==0
        ||h.get(12..16)!=Some(INNER_FROM.as_slice())||h.get(16..20)!=Some(INNER_TO.as_slice())
        ||h.get(20..22)!=Some(5402u16.to_be_bytes().as_slice())||h.get(22..24)!=Some(54393u16.to_be_bytes().as_slice()){return}
    let Some((seq,len))=inner(h,n)else{return};
    let k=Key{seq,len:len as u32,tv:ts.0,te:ts.1};
    STATE.with(|s|{
        let s=s.borrow();
        let Some((head,when))=s.live else{return};
        if s.epoch||s.gen!=gen||at<when||!front_near(seq,k.len,head){return}
        let kind=if rto_tagged{1}else if s.entries.get(&k).is_some_and(|x|x.pn==0){2}else{3};
        if let Ok(mut rows)=OUT.get_or_init(||Mutex::new(Vec::new())).lock(){
            if let Some(r)=rows.iter_mut().find(|r|r.flow==s.flow&&r.gen==gen&&r.seq==head&&r.when==when&&r.finish.is_none()){
                if r.front.iter().flatten().any(|c|c.pn==pn){return}
                r.front[front_slot(r.front_count)]=Some(FrontCopy{k,pn,at,kind});
                r.front_count=r.front_count.saturating_add(1);
            }
        }
    });
}
fn frontier_stop(path:&Path){
    if !front_requested(){return}
    let Ok(rows)=OUT.get_or_init(||Mutex::new(Vec::new())).lock()else{return};
    let count=rows.iter().flat_map(|r|r.front.iter().flatten()).count();
    let written=(||->std::io::Result<()>{
        let f=std::fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(path.with_extension("frontier.bin"))?;
        let mut f=BufWriter::new(f);
        writeln!(f,"LFR1 {} {count}",rows.len())?;
        for (i,r) in rows.iter().enumerate(){
            for s in r.front.iter().flatten(){
                writeln!(f,"{} {} {} {} {} {} {} {} {} {}",
                    i+1,r.flow,r.gen,s.pn,s.k.seq,s.k.len,s.k.tv,s.k.te,s.at,s.kind)?;
            }
        }
        f.flush()
    })().is_ok();
    eprintln!("WBD_M0_FRONTIER_LINUX_STOP decisions={} copied={} written={}",rows.len(),count,u8::from(written));
}
'''
    s=read(origin)
    s=one(s,"retries:[Option<(Key,u64,u64)>;4] }",
            "retries:[Option<(Key,u64,u64)>;4], front:[Option<FrontCopy>;FRONT_CAP],front_count:usize }")
    assert s.count("retries:[None;4]}")==2
    s=s.replace("retries:[None;4]}","retries:[None;4],front:[None;FRONT_CAP],front_count:0}")
    s=one(s,"pub(crate) fn stop(path:&Path){\n    if !enabled(){return}","pub(crate) fn stop(path:&Path){\n    if !enabled(){return}\n    frontier_stop(path);")
    write(origin,s+"\n"+p)
    edit(emb,[
        ("native_clock_receipts.iter().filter(|r|r.origin_unique&&r.copied&&r.sparse_retry.is_none())",
         "native_clock_receipts.iter().filter(|r|r.origin_unique&&r.copied)"),
        ("                        crate::v4_rust_tcp::route4::origin::copy(generation,&r.header,r.len,ts,pn.0,begin,end);",
         "                        crate::v4_rust_tcp::route4::origin::frontier_copy(generation,&r.header,r.len,ts,pn.0,end,r.sparse_retry.is_some());\n"
         "                        if r.sparse_retry.is_none(){crate::v4_rust_tcp::route4::origin::copy(generation,&r.header,r.len,ts,pn.0,begin,end);}")
    ])
