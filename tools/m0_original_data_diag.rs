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
const EPISODES: usize = 2;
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
    decided:Vec<(u32,u32)>, accepted:usize, epoch:bool,
}
#[derive(Clone,Copy)]
struct Original { make:u64, pn:u64, enter:u64, leave:u64 }
#[derive(Clone,Copy)]
struct Row { what:u8, flow:u64,gen:u32,seq:u32,len:u32,when:u64, original:Option<(Key,Original)> }
fn reached(ack:u32,end:u32)->bool {ack.wrapping_sub(end)<0x8000_0000}
fn append(row:Row) {
    if let Ok(mut v)=OUT.get_or_init(||Mutex::new(Vec::new())).lock(){
        if v.len() < (if mode()==1 {CAL}else{EPISODES}) {v.push(row);}
    }
}
pub(crate) fn fresh(flow:u64,tcp:&[u8]) {
    let Some(key)=Key::of(tcp) else{return};
    STATE.with(|s|{
        let mut s=s.borrow_mut();
        if s.flow==0{s.flow=flow;}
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
        while let Some(key)=s.order.front().copied(){
            if !reached(una,key.end()){break}
            s.order.pop_front(); s.entries.remove(&key);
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
            append(Row{what:0,flow:s.flow,gen,seq,len:len as u32,when:leave,original:Some((k,copied))});
        }
    });
}
fn decision(flow:u64,reason:u8,seq:u32,len:u32,ts:Option<u32>) {
    if mode()!=2||flow==0||len==0{return}
    STATE.with(|s|{
        let mut s=s.borrow_mut();
        if s.flow!=flow||s.epoch||s.decided.len()>=EPISODES||s.decided.iter().any(|(p,n)|seq.wrapping_sub(*p)<*n){return}
        s.decided.push((seq,len));
        let when=stamp();
        let mut hits=s.entries.iter().filter(|(key,v)|v.pn!=0&&v.leave<=when&&reached(seq,key.seq)&&reached(key.end(),seq.wrapping_add(len))&&ts.map_or(true,|x|x==key.tv));
        let first=hits.next().map(|(k,v)|(*k,*v));
        let original=if hits.next().is_none(){first}else{None};
        append(Row{what:reason,flow,gen:s.gen,seq,len,when,original});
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
        writeln!(f,"R4O1\t{}\t{}\t{}",mode(),rows.len(),EVICTED.load(Relaxed))?;
        for r in rows.iter(){
            let (k,o)=r.original.unwrap_or((Key{seq:0,len:0,tv:0,te:0},Original{make:0,pn:0,enter:0,leave:0}));
            writeln!(f,"{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",r.what,r.flow,r.gen,r.seq,r.len,r.when,o.pn,k.seq,k.len,k.tv,k.te,o.make,o.enter,o.leave)?;
        }
        f.flush()?;Ok(rows.len())
    })();
    eprintln!("WBD_M0_ORIGINAL_DATA_STOP mode={} records={} unretained={} written={}",mode(),result.as_ref().copied().unwrap_or(0),EVICTED.load(Relaxed),u8::from(result.is_ok()));
}
