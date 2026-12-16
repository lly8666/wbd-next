//! Diagnostic-only metadata sink. Never compiled into a delivery build.
use std::{cell::RefCell,fs::File,io::{BufWriter,Write},path::PathBuf,sync::{OnceLock,atomic::{AtomicU64,Ordering}}};
static DIR:OnceLock<Option<PathBuf>>=OnceLock::new();
static NEXT:AtomicU64=AtomicU64::new(0);
fn dir()->Option<&'static PathBuf>{
    DIR.get_or_init(||std::env::var_os("WBD_H2968_TRACE_DIR").map(PathBuf::from)).as_ref()
}
pub fn enabled()->bool{dir().is_some()}
struct Writer{out:BufWriter<File>,count:u64}
impl Drop for Writer{
    fn drop(&mut self){let _=writeln!(self.out,"END {}",self.count).and_then(|_|self.out.flush());}
}
thread_local!{static TRACE:RefCell<Option<Writer>>=const{RefCell::new(None)};}
pub fn event(args:std::fmt::Arguments<'_>){
    let Some(dir)=dir()else{return};
    TRACE.with(|cell|{
        let mut w=cell.borrow_mut();
        let w=w.get_or_insert_with(||{
            let id=NEXT.fetch_add(1,Ordering::Relaxed);
            let file=File::create(dir.join(format!("{}-{}.trace",std::process::id(),id))).expect("H2968 trace create");
            Writer{out:BufWriter::with_capacity(65536,file),count:0}
        });
        writeln!(w.out,"{}",args).expect("H2968 trace write");
        w.count+=1;
        if w.count%256==0{w.out.flush().expect("H2968 trace flush");}
    });
}
pub fn tag(wire:&[u8])->Option<u128>{
    if !enabled()||wire.len()<31||wire[..3]!=[0x17,3,3]||
        5+usize::from(u16::from_be_bytes([wire[3],wire[4]]))!=wire.len(){return None}
    Some(u128::from_be_bytes(wire[wire.len()-16..].try_into().ok()?))
}
pub fn tag_event(stage:&str,wire:&[u8]){
    if let Some(t)=tag(wire){event(format_args!("{} {:032x}",stage,t));}
}
pub fn ip_event(stage:&str,ip:&[u8]){
    if !enabled()||ip.len()<40||ip[0]>>4!=4||ip[9]!=6{return}
    let h=usize::from(ip[0]&15)*4;
    let n=usize::from(u16::from_be_bytes([ip[2],ip[3]]));
    if h<20||h+20>n||n>ip.len(){return}
    let tcp=usize::from(ip[h+12]>>4)*4;
    if tcp<20||h+tcp>n{return}
    tag_event(stage,&ip[h+tcp..n]);
}
pub fn app_id(ip:&[u8])->Option<(u8,u64)>{
    if ip.len()<45||ip[0]>>4!=4||ip[9]!=17{return None}
    let h=usize::from(ip[0]&15)*4;
    let p=ip.get(h+8..)?;
    if p.len()<17||&p[..8]!=b"H2968UDP"||!matches!(p[8],b'C'|b'S'){return None}
    Some((p[8],u64::from_be_bytes(p[9..17].try_into().ok()?)))
}
pub fn tun_event(ip:&[u8],accepted:bool){
    if enabled(){if let Some((role,seq))=app_id(ip){event(format_args!("TUN {}:{} {}",role as char,seq,u8::from(accepted)));}}
}
