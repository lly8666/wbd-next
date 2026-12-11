// Runner-private witness. No wire data, ownership, timing policy or packet queues change.
use super::{inner, stamp, timestamps, INNER_FROM, INNER_TO};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::io::{BufWriter, Write};
use std::path::Path;
use std::os::unix::fs::OpenOptionsExt;
use std::sync::{Mutex, OnceLock};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

const KEEP: usize = 8192;
const EPISODES: usize = 4;
const CAL: usize = 8;
static MODE: OnceLock<u8> = OnceLock::new();
static NEXT: AtomicU64 = AtomicU64::new(1);
static EVICTED: AtomicU64 = AtomicU64::new(0);
static OUT: OnceLock<Mutex<Vec<Row>>> = OnceLock::new();
thread_local! {
    static STATE: RefCell<State> = RefCell::new(State::default());
    static RACK: Cell<u64> = const { Cell::new(0) };
}
fn mode() -> u8 {
    *MODE.get_or_init(|| match std::env::var("WBD_M0_ORIGINAL_DATA").as_deref() {
        Ok("calibration") => 1, Ok("1") => 2, _ => 0
    })
}
pub(crate) fn enabled() -> bool { mode() != 0 }
pub(crate) fn issue_id() -> u64 { NEXT.fetch_add(1,Relaxed) }

#[derive(Clone, Copy, Debug, Eq, Hash, PartialEq)]
struct Key { seq:u32, len:u32, tv:u32, te:u32 }
impl Key {
    fn end(self)->u32 { self.seq.wrapping_add(self.len) }
    fn of(tcp:&[u8])->Option<Self> {
        if tcp.len()<20 || tcp[..2]!=5402u16.to_be_bytes() || tcp[2..4]!=54393u16.to_be_bytes() || tcp[13]&7!=0 {return None}
        let h=usize::from(tcp[12]>>4)*4;
        let (tv,te)=timestamps(tcp)?;
        if h<20 || h>=tcp.len(){return None}
        Some(Self{seq:u32::from_be_bytes(tcp[4..8].try_into().ok()?),len:(tcp.len()-h) as u32,tv,te})
    }
}
#[derive(Default)]
struct State {
    flow:u64, gen:u32, entries:HashMap<Key,Original>, order:VecDeque<Key>,
    una:Option<u32>, live:Option<(u32,u64)>, accepted:usize, epoch:bool,
}
#[derive(Clone,Copy)]
struct Original { make:u64, pn:u64, enter:u64, leave:u64 }
#[derive(Clone,Copy)]
struct Row { what:u8, flow:u64,gen:u32,seq:u32,len:u32,when:u64, original:Option<(Key,Original)>, finish:Option<(u64,u32)>, retries:[Option<(Key,u64,u64)>;4] }
fn reached(ack:u32,end:u32)->bool {ack.wrapping_sub(end)<0x8000_0000}
fn append(row:Row) {
    if let Ok(mut v)=OUT.get_or_init(||Mutex::new(Vec::new())).lock(){
        v.push(row);
    }
}
fn finish(flow:u64,seq:u32,when:u64,ack:u32){
    if let Ok(mut v)=OUT.get_or_init(||Mutex::new(Vec::new())).lock(){
        if let Some(r)=v.iter_mut().find(|r|r.flow==flow&&r.seq==seq&&r.when==when&&r.finish.is_none()){
            r.finish=Some((stamp(),ack));
        }
        let done=v.iter().filter(|r|r.finish.is_some()).count();
        if done>EPISODES {
            if let Some((i,_))=v.iter().enumerate().filter_map(|(i,r)|r.finish.map(|(end,_)|(i,end.saturating_sub(r.when))))
                .min_by_key(|&(_,elapsed)|elapsed) {v.remove(i);}
        }
    }
}
pub(crate) fn fresh(flow:u64,tcp:&[u8],una:u32) {
    let Some(key)=Key::of(tcp) else{return};
    STATE.with(|s|{
        let mut s=s.borrow_mut();
        if s.flow==0{s.flow=flow;s.una=Some(una);}
        if s.flow!=flow||s.epoch||s.entries.contains_key(&key)||mode()==1&&s.accepted>=CAL{return}
        if s.entries.len()>=KEEP{EVICTED.fetch_add(1,Relaxed);return}
        s.entries.insert(key,Original{make:stamp(),pn:0,enter:0,leave:0});
        s.order.push_back(key);
    });
}
pub(crate) fn advance(flow:u64,una:u32) {
    STATE.with(|s|{
        let mut s=s.borrow_mut();
        if s.flow!=flow{return}
        if s.una.is_some_and(|old|(1..0x8000_0000).contains(&una.wrapping_sub(old))){
            if let Some((seq,when))=s.live.take(){finish(flow,seq,when,una);}
            s.una=Some(una);
        }
        while let Some(key)=s.order.front().copied(){
            if !reached(una,key.end()){break}
            s.order.pop_front(); s.entries.remove(&key);
        }
    });
}
pub(crate) fn retry_copy(gen:u32,h:&[u8],n:usize,ts:(u32,u32),pn:u64,at:u64) {
    if mode()!=2||gen==0||pn==0||h.get(12..16)!=Some(INNER_FROM.as_slice())||h.get(16..20)!=Some(INNER_TO.as_slice())
        ||h.get(20..22)!=Some(5402u16.to_be_bytes().as_slice())||h.get(22..24)!=Some(54393u16.to_be_bytes().as_slice()){return}
    let Some((seq,len))=inner(h,n)else{return};
    let k=Key{seq,len:len as u32,tv:ts.0,te:ts.1};
    STATE.with(|s|{
        let s=s.borrow();
        let Some((old,when))=s.live else{return};
        if s.epoch||gen!=s.gen||at<when||old.wrapping_sub(seq)>=k.len{return}
        if let Ok(mut v)=OUT.get_or_init(||Mutex::new(Vec::new())).lock(){
            if let Some(r)=v.iter_mut().find(|r|r.flow==s.flow&&r.gen==gen&&r.seq==old&&r.when==when&&r.finish.is_none()){
                if r.retries.iter().flatten().any(|&(_,p,_)|p==pn)||r.original.is_some_and(|(_,o)|o.pn==pn){return}
                // First three plus latest actual retry. No stream or lifetime ledger.
                let i=r.retries.iter().position(Option::is_none).unwrap_or(3);
                r.retries[i]=Some((k,pn,at));
            }
        }
    });
}
pub(crate) fn copy(gen:u32,h:&[u8],n:usize,ts:(u32,u32),pn:u64,enter:u64,leave:u64) {
    if gen==0||pn==0||enter>leave||h.get(12..16)!=Some(INNER_FROM.as_slice())||h.get(16..20)!=Some(INNER_TO.as_slice())
        ||h.get(20..22)!=Some(5402u16.to_be_bytes().as_slice())||h.get(22..24)!=Some(54393u16.to_be_bytes().as_slice()){return}
    let Some((seq,len))=inner(h,n)else{return};
    let k=Key{seq,len:len as u32,tv:ts.0,te:ts.1};
    STATE.with(|s|{
        let mut s=s.borrow_mut();
        if s.flow==0||s.epoch{return}
        if s.gen!=0&&s.gen!=gen {s.epoch=true;return}
        let Some(e)=s.entries.get_mut(&k) else{return};
        if e.pn!=0||e.make>enter{return}
        *e=Original{make:e.make,pn,enter,leave};
        let copied=*e;
        s.gen=gen;
        if mode()==1&&s.accepted<CAL{
            s.accepted+=1;
            append(Row{what:0,flow:s.flow,gen,seq,len:len as u32,when:leave,original:Some((k,copied)),finish:None,retries:[None;4]});
        }
    });
}
fn decision(flow:u64,reason:u8,seq:u32,len:u32,ts:Option<u32>) {
    if mode()!=2||flow==0||len==0{return}
    STATE.with(|s|{
        let mut s=s.borrow_mut();
        if s.flow!=flow||s.epoch||s.live.is_some()||s.una!=Some(seq){return}
        let when=stamp();
        // The fresh head ticket is the first still outstanding range, not an
        // arbitrary same-sized range elsewhere in the send window.
        let original=s.order.front().and_then(|k|s.entries.get(k).map(|o|(*k,*o)))
            .filter(|(k,o)|o.pn!=0&&o.leave<=when&&seq.wrapping_sub(k.seq)<k.len
                &&reached(k.end(),seq.wrapping_add(len))&&ts.map_or(true,|x|x==k.tv));
        s.live=Some((seq,when));
        append(Row{what:reason,flow,gen:s.gen,seq,len,when,original,finish:None,retries:[None;4]});
    });
}
pub(crate) fn rack_scope<R>(flow:u64,go:impl FnOnce()->R)->R {
    if flow==0||mode()!=2{return go()}
    let saved=RACK.with(|x|x.replace(flow));
    let out=go();
    RACK.with(|x|x.set(saved));
    out
}
pub(crate) fn rack(seq:u32,len:u32,ts:u32) {
    RACK.with(|x|decision(x.get(),1,seq,len,Some(ts)));
}
pub(crate) fn rto(flow:u64,seq:u32,len:u32){decision(flow,2,seq,len,None);}
pub(crate) fn stop(path:&Path){
    if !enabled(){return}
    let result=(||->std::io::Result<usize>{
        let rows=OUT.get_or_init(||Mutex::new(Vec::new())).lock().map_err(|_|std::io::Error::other("origin rows"))?;
        let f=std::fs::OpenOptions::new().create_new(true).write(true).mode(0o600).open(path.with_extension("origin.bin"))?;
        let mut f=BufWriter::new(f);
        writeln!(f,"{}\t{}\t{}\t{}",if mode()==1{"R4O1"}else{"R4O2"},mode(),rows.len(),EVICTED.load(Relaxed))?;
        for r in rows.iter(){
            let (k,o)=r.original.unwrap_or((Key{seq:0,len:0,tv:0,te:0},Original{make:0,pn:0,enter:0,leave:0}));
            write!(f,"{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",r.what,r.flow,r.gen,r.seq,r.len,r.when,o.pn,k.seq,k.len,k.tv,k.te,o.make,o.enter,o.leave)?;
            if mode()==2{
                let (end,ack)=r.finish.unwrap_or((0,0));
                write!(f,"\t{end}\t{ack}")?;
                for v in r.retries{
                    let (p,pn,at)=v.unwrap_or((Key{seq:0,len:0,tv:0,te:0},0,0));
                    write!(f,"\t{}\t{}\t{}\t{}\t{}\t{}",pn,p.seq,p.len,p.tv,p.te,at)?;
                }
            }
            writeln!(f)?;
        }
        f.flush()?;Ok(rows.len())
    })();
    eprintln!("WBD_M0_ORIGINAL_DATA_STOP mode={} records={} unretained={} written={}",mode(),result.as_ref().copied().unwrap_or(0),EVICTED.load(Relaxed),u8::from(result.is_ok()));
}
