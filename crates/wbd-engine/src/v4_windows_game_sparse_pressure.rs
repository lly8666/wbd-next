//! Experimental Win Game source admission. Observe only actual Wintun reads;
//! do not infer offered application rate, allocate queue seats, or read at 0
//! source credit. No per-packet clock/atomic/heap or wire-level change.
use crate::v4_ingress_fair::verified_udp_key;
const KEYS:usize=16;
const WINDOW_MS:u64=100;
const HIGH:u16=100;
const LOW:u16=30;
const DROP_LIMIT:u8=4;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Class{Unknown,Low,High}
#[derive(Clone,Copy)]
struct Entry{
    key:[u8;13],bucket:u64,count:u16,complete:bool,last:u64,
    high:u8,low:u8,class:Class,
}
impl Entry{
    fn new(key:[u8;13],now:u64)->Self{
        Self{key,bucket:now/WINDOW_MS,count:0,complete:false,last:now,
            high:0,low:0,class:Class::Unknown}
    }
    fn observe(&mut self,now:u64,sticky:bool){
        let bucket=now/WINDOW_MS;
        if bucket!=self.bucket{
            if bucket==self.bucket.saturating_add(1)&&self.complete{
                self.high=if self.count>=HIGH{self.high.saturating_add(1).min(2)}else{0};
                self.low=if (1..=LOW).contains(&self.count){self.low.saturating_add(1).min(2)}else{0};
                if sticky&&self.class==Class::Low{
                    // Compressed reads while the source is congested are not
                    // evidence that a once-qualified sparse application changed rate.
                    self.high=0;
                }else{
                    if self.high==2{self.class=Class::High}
                    else if self.low==2{self.class=Class::Low}
                    else if self.class==Class::High{self.class=Class::Unknown}
                }
            }else{
                self.high=0;self.low=0;
                if self.class==Class::High{self.class=Class::Unknown}
            }
            self.bucket=bucket;self.count=0;self.complete=true;
        }
        self.count=self.count.saturating_add(1);self.last=now;
    }
    fn class(&self,now:u64)->Class{
        if now.saturating_sub(self.last)>500{return Class::Unknown}
        if self.class==Class::High&&now/WINDOW_MS>self.bucket.saturating_add(1){return Class::Unknown}
        self.class
    }
}
pub(super) struct SparsePressure{
    entries:[Option<Entry>;KEYS],streak:u8,last_overflow:Option<u64>,epoch:bool,
    dropped_turn:u8,next_carry_work:u64,
    qualified_turns:u64,high_qualified:u64,low_qualified:u64,untracked:u64,
    shed_room:u64,shed_overflow:u64,carry:u64,zero_turns:u64,
}
impl Default for SparsePressure{
    fn default()->Self{Self{
        entries:[None;KEYS],streak:0,last_overflow:None,epoch:false,
        dropped_turn:0,next_carry_work:0,qualified_turns:0,high_qualified:0,
        low_qualified:0,untracked:0,shed_room:0,shed_overflow:0,carry:0,zero_turns:0,
    }}
}
pub(super) fn enabled(small_strict:bool,fec:bool,lanes:usize,value:Option<&std::ffi::OsStr>)->bool{
    if !small_strict||!fec||!matches!(lanes,2|4){return false}
    match value{
        None=>lanes==2,
        Some(v)=>v==std::ffi::OsStr::new("1"),
    }
}
impl SparsePressure{
    fn clear_epoch(&mut self){
        if self.epoch{
            for e in self.entries.iter_mut().flatten(){
                if e.class==Class::Low{
                    e.high=0;e.low=0;e.complete=false;
                }
            }
        }
        self.streak=0;self.last_overflow=None;self.epoch=false;
    }
    pub(super) fn begin(&mut self,now:u64,credit_limited:bool,source_limit:usize){
        self.dropped_turn=0;
        if !credit_limited||self.last_overflow.is_some_and(|t|now.saturating_sub(t)>500){
            self.clear_epoch();
        }
        if source_limit==0{self.zero_turns+=1}
        if self.qualified(now,credit_limited)&&source_limit>0{self.qualified_turns+=1}
    }
    pub(super) fn finish(&mut self,now:u64,overflow:bool,credit_limited:bool,limit:usize,drained:bool){
        if drained||!credit_limited{
            self.clear_epoch();
        }else if limit>0&&overflow{
            self.streak=if self.last_overflow.is_some_and(|t|now.saturating_sub(t)<=100){
                self.streak.saturating_add(1)
            }else{1};
            self.last_overflow=Some(now);
            if self.streak>=3{self.epoch=true}
        }else if limit>0&&self.dropped_turn==0{
            // A positive turn with no actual overflow is not evidence of pressure.
            // Preserve low qualification across actual constrained-but-no-read
            // service turns; only a real healthy/drained epoch clears sticky.
            self.streak=0;self.last_overflow=None;
        }
        // Zero credit or our own bounded shed does not create overflow proof.
    }
    fn qualified(&self,now:u64,credit_limited:bool)->bool{
        credit_limited&&self.streak>=3&&
            self.last_overflow.is_some_and(|t|now.saturating_sub(t)<=100)
    }
    pub(super) fn observe(&mut self,ip:&[u8],now:u64){
        let Some(key)=verified_udp_key(ip)else{return};
        let pos=self.entries.iter().position(|e|e.is_some_and(|v|v.key==key))
            .or_else(||self.entries.iter().position(|e|e.is_none()))
            .or_else(||self.entries.iter().position(|e|e.is_some_and(|v|now.saturating_sub(v.last)>1000)));
        let Some(pos)=pos else{self.untracked+=1;return};
        if self.entries[pos].is_none_or(|e|e.key!=key||now.saturating_sub(e.last)>1000){
            self.entries[pos]=Some(Entry::new(key,now));
        }
        let e=self.entries[pos].as_mut().expect("allocated fixed entry");
        let before=e.class;
        e.observe(now,self.epoch);
        if e.class!=before{
            match e.class{Class::High=>self.high_qualified+=1,Class::Low=>self.low_qualified+=1,Class::Unknown=>{}}
        }
    }
    fn has(&self,now:u64,class:Class)->bool{
        self.entries.iter().flatten().any(|e|e.class(now)==class)
    }
    fn class(&self,ip:&[u8],now:u64)->Class{
        let Some(key)=verified_udp_key(ip)else{return Class::Unknown};
        self.entries.iter().flatten().find(|e|e.key==key)
            .map_or(Class::Unknown,|e|e.class(now))
    }
    pub(super) fn can_scan(&self,now:u64,credit_limited:bool,limit:usize)->bool{
        limit>0&&self.dropped_turn<DROP_LIMIT&&self.qualified(now,credit_limited)&&
            self.has(now,Class::Low)&&self.has(now,Class::High)
    }
    pub(super) fn shed(&mut self,ip:&[u8],now:u64,credit_limited:bool,limit:usize,room:bool,keep:bool)->bool{
        if keep||!self.can_scan(now,credit_limited,limit)||self.class(ip,now)!=Class::High{return false}
        self.dropped_turn+=1;
        if room{self.shed_room+=1}else{self.shed_overflow+=1}
        true
    }
    pub(super) fn can_promote(&self,ip:&[u8],now:u64,credit_limited:bool,limit:usize,work:u64)->bool{
        limit>0&&work>=self.next_carry_work&&self.qualified(now,credit_limited)&&self.class(ip,now)==Class::Low
    }
    pub(super) fn promoted(&mut self,work:u64){
        self.carry+=1;
        self.next_carry_work=work.saturating_add(24);
    }
}
impl Drop for SparsePressure{
    fn drop(&mut self){
        eprintln!("H3290_WIN_GAME_SPARSE_STOP qualified_turns={} high_qualified={} low_qualified={} untracked={} shed_room={} shed_overflow={} promoted={} zero_turns={}",
            self.qualified_turns,self.high_qualified,self.low_qualified,self.untracked,
            self.shed_room,self.shed_overflow,self.carry,self.zero_turns);
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn udp(id:u8)->[u8;32]{
        let mut ip=[0u8;32];ip[0]=0x45;ip[2..4].copy_from_slice(&32u16.to_be_bytes());
        ip[9]=17;ip[12]=10;ip[16]=20;ip[20]=id;ip[22]=1;ip[24..26].copy_from_slice(&12u16.to_be_bytes());ip
    }
    fn window(s:&mut SparsePressure,ip:&[u8],at:u64,n:usize){
        for _ in 0..n{s.observe(ip,at)}
    }
    #[test]
    fn h3290_game_sparse_selector_is_exact_and_only_fixed_small_strict(){
        use std::ffi::OsStr;
        for lanes in [0,1,2,3,4,5]{
            for small in [false,true]{
                for fec in [false,true]{
                    assert_eq!(enabled(small,fec,lanes,None),small&&fec&&lanes==2);
                    assert_eq!(enabled(small,fec,lanes,Some(OsStr::new("1"))),
                        small&&fec&&matches!(lanes,2|4));
                    for v in ["0","false","off","", "TRUE"]{
                        assert!(!enabled(small,fec,lanes,Some(OsStr::new(v))));
                    }
                }
            }
        }
    }
    #[test]
    fn h3290_game_sparse_windows_require_two_full_buckets_and_sticky_low(){
        let mut s=SparsePressure::default();let low=udp(1);let high=udp(2);
        window(&mut s,&high,99,200);window(&mut s,&low,99,1);
        window(&mut s,&high,100,100);window(&mut s,&low,100,5);
        window(&mut s,&high,200,100);window(&mut s,&low,200,5);
        assert_eq!(s.class(&high,200),Class::Unknown);
        window(&mut s,&high,300,1);window(&mut s,&low,300,1);
        assert_eq!(s.class(&high,300),Class::High);assert_eq!(s.class(&low,300),Class::Low);
        for t in 300..303{s.finish(t,true,true,1,false)}
        for t in [400,500,600]{window(&mut s,&low,t,200);}
        assert_eq!(s.class(&low,600),Class::Low);
        s.begin(601,false,32);
        window(&mut s,&low,700,200);window(&mut s,&low,800,200);
        assert_eq!(s.class(&low,800),Class::Low);
        window(&mut s,&low,900,1);
        assert_eq!(s.class(&low,900),Class::High);
        window(&mut s,&high,1000,1);assert_eq!(s.class(&high,1000),Class::Unknown);
    }
    #[test]
    fn h3290_game_sparse_pressure_zero_never_qualifies_and_four_drop_budget(){
        let mut s=SparsePressure::default();let low=udp(1);let high=udp(2);
        for t in [0,100,200]{window(&mut s,&low,t,5);window(&mut s,&high,t,100);}
        window(&mut s,&low,300,1);window(&mut s,&high,300,1);
        for t in 300..305{s.begin(t,true,0);s.finish(t,true,true,0,false);}
        assert!(!s.shed(&high,305,true,1,true,false));
        for t in 305..308{s.finish(t,true,true,1,false)}
        s.begin(308,true,1);
        assert!(!s.shed(&low,308,true,1,true,false));
        assert!(!s.shed(&udp(3),308,true,1,true,false));
        let mut frag=high;frag[6]=0x20;assert!(!s.shed(&frag,308,true,1,true,false));
        assert!(!s.shed(&high,308,true,0,true,false));
        assert!(!s.shed(&high,308,true,1,true,true));
        for room in [true,false,true,false]{assert!(s.shed(&high,308,true,1,room,false));}
        assert!(!s.shed(&high,308,true,1,true,false));
        assert_eq!(s.shed_room+s.shed_overflow,4);
        assert!(s.can_promote(&low,308,true,1,0));s.promoted(2);
        assert!(!s.can_promote(&low,309,true,1,25));
        assert!(s.can_promote(&low,309,true,1,26));
        s.finish(309,false,true,1,true);s.begin(310,true,1);
        assert!(!s.can_scan(310,true,1));
    }
}
