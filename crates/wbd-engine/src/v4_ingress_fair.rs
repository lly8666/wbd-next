//! Original H2372 IPv4 flow identity, shared by Linux pending admission
//! and Windows bounded ready-batch service. No extra flow map or timer.
pub(crate) fn flow_key(ip:&[u8])->Option<[u8;13]>{
    if ip.len()<24||ip[0]>>4!=4||!matches!(ip[9],6|17){return None}
    let h=usize::from(ip[0]&15)*4;
    if h<20||ip.len()<h+4||u16::from_be_bytes([ip[6],ip[7]])&0x3fff!=0{return None}
    let mut k=[0;13];
    k[0]=ip[9];k[1..9].copy_from_slice(&ip[12..20]);
    k[9..13].copy_from_slice(&ip[h..h+4]);
    Some(k)
}

// Wintun owns the unread ring, so only already-ready packets can be
// reordered. At a full service quantum, interleave flows by occurrence
// rank; preserve each flow's FIFO. No drop, waiting, allocation or priority
// by protocol/port. Unknown/fragment traffic retains its original slots.
#[cfg(any(target_os="windows",test))]
pub(crate) fn ready_order<const N:usize>(keys:[Option<[u8;13]>;N],count:usize)
    ->[usize;N]{
    let mut order=std::array::from_fn(|i|i);
    if count!=N{return order}
    let mut rank=[0usize;N];
    for i in 0..N{
        if let Some(k)=keys[i]{
            rank[i]=keys[..i].iter().filter(|v|**v==Some(k)).count();
        }
    }
    // Stable insertion over known slots only; sparse first occurrences
    // precede the second occurrence of any busy flow.
    for i in 1..N{
        if keys[i].is_none(){continue}
        let item=order[i];
        let mut j=i;
        while let Some(prev)=(0..j).rev().find(|&k|keys[k].is_some()){
            if rank[order[prev]]<=rank[item]{break}
            order[j]=order[prev];j=prev;
        }
        order[j]=item;
    }
    order
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn fair_ready_full_keeps_fifo_and_unknown_slots(){
        let a=Some([1;13]);let b=Some([2;13]);let c=Some([3;13]);
        assert_eq!(ready_order([a,a,a,b,a,c],6),[0,3,5,1,2,4]);
        assert_eq!(ready_order([a,a,None,b,a,c],6),[0,3,2,5,1,4]);
        assert_eq!(ready_order([a,a,a,b,a,c],4),[0,1,2,3,4,5]);
    }
    #[test]
    fn fair_ready_key_distinguishes_ports_and_fragments(){
        let mut a=[0u8;40];a[0]=0x45;a[9]=6;a[12]=10;a[16]=20;
        let mut b=a;b[21]=1;
        assert_ne!(flow_key(&a),flow_key(&b));
        b[6]=0x20;assert_eq!(flow_key(&b),None);
    }
}

/** Schedule an existing ready quantum, no heap allocation, no wait to fill.
 * Strict small priority selects eligible flow heads; fair uses bytes already
 * ahead in this ready quantum. Same-flow FIFO survives. No sealed records.
 */
#[derive(Clone,Copy)]
pub(crate) struct QosReady { key:Option<[u8;13]>, bytes:usize }
impl QosReady {
    pub(crate) fn from_ip(ip:&[u8])->Self{Self{key:flow_key(ip),bytes:ip.len()}}
}
pub(crate) fn schedule_ready<T,F:FnMut(&mut T)->QosReady>(items:&mut [T],small:bool,mut classify:F){
    let n=items.len();if n<2{return}
    // Existing native source quanta: no more than 32 ready sources.
    let mut meta=[QosReady{key:None,bytes:0};32];
    for (i,item) in items.iter_mut().enumerate(){meta[i]=classify(item)}
    if meta[1..n].iter().all(|p|p.key==meta[0].key){return}
    if small&&(meta[..n].iter().all(|p|p.bytes<=256)||meta[..n].iter().all(|p|p.bytes>256)){return}
    let mut before=[None;32];let mut offset=[0usize;32];
    for i in 1..n{
        if let Some(j)=(0..i).rev().find(|&j|meta[j].key==meta[i].key){
            before[i]=Some(j);offset[i]=offset[j]+meta[j].bytes;
        }
    }
    if !small&&before[..n].iter().all(Option::is_none){return}
    let mut chosen=[false;32];let mut positions:[usize;32]=std::array::from_fn(|i|i);
    let mut at=positions;
    for out in 0..n{
        let next=(0..n).filter(|&i|!chosen[i]&&before[i].map_or(true,|j|chosen[j]))
            .min_by_key(|&i|if small{(usize::from(meta[i].bytes>256),i)}else{(offset[i],i)}).unwrap();
        chosen[next]=true;
        let pos=positions[next];
        if pos!=out{
            let old=at[out];items.swap(out,pos);at.swap(out,pos);
            positions[next]=out;positions[old]=pos;
        }
    }
}
#[cfg(test)]
mod qos_ready_tests{
    use super::*;
    fn row(flow:u8,bytes:usize,id:u8)->(QosReady,u8){(QosReady{key:Some([flow;13]),bytes},id)}
    #[test]
    fn qos_strict_eligible_small_heads_preserve_flow_fifo(){
        let mut x=[row(1,1400,0),row(1,64,1),row(2,1400,2),row(3,64,3)];
        schedule_ready(&mut x,true,|p|p.0);
        assert_eq!(x.map(|p|p.1),[3,0,1,2]);
    }
    #[test]
    fn qos_fair_byte_turn_and_no_cross_flow_ordering_dependency(){
        let mut x=[row(1,1400,0),row(1,1400,1),row(2,100,2),row(2,100,3),row(3,1000,4)];
        schedule_ready(&mut x,false,|p|p.0);
        assert_eq!(x.map(|p|p.1),[0,2,4,3,1]);
    }
}
