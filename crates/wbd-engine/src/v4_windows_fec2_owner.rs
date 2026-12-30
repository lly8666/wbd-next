//! PLAN024 Windows original-Go feature7 M2/M3 source/repair transport:
//! actual M1 immutable record/PN sealer, same unique M3 receive bitmap
//! and existing M3 RS16 authenticated first delivery. No caller-provided
//! settings/ABI flag is an authenticated Go M2 Applied receipt, OS Apply,
//! native kernel submission or complete Fixed/Auto product qualification.
use super::*;
use crate::v4_fec2_live_rx::{Fec2LiveRx,FirstDelivery,VerifiedReceiveEpoch};
use wbd_codec::fec_v2;

#[repr(C)]
#[derive(Clone,Copy)]
pub struct WbdWindowsFec2FirstDeliveryV4 {
    pub block_id:u64,
    pub index:u32,
    pub length:u32,
    pub recovered:u32,
    pub frame:[u8;2048],
}
fn frame_scope(e:&Entry)->VerifiedReceiveEpoch{
    VerifiedReceiveEpoch{
        generation:e.generation,
        epoch:e.authenticated_epoch,
        negotiated_features:7,
        direction_s2c:!e.role_server,
    }
}
pub(super) fn seal_symbol(
    r:&Registry,h:u64,epoch:[u8;16],luid:u64,ifindex:u32,
    kind:u8,frame:&[u8],out:&mut [u8],
)->Result<(usize,u32,u64),i32>{
    let lane=r.entries.get(&h).ok_or(UNKNOWN)?;
    let mut e=lane.lock().map_err(|_|BAD_STAGE)?;
    seal_symbol_entry(&mut e,epoch,luid,ifindex,kind,frame,out)
}
pub(super) fn seal_symbol_entry(e:&mut Entry,epoch:[u8;16],luid:u64,ifindex:u32,
    kind:u8,frame:&[u8],out:&mut [u8]
)->Result<(usize,u32,u64),i32>{
    let turn=FirstSendTurn::new(m2_clock());
    let (used,seq,pn)=queue_symbol_entry(e,epoch,luid,ifindex,kind,frame,out.len(),turn)?;
    let loan=v3_drain_mixed_loan(e,turn,&[(pn,seq,used)],|_|kind==2,|_,wire|{
        out[..wire.len()].copy_from_slice(wire);
    })?;
    e.tx_scratch=loan.recycle();
    Ok((used,seq,pn))
}
pub(super) fn queue_symbol_entry(e:&mut Entry,epoch:[u8;16],luid:u64,ifindex:u32,
    kind:u8,frame:&[u8],out_capacity:usize,turn:FirstSendTurn,
)->Result<(usize,u32,u64),i32>{
    queue_symbol_entry_with_padding(e,epoch,luid,ifindex,kind,frame,out_capacity,0,turn)
}
fn queue_symbol_entry_with_padding(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,kind:u8,frame:&[u8],out_capacity:usize,padding:usize,turn:FirstSendTurn,
)->Result<(usize,u32,u64),i32>{
    if !v3_ready(e,epoch,luid,ifindex)||!matches!(kind,2|3)||
       frame.len()<10||frame.len()>2048||padding>500||(kind!=2&&padding!=0)||
       out_capacity<frame.len()+FIXED_WIRE_OVERHEAD+padding{
       return Err(INVALID)
    }
    if !e.feature7||e.game_group.is_some(){return Err(INVALID)}
    let budget=normal_off_windows_budget(&e)?;
    if frame.len()>budget.record_payload_mtu||
       frame.len()+FIXED_WIRE_OVERHEAD+padding>budget.record_wire_mtu{
        return Err(INVALID)
    }
    let valid=match kind {
        2=>fec_v2::parse_source(frame,budget.record_payload_mtu).is_ok(),
        3=>fec_v2::parse_repair(frame,budget.record_payload_mtu).is_ok(),
        _=>false,
    };
    if !valid{return Err(INVALID)}
    let mut slab=match e.arena.allocate(){
        Ok(v)=>v,
        Err(_)=>{
            let a=e.arena.report();
            eprintln!("WBD_WINDOWS_FEC_ARENA_FULL site=seal capacity={} loaned={} free={} peak={}",e.arena.capacity(),a.loaned,a.free,e.arena.peak_loaned());
            return Err(FULL)
        }
    };
    slab.writable()[14..14+frame.len()].copy_from_slice(frame);
    // The immediate driver turn already owns its slots. Do not sample a
    // second M1 queue clock in the middle of sealing this original batch.
    let now=turn.ready_at();
    let (pn,seq,used)=if padding==0{
        e.owner.seal_fec2_product_one(slab,frame.len(),kind,budget,0,epoch,now)
    }else{
        e.owner.seal_fec2_product_one_padded(
            slab,frame.len(),kind,budget,0,epoch,now,padding
        )
    }.map_err(|_|BAD_STAGE)?;
    Ok((used,seq,pn))
}
pub(super) fn open_symbol(
    r:&Registry,h:u64,epoch:[u8;16],luid:u64,ifindex:u32,
    seq:u32,wire:&[u8],
)->Result<Vec<WbdWindowsFec2FirstDeliveryV4>,i32>{
    let lane=r.entries.get(&h).ok_or(UNKNOWN)?;
    let mut e=lane.lock().map_err(|_|BAD_STAGE)?;
    open_symbol_entry(&mut e,epoch,luid,ifindex,seq,wire)
}
pub(super) fn open_symbol_entry(e:&mut Entry,epoch:[u8;16],luid:u64,ifindex:u32,
    seq:u32,wire:&[u8],
)->Result<Vec<WbdWindowsFec2FirstDeliveryV4>,i32>{
    // Only the legacy ABI needs fixed-size copied delivery records.
    Ok(open_symbol_frames_entry(e,epoch,luid,ifindex,seq,wire)?.into_iter().map(|d|{
        let mut out=WbdWindowsFec2FirstDeliveryV4{
            block_id:d.block_id,index:u32::from(d.index),
            length:d.frame.len() as u32,recovered:u32::from(d.recovered),frame:[0;2048],
        };
        out.frame[..d.frame.len()].copy_from_slice(&d.frame);
        out
    }).collect())
}
pub(super) fn open_symbol_frames_entry(e:&mut Entry,epoch:[u8;16],luid:u64,ifindex:u32,
    seq:u32,wire:&[u8],
)->Result<Vec<FirstDelivery>,i32>{
    if !v3_ready(e,epoch,luid,ifindex)||
       wire.len()<=FIXED_WIRE_OVERHEAD||wire.len()>2048{
       return Err(INVALID)
    }
    if !e.feature7||e.game_group.is_some(){return Err(INVALID)}
    let scope=frame_scope(&e);
    if e.fec2_rx.is_none(){
        let limit=normal_off_windows_budget(&e)?.record_wire_mtu;
        let rx=Fec2LiveRx::from_authenticated_scope(scope,limit).map_err(|_|INVALID)?;
        eprintln!("WBD_FEC_PRODUCT_RX mode=normal active_limit={}",rx.capacity_report().active_limit);
        e.fec2_rx=Some(rx);
    }
    let mut slab=match e.arena.allocate(){
        Ok(v)=>v,
        Err(_)=>{
            let a=e.arena.report();
            eprintln!("WBD_WINDOWS_FEC_ARENA_FULL site=open capacity={} loaned={} free={} peak={}",e.arena.capacity(),a.loaned,a.free,e.arena.peak_loaned());
            return Err(FULL)
        }
    };
    slab.writable()[..wire.len()].copy_from_slice(wire);
    let unfolded=m0_tcp_unwrap(&e,seq,wire.len())?;
    // Linux M1 uses a single monotonic timestamp for offer and drain.
    // The Windows FEC2 path formerly offered at zero, then drained at a
    // clock advanced during TLS/NPF setup, expiring genuine new frames.
    let now=m2_clock();
    e.owner.offer_after_active(slab,0..wire.len(),unfolded,now)
        .map_err(|_|INVALID)?;
    let mut result=Vec::new();
    let mut failed=false;
    let mut unique_data_pn=None;
    let mut unique_source_pn=None;
    let mut unique_receipt=None;
    // Split the actual Entry fields, not the MutexGuard deref, so Rust
    // guarantees one unique RX owner and distinct bounded RS16 decoder.
    let entry:&mut Entry=e;
    let decoder=entry.fec2_rx.as_mut().ok_or(BAD_STAGE)?;
    let rx_storage=std::mem::take(&mut entry.rx_scratch);
    let draining=entry.owner.drain_windows_authenticated_fec2(
        now,rx_storage,|pn,kind,plain|{
            unique_data_pn=Some(pn); // legacy per-record feedback only
            if kind==2{unique_source_pn=Some(pn)}
            match decoder.accept_authenticated(scope,kind,plain,now){
                Ok(deliveries)=>{
                    if deliveries.len()>16||deliveries.iter().any(|d|d.frame.len()>2048){
                        failed=true;
                    }else{
                        // drain admits one record; retain the decoder's
                        // already-owned first delivery vector.
                        result=deliveries;
                    }
                },
                Err(_)=>failed=true,
            }
        },|pn,receipt|{unique_receipt=Some((pn,receipt))}
    );
    let (storage,report)=match draining{
        Ok(v)=>v,
        Err((_,scratch))=>{entry.rx_scratch=scratch;return Err(BAD_STAGE)}
    };
    entry.rx_scratch=storage;
    // The original opener already authenticated and replay-admitted
    // the unique source PN. FEC can refuse a second business delivery
    // after recovery, without making that real outer source disappear.
    if report.rejected==0&&report.link_ready==1&&report.control_ready==0{
        if let (Some(source),Some(m))=(unique_source_pn,e.m2.as_mut()){
            if m.auto_low_rate_mode{
                m.quality_receive.on_unique_data(RecordPn(source),false);
            }
        }
    }
    if failed||report.rejected!=0||
        report.link_ready.saturating_add(report.control_ready)!=1 {
        return Err(INVALID)
    }
    if let Some((pn,control))=unique_receipt{
        if e.m2.is_some(){m2_authenticated_kind1_entry(e,pn,&control)?;}
        else{return Err(BAD_STAGE)}
    }
    if let Some(pn)=unique_data_pn{
        if let Some(m)=e.m2.as_mut(){
            // Keep Health/first business delivery semantics unchanged.
            if result.is_empty(){m.health.on_authenticated_control(m2_clock().0)}
            else{m.health.on_authenticated_business(m2_clock().0)}
        }
    }
    e.rx_unwrapped_high=e.rx_unwrapped_high.max(unfolded+wire.len() as u64);
    Ok(result)
}
// The exact shared RS16 encoder is used for Windows parity; NO parallel
// Go/C-ABI Reed-Solomon implementation or fake M2 policy ACK. Caller must
// hold the original authenticated current Rust feature7 owner and real
// process-created Wintun interface. This returns only an UNSEALED repair
// symbol. Production caller must M3-seal it as kind3 with a fresh PN.
fn encode_repair_entry(
    e:&Entry,epoch:[u8;16],luid:u64,ifindex:u32,
    block_id:u64,profile:u32,row:u32,frames:&[&[u8]],out:&mut [u8],
)->Result<(usize,fec_v2::BackendUsed),i32>{
    use wbd_codec::fec_v2::{Rs16,Profile,BackendChoice};
    if !v3_ready(e,epoch,luid,ifindex)||!e.feature7||
        e.game_group.is_some()||block_id==0||
        !(1..=16).contains(&frames.len())||profile>6||row>=16 {
        return Err(INVALID)
    }
    let budget=normal_off_windows_budget(e)?.record_payload_mtu;
    let policy=Profile::ALL[profile as usize];
    let original_max=wbd_codec::fec_v2::max_original_for_record_budget(budget)
        .map_err(|_|INVALID)?;
    if frames.iter().any(|frame|frame.len()<20||
        frame.len()>original_max||frame[0]>>4!=4||frame[0]&15<5){
        return Err(INVALID)
    }
    let required=12usize+2usize+frames.iter().map(|f|f.len()).max().ok_or(INVALID)?;
    if required>budget||out.len()<required{return Err(INVALID)}
    let mut writable=[&mut out[..required]];
    // This is the real authenticated Windows Fixed/Auto FEC2 C ABI path.
    // Prefer linked native ISA-L for eligible source blocks, just like
    // Linux/Go Game; small/k1 blocks retain the existing scalar fallback.
    let used=Rs16::new().encode_into(block_id,frames,policy,row as usize,
        &mut writable,budget,BackendChoice::default()).map_err(|_|INVALID)?;
    Ok((required,used))
}

// Packed separate frame vector: 16 fixed 2048B slots and a separate
// 16-entry length array, no caller-controlled stride/pointer arithmetic.
// 32KiB is bounded and never held beyond this call. The C ABI does not
// accept any key/epoch except the one already stored in Rust by original Go.
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_fec2_encode_repair(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    block_id:u64,profile:u32,row:u32,
    slots:*const u8,lengths:*const u32,k:u32,
    dst:*mut u8,cap:usize,used:*mut usize,
)->i32{
    if slots.is_null()||lengths.is_null()||dst.is_null()||
        used.is_null()||k==0||k>16||cap<34||cap>2048 {
        return INVALID
    }
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    let bytes=unsafe{std::slice::from_raw_parts(slots,k as usize*2048)};
    let sizes=unsafe{std::slice::from_raw_parts(lengths,k as usize)};
    if sizes.iter().any(|&v|v<20||v>2048){return INVALID}
    let frames=bytes.chunks_exact(2048).zip(sizes).map(|(slot,&n)|
        &slot[..n as usize]).collect::<Vec<_>>();
    let dst_start=dst as usize;
    let src_start=slots as usize;
    let sizes_start=lengths as usize;
    if src_start.checked_add(k as usize*2048).is_none_or(|end|
           dst_start<end&&src_start<dst_start.saturating_add(cap))||
       sizes_start.checked_add(k as usize*4).is_none_or(|end|
           dst_start<end&&sizes_start<dst_start.saturating_add(cap)){
       return INVALID
    }
    let lane={
        let Ok(reg)=registry().lock()else{return BAD_STAGE};
        let Some(e)=reg.entries.get(&h)else{return UNKNOWN};
        Arc::clone(e)
    };
    let Ok(e)=lane.lock()else{return BAD_STAGE};
    let output=unsafe{std::slice::from_raw_parts_mut(dst,cap)};
    match encode_repair_entry(&e,epoch,luid,ifindex,block_id,
        profile,row,&frames,output){
        Ok((n,_backend_used))=>{unsafe{used.write(n)};OK},
        Err(err)=>err,
    }
}

fn epoch(ptr:*const u8,len:usize)->Option<[u8;16]>{
    v3_epoch(ptr,len)
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_fec2_seal(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    kind:u32,payload:*const u8,len:usize,out:*mut u8,capacity:usize,
    used:*mut usize,seq:*mut u32,pn:*mut u64,
)->i32{
    if payload.is_null()||out.is_null()||used.is_null()||
       seq.is_null()||pn.is_null()||len<10||len>2048||
       capacity<len+31||capacity>65535||!matches!(kind,2|3){
       return INVALID
    }
    let Some(exact)=epoch(ep,ep_len)else{return INVALID};
    let src=payload as usize;let dst=out as usize;
    if src.checked_add(len).is_none_or(|end|
        dst<end&&src<dst.saturating_add(capacity)){return INVALID}
    let input=unsafe{std::slice::from_raw_parts(payload,len)};
    let buffer=unsafe{std::slice::from_raw_parts_mut(out,capacity)};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match seal_symbol_entry(&mut e,exact,luid,ifindex,kind as u8,input,buffer){
        Ok((n,s,p))=>{unsafe{used.write(n);seq.write(s);pn.write(p)};OK},
        Err(e)=>e,
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v4_fec2_open(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    seq:u32,wire:*const u8,len:usize,
    deliveries:*mut WbdWindowsFec2FirstDeliveryV4,capacity:u32,
    count:*mut u32,
)->i32{
    if wire.is_null()||deliveries.is_null()||count.is_null()||
       len<=FIXED_WIRE_OVERHEAD||len>2048||capacity==0||capacity>16{
       return INVALID
    }
    let Some(exact)=epoch(ep,ep_len)else{return INVALID};
    let input=unsafe{std::slice::from_raw_parts(wire,len)};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(lane)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(lane)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match open_symbol_entry(&mut e,exact,luid,ifindex,seq,input){
        Ok(out) if out.len()<=capacity as usize=>{
            for (i,record) in out.iter().enumerate(){
                unsafe{deliveries.add(i).write(*record)}
            }
            unsafe{count.write(out.len() as u32)}
            OK
        },
        Ok(_)=>INVALID,
        Err(status)=>status,
    }
}


#[repr(C)]
#[derive(Clone,Copy)]
pub struct WindowsFixedParityRow {
    pub used:u32,pub seq:u32,pub pn:u64,pub wire:[u8;2048],
}
#[repr(C)]
#[derive(Clone,Copy)]
pub struct WindowsFixedParityBatch {
    pub count:u32,pub reserved:u32,pub rows:[WindowsFixedParityRow;4],
}
fn empty_parity_row()->WindowsFixedParityRow{
    WindowsFixedParityRow{used:0,seq:0,pn:0,wire:[0;2048]}
}
pub(super) fn stage_fixed_source_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,frame:&[u8],out:&mut [u8]
)->Result<(usize,u32,u64),i32>{
    stage_fixed_source_with(e,epoch,luid,ifindex,frame,out.len(),|e,source|{
        seal_symbol_entry(e,epoch,luid,ifindex,2,source,out)
    })
}
pub(super) fn queue_fixed_source_entry_with_padding(
    e:&mut Entry,epoch:[u8;16],luid:u64,ifindex:u32,frame:&[u8],out_capacity:usize,
    turn:FirstSendTurn,mut propose:impl FnMut(usize)->usize,
)->Result<((usize,u32,u64),usize),i32>{
    let mut padding=0;
    let record=stage_fixed_source_with(e,epoch,luid,ifindex,frame,out_capacity,|e,source|{
        // FEC's immutable original source is already staged. Only the
        // existing authenticated kind2 trailer may consume leftover room.
        // Kind3, FEC symbols and FrozenRecord repair are never padded again.
        padding=propose(source.len()+FIXED_WIRE_OVERHEAD).min(500);
        queue_symbol_entry_with_padding(e,epoch,luid,ifindex,2,source,out_capacity,padding,turn)
    })?;
    Ok((record,padding))
}
fn stage_fixed_source_with(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,frame:&[u8],out_capacity:usize,
    mut stage:impl FnMut(&mut Entry,&[u8])->Result<(usize,u32,u64),i32>
)->Result<(usize,u32,u64),i32>{
    if !v3_ready(e,epoch,luid,ifindex)||!e.feature7||e.m2.is_none()||
        frame.len()<20||frame[0]>>4!=4||frame[0]&15<5{
        return Err(BAD_STAGE)
    }
    let budget=normal_off_windows_budget(e)?;
    if frame.len()>budget.record_payload_mtu.saturating_sub(14)||
        out_capacity<frame.len()+41{return Err(INVALID)}
    // Fallible Arena allocation MUST precede taking the only FEC stream:
    // capacity errors cannot discard profile/revision for this generation.
    let mut input=match e.arena.allocate(){
        Ok(v)=>v,
        Err(_)=>{
            let a=e.arena.report();
            eprintln!("WBD_WINDOWS_FEC_ARENA_FULL site=source capacity={} loaned={} free={} peak={}",e.arena.capacity(),a.loaned,a.free,e.arena.peak_loaned());
            return Err(FULL)
        }
    };
    input.writable()[14..14+frame.len()].copy_from_slice(frame);
    let mut stream=e.fec2_tx.take().ok_or(BAD_STAGE)?;
    // Linux FixedStream is the sole revision source of truth. The old
    // Windows ==1 placeholder silently rejected every Auto/FEC policy
    // transition despite carrying a correctly authenticated ticket.
    let active_revision=stream.revision();
    let mut result=None;
    let mut error=None;
    let offered=stream.offer_source(
        input,14..14+frame.len(),m2_clock(),|ticket,plain|{
            let attempt=(||->Result<(usize,u32,u64),i32>{
                if ticket.revision!=active_revision{return Err(BAD_STAGE)}
                let mut source=[0u8;2048];
                let used=fec_v2::source_into(
                    ticket.block_id,ticket.index,plain,budget.record_payload_mtu,&mut source
                ).map_err(|_|INVALID)?;
                stage(e,&source[..used])
            })();
            match attempt{
                Ok(v)=>{result=Some(v);true},
                Err(err)=>{error=Some(err);false},
            }
        }
    );
    e.fec2_tx=Some(stream);
    if let Some(err)=error{return Err(err)}
    let accepted=offered.map_err(|_|BAD_STAGE)?;
    if !accepted.source_enqueued{return Err(BAD_STAGE)}
    result.ok_or(BAD_STAGE)
}
pub(super) fn stage_fixed_parity_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32
)->Result<WindowsFixedParityBatch,i32>{
    stage_fixed_parity_entry_with_policy(e,epoch,luid,ifindex,true)
}

pub(super) fn stage_fixed_parity_entry_with_policy(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,deadline_only:bool
)->Result<WindowsFixedParityBatch,i32>{
    stage_fixed_parity_entry_tagged(e,epoch,luid,ifindex,deadline_only).map(|(batch,_)|batch)
}
// Native-only metadata, not part of the frozen Windows FFI batch layout.
pub(super) fn stage_fixed_parity_entry_tagged(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,deadline_only:bool
)->Result<(WindowsFixedParityBatch,u8),i32>{
    use crate::v4_fixed_stream::DriverProof;
    if !v3_ready(e,epoch,luid,ifindex)||!e.feature7||e.m2.is_none(){
        return Err(BAD_STAGE)
    }
    let mut stream=e.fec2_tx.take().ok_or(BAD_STAGE)?;
    let active_revision=stream.revision();
    let previous_revision=stream.prior_parity_revision();
    let mut out=WindowsFixedParityBatch{
        count:0,reserved:0,rows:[empty_parity_row();4],
    };
    let mut err=None;let mut extra_mask=0u8;
    let pipeline=stream.pipeline_enabled();
    let mut stage=|parity:&[u8],_block:u64,row:u8,revision:wbd_types::ConfigRevision|{
        let extra=row&0x80!=0;let row=row&0x7f;
        if (revision!=active_revision&&Some(revision)!=previous_revision)
            || out.count>=4||usize::from(row)>=fec_v2::MAX_R{
            if !extra{err=Some(BAD_STAGE);}return DriverProof::NotSent
        }
        let item=&mut out.rows[out.count as usize];
        match seal_symbol_entry(e,epoch,luid,ifindex,3,parity,&mut item.wire){
            Ok((used,seq,pn))=>{
                item.used=used as u32;item.seq=seq;item.pn=pn;
                if extra{extra_mask|=1u8<<out.count;}
                out.count+=1;DriverProof::Staged
            }
            Err(code)=>{if !extra{err=Some(code);}DriverProof::NotSent}
        }
    };
    let result=if pipeline{
        stream.poll_pipeline_rows(m2_clock(),4,deadline_only,&mut stage).map(|_|())
    }else{
        stream.poll_parity(m2_clock(),&mut stage).map(|_|())
    };
    e.fec2_tx=Some(stream);
    if let Some(code)=err{return Err(code)}
    result.map_err(|_|BAD_STAGE)?;
    Ok((out,extra_mask))
}
// Original-Go TLS-bound initial Fixed/Auto profile. Linux's exact
// FixedStream starts at revision1 with an explicitly selected profile.
// No source, staged ciphertext, M2 feedback, or parity may exist yet.
fn fixed_initial_profile_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,profile:u8)->Result<(),i32>{
    if profile>6{return Err(INVALID)}
    if !v3_ready(e,epoch,luid,ifindex)||!e.feature7||
        e.game_group.is_some(){return Err(BAD_STAGE)}
    let m=e.m2.as_ref().ok_or(BAD_STAGE)?;
    if !m.pending.is_empty()||m.shadow.outstanding()!=0||
        m.feedback_pending.is_some()||m.fec_copied_source!=0||
        m.fec_copied_parity!=0||m.fec_reverse_reports!=0{
        return Err(BAD_STAGE)
    }
    let tx=e.fec2_tx.as_ref().ok_or(BAD_STAGE)?;
    if tx.revision().0!=1||tx.next_deadline().is_some()||
       tx.report().outstanding_jobs!=0{return Err(BAD_STAGE)}
    let budget=normal_off_windows_budget(e)?;
    let new=crate::v4_fixed_stream::FixedStream::new(
        profile,1,budget.record_payload_mtu
    ).ok_or(BAD_STAGE)?;
    if let Some(mut old)=e.fec2_tx.replace(new){old.stop()}
    Ok(())
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v8_fixed_select_initial(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    profile:u32,
)->i32{
    if profile>6{return INVALID}
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    let entry={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(entry)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(entry)
    };
    let Ok(mut e)=entry.lock()else{return BAD_STAGE};
    match fixed_initial_profile_entry(&mut e,epoch,luid,ifindex,profile as u8){
        Ok(())=>OK,Err(code)=>code,
    }
}
// Same Linux FixedStream quiescent profile/revision transition, scoped to
// the original Go-credential-TLS Rust generation and the original M4
// Wintun hold. Does NOT grant Windows product mode/GUI Applied. A new
// revision must produce fresh kernel-copy source/parity and mature M2
// evidence; old revision counters cannot qualify the new one.
pub(super) fn fixed_change_revision_entry(e:&mut Entry,epoch:[u8;16],luid:u64,
    ifindex:u32,profile:u8,revision:u64)->Result<(),i32>{
    if profile>6||revision==0{return Err(INVALID)}
    if !v3_ready(e,epoch,luid,ifindex)||!e.feature7||
        e.game_group.is_some()||e.m2.is_none(){return Err(BAD_STAGE)}
    let now=m2_clock();
    let route=e.m2.as_ref().ok_or(BAD_STAGE)?.route;
    let fresh=wbd_recovery::MatureFirstSend::new(
        route,wbd_recovery::MaturityConfig{max_live_data:524_288},now
    ).map_err(|_|BAD_STAGE)?;
    e.fec2_tx.as_mut().ok_or(BAD_STAGE)?
        .quiescent_change(profile,revision,now)
        .map_err(|err|match err{
            crate::v4_fixed_stream::StreamError::StaleRevision |
            crate::v4_fixed_stream::StreamError::Invalid=>INVALID,
            _=>BAD_STAGE,
        })?;
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    m.mature=Some(fresh);
    m.fec_copied_source=0;
    m.fec_copied_parity=0;
    m.auto_reverse_base=m.auto_reverse_base
        .saturating_add(m.fec_reverse_reports);
    m.fec_reverse_reports=0;
    m.fec_positive_2s=0;
    m.fec_covered_2s=0;
    m.fec_censored=false;
    m.fec_last_capacity_at=None;
    if let Some(actor)=e.auto_actor.as_mut(){
        // Only external original-TLS operator revisions resync the actor;
        // native actor temporarily takes itself out during committed stage.
        actor.resync(profile,revision,now.0);
    }
    Ok(())
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v8_fixed_change_revision(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    profile:u32,revision:u64,
)->i32{
    if profile>6||revision==0{return INVALID}
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    let entry={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(entry)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(entry)
    };
    let Ok(mut e)=entry.lock()else{return BAD_STAGE};
    match fixed_change_revision_entry(&mut e,epoch,luid,ifindex,
        profile as u8,revision){
        Ok(())=>OK,Err(code)=>code,
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v8_fixed_stage_source(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    plain:*const u8,n:usize,out:*mut u8,cap:usize,
    used:*mut usize,seq:*mut u32,pn:*mut u64
)->i32{
    if plain.is_null()||out.is_null()||used.is_null()||seq.is_null()||
        pn.is_null()||n<20||n>2048||cap<n+41||cap>2048{return INVALID}
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    if (plain as usize).checked_add(n).is_none_or(|end|
        (out as usize)<end&&(plain as usize)<(out as usize).saturating_add(cap)){
        return INVALID
    }
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(entry)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(entry)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    let src=unsafe{std::slice::from_raw_parts(plain,n)};
    let output=unsafe{std::slice::from_raw_parts_mut(out,cap)};
    match stage_fixed_source_entry(&mut e,epoch,luid,ifindex,src,output){
        Ok((length,s,p))=>{unsafe{used.write(length);seq.write(s);pn.write(p)};OK},
        Err(code)=>code,
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v8_fixed_parity_due(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    out:*mut WindowsFixedParityBatch,size:u32
)->i32{
    if out.is_null()||size!=std::mem::size_of::<WindowsFixedParityBatch>() as u32{
        return INVALID
    }
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(entry)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(entry)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    match stage_fixed_parity_entry(&mut e,epoch,luid,ifindex){
        Ok(value)=>{unsafe{out.write(value)};OK},Err(code)=>code
    }
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v8_fixed_parity_result(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    copied:u32,not_sent:u32,uncertain:u32
)->i32{
    if copied+not_sent+uncertain==0||copied+not_sent+uncertain>4{
        return INVALID
    }
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(entry)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(entry)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    if !v3_ready(&e,epoch,luid,ifindex)||!e.feature7{return BAD_STAGE}
    let Some(ref mut tx)=e.fec2_tx else{return BAD_STAGE};
    if tx.settle_staged(copied as u8,not_sent as u8,uncertain as u8).is_err(){
        return BAD_STAGE
    }
    if copied>0{
        let Some(ref mut m)=e.m2 else{return BAD_STAGE};
        m.fec_copied_parity=m.fec_copied_parity.saturating_add(copied as u64);
    }
    OK
}
// Exact Linux Auto 30-field native M2 quality layout, not a second
// Windows loss estimator. Only mature original first-send M2 observations
// and actual-k completed FEC2 groups enter these cumulative counters.
fn accumulate_original_auto_quality(
    m:&mut WindowsOriginalM2,poll:wbd_recovery::MaturityPoll,
    capacity_censored:u64,
){
    for (part,window) in [poll.window_2s,poll.window_8s].iter().enumerate(){
        let offset=part*5;
        for (i,value) in [
            window.first_sent,window.unambiguous_positive,
            window.covered_missing,window.repaired_or_ambiguous,
            window.uncovered,
        ].iter().enumerate(){
            m.auto_quality[offset+i]=m.auto_quality[offset+i].saturating_add(*value);
        }
    }
    m.auto_quality[10]=m.auto_reverse_base
        .saturating_add(m.fec_reverse_reports);
    m.auto_quality[11]=m.auto_quality[11].max(capacity_censored);
    m.auto_quality[12]=m.auto_quality[12].saturating_add(
        poll.window_8s.positive_confirmation_lag_ns);
    m.auto_quality[13]=m.auto_quality[13].saturating_add(
        poll.window_8s.positive_confirmation_samples);
}

fn original_m2_recent_capacity(at:Option<MonoNs>,now:MonoNs)->bool{
    // Affected 8-second quality cohorts remain UNKNOWN. Once they mature,
    // a later clean window can qualify without erasing cumulative censorship.
    at.is_some_and(|at|now.0.saturating_sub(at.0)<8_000_000_000)
}

// One Linux MatureFirstSend expiry batch is 64 independent deadlines, but
// each real M4 DATA needs TWO: 2s and 8s. Windows' 100ms readback previously
// consumed only 64 per tick (<=320 DATA/s); real Npcap had >660 DATA/s.
// Reuse the SAME mature owner and its 64-entry bounded batch until the
// already-due records are exhausted. No Go timer/FEC estimator, shadow
// resampling, 512-source threshold or native kernel result is changed.
fn drain_original_auto_mature_due(
    m:&mut WindowsOriginalM2,now:MonoNs,
)->Result<(),i32>{
    // Low-rate Auto no longer depends on per-record M2 maturity. Its slow
    // cohort advances only from independently matched, mature v2 summaries.
    if m.auto_low_rate_mode{
        while m.quality_slow_due.front().is_some_and(|x|x.0<=now.0){
            let (_,bounds)=m.quality_slow_due.pop_front().ok_or(BAD_STAGE)?;
            let values=[u64::from(bounds.first),
                u64::from(bounds.first-bounds.upper),
                u64::from(bounds.lower),u64::from(bounds.upper-bounds.lower),0];
            for (i,value) in values.into_iter().enumerate(){
                m.auto_quality[5+i]=m.auto_quality[5+i].saturating_add(value);
            }
        }
        return Ok(())
    }
    // Every call is one time/budget-limited owner turn. No long historical
    // drain can hold the Entry mutex while incoming DATA waits.
    let started=Instant::now();
    let mut handled=0usize;
    loop {
        if handled>=256 || started.elapsed()>=std::time::Duration::from_micros(200) {
            return Ok(());
        }
        let (poll,capacity_censored)={
            let mature=m.mature.as_mut().ok_or(BAD_STAGE)?;
            let poll=mature.on_due(now).map_err(|_|BAD_STAGE)?;
            let capacity_censored=mature.counters().capacity_censored;
            (poll,capacity_censored)
        };
        m.fec_positive_2s=m.fec_positive_2s.saturating_add(
            poll.window_2s.unambiguous_positive);
        m.fec_covered_2s=m.fec_covered_2s.saturating_add(
            poll.window_2s.covered());
        // MatureFirstSend reports cumulative capacity forever. Keep the
        // count cumulative for source-backed Auto history, but gate current
        // Fixed quality only during its actual 8s uncertain cohort.
        if capacity_censored>m.auto_quality[11]{
            m.fec_last_capacity_at=Some(now);
        }
        let has_due=poll.next_deadline.is_some_and(|deadline|deadline.0<=now.0);
        let progressed=poll.processed>0;
        handled=handled.saturating_add(poll.processed);
        accumulate_original_auto_quality(m,poll,capacity_censored);
        if !has_due{return Ok(())}
        if !progressed{return Err(BAD_STAGE)}
    }
}
// The same 30 genuine M2 native readback fields feed the TX-local Rust
// Auto actor. Fixed/Auto only; one bounded maturity turn, no Go quality
// decision, invented loss or per-source quality sampling.
pub(super) fn native_auto_quality_entry(
    e:&mut Entry,now:MonoNs,
)->Result<[u64;30],i32>{
    if !e.feature7||e.game_group.is_some()||e.m2.is_none(){return Err(BAD_STAGE)}
    let histogram={
        let tx=e.fec2_tx.as_ref().ok_or(BAD_STAGE)?;
        let report=tx.report();
        let mut h=[0u64;16];
        for (i,slot) in h.iter_mut().enumerate(){
            for class in report.classes{
                *slot=slot.saturating_add(class.k_hist[i+1]);
            }
        }
        h
    };
    let m=e.m2.as_mut().ok_or(BAD_STAGE)?;
    drain_original_auto_mature_due(m,now)?;
    for (i,k) in histogram.into_iter().enumerate(){m.auto_quality[14+i]=k;}
    Ok(m.auto_quality)
}
#[repr(C)]
pub struct WindowsFEC2AutoQuality {
    pub version:u32,pub size:u32,pub revision:u64,
    pub counters:[u64;30],
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v8_fec2_auto_quality(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    out:*mut WindowsFEC2AutoQuality,size:u32,
)->i32{
    if out.is_null()||size!=std::mem::size_of::<WindowsFEC2AutoQuality>() as u32{
        return INVALID
    }
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    let entry={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(entry)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(entry)
    };
    let Ok(mut e)=entry.lock()else{return BAD_STAGE};
    if !v3_ready(&e,epoch,luid,ifindex)||!e.feature7||e.game_group.is_some(){
        return BAD_STAGE
    }
    let (revision,histogram)={
        let Some(tx)=e.fec2_tx.as_ref()else{return BAD_STAGE};
        let report=tx.report();
        let mut h=[0u64;16];
        for (i,slot) in h.iter_mut().enumerate(){
            for class in report.classes {
                *slot=slot.saturating_add(class.k_hist[i+1]);
            }
        }
        (tx.revision().0,h)
    };
    let Some(m)=e.m2.as_mut()else{return BAD_STAGE};
    if drain_original_auto_mature_due(m,m2_clock()).is_err(){return BAD_STAGE}
    for (i,k) in histogram.into_iter().enumerate(){
        m.auto_quality[14+i]=k;
    }
    unsafe{out.write(WindowsFEC2AutoQuality{
        version:1,size,revision,counters:m.auto_quality,
    })};OK
}
#[repr(C)]
pub struct WindowsFixedMatureReadback {
    pub version:u32,pub size:u32,pub applied:u32,pub censored:u32,
    // Actual local FixedStream installation; no mature Quality required.
    pub profile:u32,pub reserved:u32,pub revision:u64,
    pub copied_source:u64,pub copied_parity:u64,
    pub reverse_reports:u64,pub positive_2s:u64,pub covered_2s:u64,
}
#[no_mangle]
pub unsafe extern "C" fn wbd_m0_win_owner_v8_fixed_mature_readback(
    h:u64,ep:*const u8,ep_len:usize,luid:u64,ifindex:u32,
    out:*mut WindowsFixedMatureReadback,size:u32
)->i32{
    if out.is_null()||size!=std::mem::size_of::<WindowsFixedMatureReadback>() as u32{
        return INVALID
    }
    let Some(epoch)=v3_epoch(ep,ep_len)else{return INVALID};
    let lane={
        let Ok(r)=registry().lock()else{return BAD_STAGE};
        let Some(entry)=r.entries.get(&h)else{return UNKNOWN};
        Arc::clone(entry)
    };
    let Ok(mut e)=lane.lock()else{return BAD_STAGE};
    if !v3_ready(&e,epoch,luid,ifindex)||!e.feature7{return BAD_STAGE}
    // Fixed Applied is a local owner installation fact; old mature
    // Receipt counters are separate diagnostics and cannot gate config.
    let tx=e.fec2_tx.as_ref();
    let applied=tx.is_some_and(|tx|tx.revision().0>0);
    let profile=tx.map_or(0,|tx|u32::from(tx.profile_index()));
    let revision=tx.map_or(0,|tx|tx.revision().0);
    let Some(m)=e.m2.as_ref()else{return BAD_STAGE};
    let censored=m.fec_censored||original_m2_recent_capacity(
        m.fec_last_capacity_at,m2_clock());
    unsafe{out.write(WindowsFixedMatureReadback{
        version:1,size,applied:u32::from(applied),
        censored:u32::from(censored),profile,reserved:0,revision,
        copied_source:m.fec_copied_source,copied_parity:m.fec_copied_parity,
        reverse_reports:m.fec_reverse_reports,positive_2s:m.fec_positive_2s,
        covered_2s:m.fec_covered_2s,
    })};OK
}

#[cfg(test)]
mod tests{
    use super::*;
    use wbd_codec::fec_v2::{Rs16,Profile,BackendChoice};
    fn cold(server:bool)->[u8;COLD_V4_LEN]{
        let mut a=[0;COLD_V4_LEN];
        a[..4].copy_from_slice(b"WBCO");
        a[4..6].copy_from_slice(&1u16.to_be_bytes());
        a[6..8].copy_from_slice(&(COLD_V4_LEN as u16).to_be_bytes());
        a[8]=u8::from(server);a[9]=1;a[10]=1;
        a[12..28].fill(1);a[28..44].fill(2);a[44..60].fill(3);
        a[60..62].copy_from_slice(&1400u16.to_be_bytes());
        a[62..64].copy_from_slice(&1400u16.to_be_bytes());
        a[64..96].fill(4);a[96..172].fill(5);a[172..].fill(6);a
    }
    fn cmd()->[u8;HANDOFF_V1_LEN]{
        let mut a=[0;HANDOFF_V1_LEN];
        a[..4].copy_from_slice(b"WBGH");
        a[4..6].copy_from_slice(&2u16.to_be_bytes());
        a[6..8].copy_from_slice(&(HANDOFF_V1_LEN as u16).to_be_bytes());
        a[8..12].copy_from_slice(&[10,25,0,2]);a[12..16].copy_from_slice(&[10,25,0,1]);
        a[16..18].copy_from_slice(&41001u16.to_be_bytes());
        a[18..20].copy_from_slice(&443u16.to_be_bytes());
        a[20..24].copy_from_slice(&500u32.to_be_bytes());
        a[24..26].copy_from_slice(&1360u16.to_be_bytes());a[26]=1;
        a[27..29].copy_from_slice(&7u16.to_be_bytes());a
    }
    fn setup(r:&mut Registry,server:bool,luid:u64,index:u32)->u64{
        let h=allocate(r,&cold(server),&cmd(),server).unwrap();
        assert_eq!(commit(r,h,0,0,600),OK);
        assert_eq!(bind_wintun(r,h,[2;16],luid,index),OK);
        assert!(set_path_mtu(r,h,[2;16],luid,index,1400).is_ok());
        h
    }
    fn data(byte:u8)->Vec<u8>{
        let mut p=vec![0u8;40];p[0]=0x45;p[2..4].copy_from_slice(&40u16.to_be_bytes());
        p[8]=64;p[9]=17;p[20..].fill(byte);p
    }
    fn send(r:&mut Registry,h:u64,luid:u64,ifindex:u32,kind:u8,plain:&[u8])
        ->(Vec<u8>,u32,u64){
        let mut out=[0u8;800];
        let (n,seq,pn)=seal_symbol(r,h,[2;16],luid,ifindex,kind,plain,&mut out)
            .expect("genuine original Rust M1 immutable M3 FEC AEAD");
        (out[..n].to_vec(),seq,pn)
    }
    #[test]
    fn m0_windows_original_fixed_auto_fec2_default_linked_native_isal(){
        // Original protected Windows feature7 owner, not a naked codec:
        // actual parity bytes must match scalar; native must REALLY run
        // for k=2 and a 160B payload when linked in the product build.
        let mut r=Registry{generation:989,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=setup(&mut r,false,997,99);
        let ep=[2;16];
        let mut a=vec![0u8;160];
        a[0]=0x45;a[2..4].copy_from_slice(&160u16.to_be_bytes());
        a[8]=64;a[9]=17;a[20..].fill(0x12);
        let mut b=a.clone();b[20..].fill(0x34);
        let budget=normal_off_windows_budget(&r.entries[&h].lock().unwrap())
            .unwrap().record_payload_mtu;
        // All seven original Normal Fixed/Auto strength grades enter the
        // SAME authenticated Windows owner C ABI path, not a codec-only
        // oracle. Proven original product record bytes are unchanged.
        for (grade,profile) in fec_v2::Profile::ALL.into_iter().enumerate(){
            let mut actual=[0u8;256];
            let block_id=1u64+grade as u64;
            let (n,backend)={
                let e=r.entries[&h].lock().unwrap();
                encode_repair_entry(&e,ep,997,99,block_id,grade as u32,0,
                    &[a.as_slice(),b.as_slice()],&mut actual).unwrap()
            };
            let oracle=wbd_codec::fec_v2::Rs16::new().encode_owned(
                block_id,&[a.as_slice(),b.as_slice()],
                profile,0,1,budget,
                fec_v2::BackendChoice::Scalar).unwrap();
            assert_eq!(n,174);
            assert_eq!(&actual[..n],oracle.0[0].as_slice(),
                "ISA-L repair changed source byte grade={grade}");
            #[cfg(feature="native_fec_acceleration")]
            {
                assert_eq!(backend,fec_v2::BackendUsed::NativeIsaL,
                    "linked Windows release must execute native ISA-L grade={grade}");
                eprintln!("M0_PLAN028_H1409_WIN_REAL_OWNER_NATIVE_PROFILE grade={} name={} k=2 frame_len=160 native=1 scalar_match=1",
                    grade,profile.name());
            }
            #[cfg(not(feature="native_fec_acceleration"))]
            assert_eq!(backend,fec_v2::BackendUsed::Scalar,
                "portable build is not native product qualification");
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,997,99),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

    #[test]
    fn m0_windows_auto_capacity_unknown_is_recent_only_without_lying_about_history(){
        let before=Some(MonoNs(2_000_000_000));
        assert!(!original_m2_recent_capacity(None,MonoNs(3_000_000_000)));
        assert!(original_m2_recent_capacity(before,MonoNs(9_999_999_999)));
        assert!(!original_m2_recent_capacity(before,MonoNs(10_000_000_000)));
        // A future timestamp is never proof that capacity censorship expired.
        assert!(original_m2_recent_capacity(before,MonoNs(1_000_000_000)));
    }
    #[test]
    fn m0_windows_native_fec2_original_owner_aead_first_delivery_rs16_and_stop_after_long_gap(){
        let mut r=Registry{generation:1,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let client=setup(&mut r,false,101,11);
        let server=setup(&mut r,true,102,12);
        let budget=normal_off_windows_budget(&r.entries[&client].lock().unwrap()).unwrap();
        let mut frame=data(7);
        frame.resize(1250,7);
        frame[2..4].copy_from_slice(&1250u16.to_be_bytes());
        let mut wire=[0u8;2048];
        let mut last=(0usize,0u32,0u64);
        // Real sequential M1/M3 records; withhold the middle records.
        for block in 1..=3500u64{
            let plain=fec_v2::source_owned(block,0,&frame,budget.record_payload_mtu).unwrap();
            last=seal_symbol(&mut r,client,[2;16],101,11,2,&plain,&mut wire).unwrap();
            if block==1{
                let got=open_symbol(&mut r,server,[2;16],102,12,last.1,&wire[..last.0]).unwrap();
                assert_eq!(got.len(),1);
                assert_eq!(&got[0].frame[..got[0].length as usize],frame.as_slice());
            }
        }
        let (n,seq,_)=last;
        let anchor=r.entries[&server].lock().unwrap().rx_unwrapped_high;
        assert!(u64::from(seq)>anchor+4*1024*1024);
        let mut corrupt=wire;
        corrupt[n-1]^=1;
        assert!(open_symbol(&mut r,server,[2;16],102,12,seq,&corrupt[..n]).is_err());
        assert_eq!(r.entries[&server].lock().unwrap().rx_unwrapped_high,anchor);
        let got=open_symbol(&mut r,server,[2;16],102,12,seq,&wire[..n]).unwrap();
        assert_eq!(got.len(),1);
        assert_eq!(&got[0].frame[..got[0].length as usize],frame.as_slice());
        assert_eq!(r.entries[&server].lock().unwrap().rx_unwrapped_high,u64::from(seq)+n as u64);
        assert!(open_symbol(&mut r,server,[2;16],102,12,seq,&wire[..n]).is_err());
        assert_eq!(quiesce_wintun(&mut r,client,[2;16],101,11),OK);
        assert_eq!(quiesce_wintun(&mut r,server,[2;16],102,12),OK);
        assert_eq!(stop(&mut r,client),OK);
        assert_eq!(stop(&mut r,server),OK);
    }
    #[test]
    fn m0_windows_native_fec2_original_owner_aead_first_delivery_rs16_and_stop(){
        let mut r=Registry{
            generation:1,entries:BTreeMap::new(),game_groups:BTreeMap::new(),
        };
        let client=setup(&mut r,false,101,11);
        let server=setup(&mut r,true,102,12);
        let budget=normal_off_windows_budget(&r.entries[&client].lock().unwrap()).unwrap();
        let a=data(1);let b=data(2);
        let source=fec_v2::source_owned(1,0,&a,budget.record_payload_mtu).unwrap();
        assert_eq!(seal_symbol(&mut r,client,[9;16],101,11,2,&source,&mut [0;800]),
            Err(INVALID));
        assert_eq!(seal_symbol(&mut r,client,[2;16],101,11,1,&source,&mut [0;800]),
            Err(INVALID));
        let (wire,seq,pn)=send(&mut r,client,101,11,2,&source);
        assert_eq!(pn,0);
        // The public Windows runner spends real seconds on WSL2, original
        // credential TLS, Npcap and Wintun before the first reverse DATA.
        // A fresh authentic M1 RX queue offer must not inherit startup age.
        let _=m2_clock();
        std::thread::sleep(std::time::Duration::from_millis(2200));
        let delivered=open_symbol(&mut r,server,[2;16],102,12,seq,&wire).unwrap();
        assert_eq!(delivered.len(),1);
        assert_eq!(&delivered[0].frame[..delivered[0].length as usize],a.as_slice());
        assert_eq!(delivered[0].recovered,0);
        assert!(open_symbol(&mut r,server,[2;16],102,12,seq,&wire).is_err());
        let s1=fec_v2::source_owned(2,1,&b,budget.record_payload_mtu).unwrap();
        let (wire1,seq1,_)=send(&mut r,client,101,11,2,&s1);
        let actual=open_symbol(&mut r,server,[2;16],102,12,seq1,&wire1).unwrap();
        assert_eq!(actual.len(),1);
        assert_eq!(&actual[0].frame[..actual[0].length as usize],b.as_slice());
        let codec=Rs16::new();
        let (repair,_)=codec.encode_owned(2,&[&a,&b],Profile::Strong,0,1,
            budget.record_payload_mtu,BackendChoice::Scalar).unwrap();
        let (sealed,repair_seq,_)=send(&mut r,client,101,11,3,&repair[0]);
        let recovered=open_symbol(&mut r,server,[2;16],102,12,repair_seq,&sealed).unwrap();
        assert_eq!(recovered.len(),1);
        assert_eq!(&recovered[0].frame[..recovered[0].length as usize],a.as_slice());
        assert_eq!(recovered[0].recovered,1);
        // A genuinely fresh authenticated outer source for an already
        // recovered symbol must be observed by Auto, without redelivering it.
        let late_source=fec_v2::source_owned(2,0,&a,budget.record_payload_mtu).unwrap();
        let (late_wire,late_seq,late_pn)=send(&mut r,client,101,11,2,&late_source);
        let key={
            let mut owner=r.entries[&server].lock().unwrap();
            // Cold owner setup did not initialize the existing lane owner.
            m2_arm_entry(&mut owner,[2;16],102,12).unwrap();
            let now=m2_clock();
            let m=owner.m2.as_mut().unwrap();
            m.auto_low_rate_mode=true;
            let key=WindowKey{lane:m.route.outbound_lane(),epoch:[2;16],
                direction:WireDirection::ClientToServer,id:1,
                first:RecordPn(late_pn),last:RecordPn(late_pn)};
            m.quality_receive.arm(key,now,true).unwrap();
            key
        };
        assert!(open_symbol(&mut r,server,[2;16],102,12,late_seq,&late_wire).is_err());
        // The same ciphertext must not contribute another unique source.
        assert!(open_symbol(&mut r,server,[2;16],102,12,late_seq,&late_wire).is_err());
        {
            let mut owner=r.entries[&server].lock().unwrap();
            let m=owner.m2.as_mut().unwrap();
            let closed=m2_clock();
            m.quality_receive.close_announced(key,closed,1,true,false).unwrap();
            let report=m.quality_receive.report_wire(key,MonoNs(closed.0+3_000_000_000)).unwrap();
            assert_eq!(report.received_unique,1);
        }
        let mut corrupt=sealed;*corrupt.last_mut().unwrap()^=1;
        assert!(open_symbol(&mut r,server,[2;16],102,12,repair_seq+128,&corrupt).is_err());
        assert_eq!(quiesce_wintun(&mut r,client,[2;16],101,11),OK);
        assert_eq!(quiesce_wintun(&mut r,server,[2;16],102,12),OK);
        assert_eq!(stop(&mut r,client),OK);
        assert_eq!(stop(&mut r,server),OK);
        assert_eq!(release(&mut r,client),OK);
        assert_eq!(release(&mut r,server),OK);
        assert_eq!(PRODUCT_APPLIED,0);
    }
    #[test]
    fn m0_windows_shared_rs16_original_owner_encode_repair_recovers_missing_source(){
        let mut registry=Registry{
            generation:1,entries:BTreeMap::new(),game_groups:BTreeMap::new(),
        };
        let c=setup(&mut registry,false,401,41);
        let peer=setup(&mut registry,true,402,42);
        let a=data(0x11);
        let mut b=data(0x22);b.extend(vec![0x23;130]);
        let b_len=b.len() as u16;
        b[2..4].copy_from_slice(&b_len.to_be_bytes());
        let budget=normal_off_windows_budget(
            &registry.entries[&c].lock().unwrap()).unwrap();
        let source=fec_v2::source_owned(88,0,&a,budget.record_payload_mtu).unwrap();
        let (record,seq,_)=send(&mut registry,c,401,41,2,&source);
        let first=open_symbol(&mut registry,peer,[2;16],402,42,seq,&record).unwrap();
        assert_eq!(first.len(),1);
        assert_eq!(first[0].recovered,0);
        let frames=[a.as_slice(),b.as_slice()];
        let mut symbol=[0u8;2048];
        let (count,backend)={
            let entry=registry.entries[&c].lock().unwrap();
            assert_eq!(encode_repair_entry(&entry,[3;16],401,41,
                88,3,0,&frames,&mut symbol),Err(INVALID));
            assert_eq!(encode_repair_entry(&entry,[2;16],99,41,
                88,3,0,&frames,&mut symbol),Err(INVALID));
            encode_repair_entry(&entry,[2;16],401,41,
                88,3,0,&frames,&mut symbol).unwrap()
        };
        #[cfg(feature="native_fec_acceleration")]
        assert_eq!(backend,fec_v2::BackendUsed::NativeIsaL,
            "existing original Windows repair path must use linked ISA-L");
        #[cfg(not(feature="native_fec_acceleration"))]
        assert_eq!(backend,fec_v2::BackendUsed::Scalar);
        assert_eq!(fec_v2::parse_repair(&symbol[..count],budget.record_payload_mtu)
            .unwrap().actual_k,2);
        let (parity,repair_seq,_)=send(&mut registry,c,401,41,3,&symbol[..count]);
        let delivered=open_symbol(&mut registry,peer,[2;16],402,42,
            repair_seq,&parity).unwrap();
        assert_eq!(delivered.len(),1);
        assert_eq!(delivered[0].recovered,1);
        assert_eq!(&delivered[0].frame[..delivered[0].length as usize],b.as_slice());
        assert!(open_symbol(&mut registry,peer,[2;16],402,42,
            repair_seq,&parity).is_err());
        assert_eq!(quiesce_wintun(&mut registry,c,[2;16],401,41),OK);
        assert_eq!(quiesce_wintun(&mut registry,peer,[2;16],402,42),OK);
        assert_eq!(stop(&mut registry,c),OK);
        assert_eq!(stop(&mut registry,peer),OK);
        assert_eq!(release(&mut registry,c),OK);
        assert_eq!(release(&mut registry,peer),OK);
        assert_eq!(PRODUCT_APPLIED,0);
    }

    #[test]
    fn m0_windows_fec2_source_arena_full_keeps_stream_and_recovers_same_epoch(){
        let mut r=Registry{generation:131,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=setup(&mut r,false,911,91);
        let ep=[2;16];
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,911,91).unwrap();
            let revision=e.fec2_tx.as_ref().unwrap().revision();
            let mut held=Vec::new();
            while let Ok(slab)=e.arena.allocate(){held.push(slab);}
            assert!(!held.is_empty());
            assert_eq!(stage_fixed_source_entry(
                &mut e,ep,911,91,&data(7),&mut [0u8;2048]),Err(FULL));
            assert_eq!(e.fec2_tx.as_ref().unwrap().revision(),revision);
            drop(held);
            let (n,seq,pn)=stage_fixed_source_entry(
                &mut e,ep,911,91,&data(8),&mut [0u8;2048])
                .expect("released arena must restore original fixed owner");
            assert!(n>51);
            m2_kernel_firstsend_entry(&mut e,ep,911,91,pn,seq,n,1)
                .expect("actual first-send settlement on recovered owner");
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,911,91),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn winxdp_fixed_product_arena_retains_original_fec_budget_and_rx_headroom(){
        let mut r=Registry{generation:232,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=setup(&mut r,false,991,99);
        let ep=[2;16];
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,991,99).unwrap();
            assert_eq!(e.arena.capacity(),3072);
            // Exercise real original arena-backed shadow ownership, not
            // just the previous 128-slot allocation test. No extra copy
            // or sampled shadow policy is substituted.
            for i in 0..MAX_M2_FIXED_FROZEN {
                let (n,seq,pn)=v3_seal_entry(
                    &mut e,ep,991,99,&data((i%250) as u8),&mut [0u8;2048]).unwrap();
                m2_kernel_firstsend_entry(&mut e,ep,991,99,pn,seq,n,1).unwrap();
            }
            assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),MAX_M2_FIXED_FROZEN);
            // Equivalent maximum FEC source charge; actual FixedStream
            // uses 2048+48 bytes per retained slab plus job overhead.
            let retained:Vec<_>=(0..1000).map(|_|e.arena.allocate().unwrap()).collect();
            let (used,seq,pn)=stage_fixed_source_entry(
                &mut e,ep,991,99,&data(9),&mut [0u8;2048]).unwrap();
            m2_kernel_firstsend_entry(&mut e,ep,991,99,pn,seq,used,1).unwrap();
            let a=e.arena.report();
            assert!(a.free>=32+64);
            drop(retained);
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,991,99),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }
    #[test]
    fn m0_windows_fresh_firstsend_outlives_optional_m2_shadow_full(){
        let mut r=Registry{generation:200,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=setup(&mut r,false,991,99);
        let ep=[2;16];
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,991,99).unwrap();
            for i in 0..(MAX_M2_FIXED_FROZEN+4) {
                let mut out=[0u8;2048];
                let (n,seq,pn)=v3_seal_entry(
                    &mut e,ep,991,99,&data((i%250) as u8),&mut out)
                    .expect("fresh seal must not depend on optional repair occupancy");
                let cached=m2_kernel_firstsend_entry(
                    &mut e,ep,991,99,pn,seq,n,1)
                    .expect("actual NPF copy must not fail due to repair-cache cap");
                assert!(cached as usize<=MAX_M2_FIXED_FROZEN);
            }
            assert_eq!(e.m2.as_ref().unwrap().shadow.outstanding(),
                MAX_M2_FIXED_FROZEN);
            assert!(e.m2.as_ref().unwrap().pending.is_empty());
        }
    }
    #[test]
    fn plan027_windows_fixed_source_then_no_m2_control_then_parity_seq_is_contiguous(){
        // Reproduces the source/control/parity interleaving of the historic
        // natural Auto 428-byte control mismatch at original Rust M1.
        // This is a deterministic *unit*, not proof of the failing NPF run.
        let mut r=Registry{generation:911,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=setup(&mut r,false,811,81);
        let ep=[2;16];
        let mut last=600u32;
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,811,81).unwrap();
            // A previously observed peer DATA must not cause a new
            // high-frequency per-record M2 emission on Fixed/off.
        }
        {
            let mut e=r.entries[&h].lock().unwrap();
            for i in 0..16u8 {
                let mut wire=[0u8;2048];
                let (n,seq,pn)=stage_fixed_source_entry(
                    &mut e,ep,811,81,&data(i+1),&mut wire).unwrap();
                assert_eq!(seq,last);
                last=seq.wrapping_add(n as u32);
                m2_kernel_firstsend_entry(&mut e,ep,811,81,pn,seq,n,1)
                    .expect("exact typed copy of freshly sealed M1 DATA");
            }
        }
        {
            let mut e=r.entries[&h].lock().unwrap();
            let mut wire=[0u8;2048];
            assert_eq!(m2_next_feedback_entry(
                &mut e,ep,811,81,&mut wire),Ok(None),
                "Fixed/off shall not generate a per-record M2 kind1");
        }
        {
            let mut e=r.entries[&h].lock().unwrap();
            let parity=stage_fixed_parity_entry(&mut e,ep,811,81)
                .expect("deferred shared FEC quantum after M2 control");
            assert!(parity.count>0 && parity.count<=4);
            for row in &parity.rows[..parity.count as usize] {
                assert_eq!(row.seq,last,"parity must follow control exactly");
                last=last.wrapping_add(row.used);
            }
            e.fec2_tx.as_mut().unwrap().settle_staged(
                parity.count as u8,0,0).unwrap();
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,811,81),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

    #[test]
    fn m0_win_sealed_fixed_parity_tail_ack_bound_and_unsent_neighbor(){
        use wbd_recovery::outer_ack::OuterAckError;
        let mut r=Registry{generation:934,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let h=setup(&mut r,false,763,76);
        let ep=[2;16];
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,763,76).unwrap();
            fixed_initial_profile_entry(&mut e,ep,763,76,6).unwrap();
            for i in 1..=16u8{
                let mut wire=[0u8;2048];
                let (used,seq,pn)=stage_fixed_source_entry(&mut e,ep,763,76,&data(i),&mut wire).unwrap();
                m2_kernel_firstsend_entry(&mut e,ep,763,76,pn,seq,used,1).unwrap();
            }
            let first=e.owner.next_original_record_seq().unwrap();
            let lane=e.owner.normal_firstsend_identity().unwrap().0;
            let batch=stage_fixed_parity_entry(&mut e,ep,763,76).unwrap();
            assert!(batch.count>=2);
            assert_eq!(batch.rows[0].seq,first as u32);
            e.fec2_tx.as_mut().unwrap().settle_staged(1,(batch.count-1) as u8,0).unwrap();
            let m=e.m2.as_mut().unwrap();
            let (indexed,shadows)=(m.outer_ack.outstanding(),m.shadow.outstanding());
            let end=first+u64::from(batch.rows[0].used);
            let ack=|index:&mut OuterAckIndex|
                index.on_feedback(lane,ep,end as u32,&[],m2_clock(),20_000_000);
            assert_eq!(ack(&mut m.outer_ack),Err(OuterAckError::OutOfRange));
            super::super::native_runtime::note_copied_m4_parity_tail(&mut m.outer_ack,Some(first),
                wbd_platform::TxBatchOutcome{accepted_prefix:1,uncertain_index:None,error:None},
                batch.count as usize,|i|{let p=&batch.rows[i];(3,p.seq,p.used as usize)},m2_clock());
            assert_eq!(m.outer_ack.highest_sent_end(),end,"SCOPED_M0_PARITY_OLD_HIGH_WATER");
            assert_eq!((m.outer_ack.outstanding(),m.shadow.outstanding()),(indexed,shadows));
            let not_sent_end=end+u64::from(batch.rows[1].used);
            assert_eq!(m.outer_ack.on_feedback(lane,ep,not_sent_end as u32,&[],m2_clock(),
                20_000_000),Err(OuterAckError::OutOfRange));
            assert!(ack(&mut m.outer_ack).is_ok());
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,763,76),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

    #[test]
    fn h3112_windows_mixed_first_send_preserves_eleven_records_across_a_pause(){
        let mut r=Registry{generation:812,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let ep=[2;16];
        let tx=setup(&mut r,false,731,73);
        let rx=setup(&mut r,true,732,74);
        let packets:Vec<_>=(1..=12u8).map(data).collect();
        let mut meta=[(0,0,0);11];
        let mut wires:[Vec<u8>;11]=std::array::from_fn(|_|Vec::new());
        let first=MonoNs(1_000_000);
        let mut fake_now=first;
        let turn=FirstSendTurn::new(fake_now);
        {
            let mut e=r.entries[&tx].lock().unwrap();
            m2_arm_entry(&mut e,ep,731,73).unwrap();
            for (i,p) in packets.iter().take(11).enumerate(){
                let (used,seq,pn)=if i%3==1{
                    let mut repair=[0u8;2048];
                    let (n,_)=encode_repair_entry(
                        &e,ep,731,73,999+i as u64,5,0,&[p.as_slice()],&mut repair
                    ).unwrap();
                    queue_symbol_entry(&mut e,ep,731,73,3,&repair[..n],2048,turn).unwrap()
                }else{
                    queue_fixed_source_entry_with_padding(&mut e,ep,731,73,p,1220,turn,|_|0)
                        .unwrap().0
                };
                meta[i]=(pn,seq,used);
                if i==0{fake_now=MonoNs(first.0+51_000_000);}
            }
            assert_eq!(fake_now.elapsed_since(turn.ready_at()),51_000_000);
            let loan=v3_drain_mixed_loan(&mut e,turn,&meta,|i|i%3!=1,
                |i,wire|wires[i].extend_from_slice(wire)).unwrap();
            // Validate the exact freeze/loan pairing and that no parity
            // acquired a source pending handle after the artificial pause.
            assert_eq!(loan.len(),11);
            e.tx_scratch=loan.recycle();
            for (i,&(pn,seq,used)) in meta.iter().enumerate(){
                assert_eq!(pn,i as u64);
                if i!=0{assert_eq!(seq,meta[i-1].1+meta[i-1].2 as u32);}
                assert_eq!(e.m2.as_ref().unwrap().pending.contains_key(&RecordPn(pn)),i%3!=1);
                if i%3!=1{
                    m2_kernel_firstsend_entry(&mut e,ep,731,73,pn,seq,used,1).unwrap();
                }
            }
        }
        for (i,p) in packets.iter().take(11).enumerate(){
            let got=open_symbol(&mut r,rx,ep,732,74,meta[i].1,&wires[i]).unwrap();
            assert_eq!(got.len(),1);
            assert_eq!(&got[0].frame[..got[0].length as usize],p.as_slice());
        }
        let (next_seq,next_bytes)={
            let mut e=r.entries[&tx].lock().unwrap();
            let next=FirstSendTurn::new(fake_now);
            let ((used,seq,pn),_)=queue_fixed_source_entry_with_padding(
                &mut e,ep,731,73,&packets[11],1220,next,|_|0
            ).unwrap();
            assert_eq!((pn,seq),(11,meta[10].1+meta[10].2 as u32));
            let mut wire=Vec::new();
            let loan=v3_drain_mixed_loan(&mut e,next,&[(pn,seq,used)],|_|true,
                |_,bytes|wire.extend_from_slice(bytes)).unwrap();
            e.tx_scratch=loan.recycle();
            m2_kernel_firstsend_entry(&mut e,ep,731,73,pn,seq,used,1).unwrap();
            (seq,wire)
        };
        let got=open_symbol(&mut r,rx,ep,732,74,next_seq,&next_bytes).unwrap();
        assert_eq!(got.len(),1);
        assert_eq!(&got[0].frame[..got[0].length as usize],packets[11].as_slice());
        for (h,luid,ifindex) in [(tx,731,73),(rx,732,74)]{
            assert_eq!(quiesce_wintun(&mut r,h,ep,luid,ifindex),OK);
            assert_eq!(stop(&mut r,h),OK);
            assert_eq!(release(&mut r,h),OK);
        }
    }

    #[test]
    fn h2739_windows_fixed_mixed_m1_loan_preserves_source_pending_and_wire_order(){
        check_fixed_mixed_padding(false,810);
    }
    #[test]
    fn h3006_windows_ipv6_fixed_startup_padding_preserves_source_parity_and_order(){
        check_fixed_mixed_padding(true,811);
    }
    fn check_fixed_mixed_padding(ipv6:bool,generation:u32){
        let mut r=Registry{generation,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let ep=[2;16];
        let [tx,rx]=if ipv6{
            let mut owners=[0;2];
            for (i,server) in [false,true].into_iter().enumerate(){
                let h=allocate(&mut r,&cold(server),&carrier::ipv6_command(41001,true),server).unwrap();
                assert_eq!(commit(&mut r,h,0,0,500),OK);
                assert_eq!(bind_wintun(&mut r,h,ep,731+i as u64,73+i as u32),OK);
                assert_eq!(set_outer_inner_budget(&mut r,h,ep,731+i as u64,73+i as u32,
                    1280,1175),Ok(1175));
                owners[i]=h;
            }
            owners
        }else{[setup(&mut r,false,731,73),setup(&mut r,true,732,74)]};
        let a=data(1);let b=data(2);let repaired=data(3);
        let mut wires=[Vec::new(),Vec::new(),Vec::new()];
        let meta={
            let mut e=r.entries[&tx].lock().unwrap();
            m2_arm_entry(&mut e,ep,731,73).unwrap();
            let pad=if ipv6{400}else{0};
            let turn=FirstSendTurn::new(m2_clock());
            let ((used0,seq0,pn0),pad0)=queue_fixed_source_entry_with_padding(
                &mut e,ep,731,73,&a,1220,turn,|unpadded|{assert_eq!(unpadded,81);pad}).unwrap();
            assert_eq!((used0,pad0),(81+pad,pad));
            let mut repair=[0u8;2048];
            let (n,_)=encode_repair_entry(&e,ep,731,73,999,5,0,&[repaired.as_slice()],&mut repair).unwrap();
            assert_eq!(queue_symbol_entry_with_padding(&mut e,ep,731,73,3,
                &repair[..n],2048,1,turn),Err(INVALID));
            let (used1,seq1,pn1)=queue_symbol_entry(&mut e,ep,731,73,3,&repair[..n],2048,turn).unwrap();
            let ((used2,seq2,pn2),pad2)=queue_fixed_source_entry_with_padding(
                &mut e,ep,731,73,&b,1220,turn,|_|0).unwrap();
            assert_eq!(used1,n+FIXED_WIRE_OVERHEAD);
            assert_eq!((used2,pad2),(81,0));
            let meta=[(pn0,seq0,used0),(pn1,seq1,used1),(pn2,seq2,used2)];
            assert_eq!([pn0,pn1,pn2],[0,1,2]);
            assert_eq!(seq1,seq0+used0 as u32);
            assert_eq!(seq2,seq1+used1 as u32);
            assert!(e.m2.as_ref().unwrap().pending.is_empty());
            let loan=v3_drain_mixed_loan(&mut e,turn,&meta,|i|i!=1,
                |i,wire|wires[i].extend_from_slice(wire)).unwrap();
            e.tx_scratch=loan.recycle();
            {
                let pending=&e.m2.as_ref().unwrap().pending;
                assert_eq!(pending.len(),2);
                assert!(pending.contains_key(&RecordPn(pn0)));
                assert!(!pending.contains_key(&RecordPn(pn1)));
                assert!(pending.contains_key(&RecordPn(pn2)));
            }
            // Unit callback only; real carrier prefix verified separately.
            for i in [0usize,2]{
                let (pn,seq,used)=meta[i];
                m2_kernel_firstsend_entry(&mut e,ep,731,73,pn,seq,used,1).unwrap();
            }
            meta
        };
        for (i,expected) in [a,repaired,b].iter().enumerate(){
            let rows=open_symbol(&mut r,rx,ep,732,74,meta[i].1,&wires[i]).unwrap();
            assert_eq!(rows.len(),1);
            assert_eq!(&rows[0].frame[..rows[0].length as usize],expected.as_slice());
            assert_eq!(rows[0].recovered,u32::from(i==1));
        }
        assert_eq!(quiesce_wintun(&mut r,tx,ep,731,73),OK);
        assert_eq!(quiesce_wintun(&mut r,rx,ep,732,74),OK);
        assert_eq!(stop(&mut r,tx),OK);
        assert_eq!(stop(&mut r,rx),OK);
        assert_eq!(release(&mut r,tx),OK);
        assert_eq!(release(&mut r,rx),OK);
    }

    #[test]
    fn m0_windows_fixed6_frozen_linux_stream_same_block_parity_npf_maturity_fence(){
        // Native Windows scoped crypto+M1/M2 unit; not a genuine NPF syscall
        // or two-OS product run. The latter must remain separately NOT_RUN.
        let mut r=Registry{generation:800,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let tx=setup(&mut r,false,731,73);
        let rx=setup(&mut r,true,732,74);
        let ep=[2;16];
        {
            let mut e=r.entries[&tx].lock().unwrap();
            m2_arm_entry(&mut e,ep,731,73).expect("only protected feature7 and bound device may arm");
            assert_eq!(e.fec2_tx.as_ref().unwrap().revision().0,1);
        }
        let mut shared_block=None;
        let mut last_end=600u32;
        for i in 0..16u8{
            let plain=data(i.saturating_add(1));
            let (record,seq,pn)={
                let mut e=r.entries[&tx].lock().unwrap();
                let mut bytes=[0u8;2048];
                let (used,seq,pn)=stage_fixed_source_entry(
                    &mut e,ep,731,73,&plain,&mut bytes
                ).expect("W168 full-block source");
                assert_eq!(seq,last_end);
                let outstanding=m2_kernel_firstsend_entry(
                    &mut e,ep,731,73,pn,seq,used,1
                ).expect("real native driver callback shape, unit simulated");
                assert_eq!(outstanding,u32::from(i)+1);
                last_end=seq+used as u32;
                (bytes[..used].to_vec(),seq,pn)
            };
            assert_eq!(pn,u64::from(i));
            let delivered=open_symbol(&mut r,rx,ep,732,74,seq,&record).unwrap();
            assert_eq!(delivered.len(),1);
            let actual=&delivered[0];
            assert_eq!(actual.index,u32::from(i));
            assert_eq!(&actual.frame[..actual.length as usize],plain.as_slice());
            match shared_block{
                None=>shared_block=Some(actual.block_id),
                Some(old)=>assert_eq!(old,actual.block_id,"single frozen M1 block not source0/new-ID")
            }
        }
        let parity={
            let mut e=r.entries[&tx].lock().unwrap();
            stage_fixed_parity_entry(&mut e,ep,731,73).expect("frozen W168 staged parity quantum")
        };
        assert_eq!(parity.count,4);
        let mut prev=last_end;
        for row in &parity.rows[..parity.count as usize]{
            assert!(row.used>51);
            assert_eq!(row.seq,prev,"independent original immutable M1 sequence");
            prev=prev.wrapping_add(row.used);
            assert!(row.pn>=16,"parity burns its own authentic M3 PN");
        }
        {
            let mut e=r.entries[&tx].lock().unwrap();
            e.fec2_tx.as_mut().unwrap().settle_staged(4,0,0).unwrap();
            let m=e.m2.as_mut().unwrap();
            m.fec_copied_parity=4;
            assert_eq!(m.fec_copied_source,16);
            assert_eq!(m.fec_reverse_reports,0);
            assert_eq!(m.fec_positive_2s,0,"no invented APPLIED on local copy");
        }
        assert_eq!(quiesce_wintun(&mut r,tx,ep,731,73),OK);
        assert_eq!(quiesce_wintun(&mut r,rx,ep,732,74),OK);
        assert_eq!(stop(&mut r,tx),OK);
        assert_eq!(stop(&mut r,rx),OK);
        assert_eq!(release(&mut r,tx),OK);
        assert_eq!(release(&mut r,rx),OK);
    }


    #[test]
    fn m0_windows_auto_mature_667pps_drains_all_real_2s8s_deadlines(){
        // Original Rust M2 has TWO independent maturations per real DATA,
        // each shared batch stays 64. A delayed Windows readback must not
        // throttle 667/s actual kernel source throughput down to 320/s.
        let mut r=Registry{generation:986,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=setup(&mut r,false,953,95);
        let epoch=[2;16];
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,epoch,953,95).unwrap();
            let lane=e.owner.normal_firstsend_identity().unwrap().0;
            let m=e.m2.as_mut().unwrap();
            let start=m2_clock();
            for pn in 0..700u64{
                m.mature.as_mut().unwrap().on_first_send(
                    lane,wbd_recovery::FirstSendKind::Data,
                    wbd_recovery::FirstSendOutcome::Accepted{
                        pn:RecordPn(pn),wire_bytes:135
                    },
                    MonoNs(start.0+pn*1_500_000)
                ).unwrap();
            }
            let due=MonoNs(start.0+9_200_000_000);
            // One real owner turn is intentionally capped at 256 due
            // deadlines / 200us. A delayed 9.2s backlog must catch up
            // over bounded subsequent turns, never monopolize fresh DATA.
            // Actual owner turn is capped at 256 due or 200us. Exactly
            // 16 turns was an invalid timing assumption on the native
            // Windows runner (324 matured); never weaken DATA correctness
            // or extend a SINGLE owner's 200us fairness budget.
            for turn in 0..256{
                let before=m.auto_quality[0]+m.auto_quality[5];
                drain_original_auto_mature_due(m,due).unwrap();
                let after=m.auto_quality[0]+m.auto_quality[5];
                assert!(after>before || after==1400,
                    "stalled actual original mature owner turn {turn}: {after}/1400");
                if m.auto_quality[0]==700 && m.auto_quality[5]==700{break}
            }
            assert_eq!(m.auto_quality[0],700,
                "all actual first-source 2s deadlines must mature");
            assert_eq!(m.auto_quality[5],700,
                "all actual first-source 8s deadlines must mature");
            assert_eq!(m.auto_quality[9],700,
                "without genuine M3 feedback, every sample is UNKNOWN");
            assert_eq!(m.fec_positive_2s,0,
                "kernel-first-send alone must never grant an M2 Applied");
            // A second readback at the same owner time is idempotent.
            drain_original_auto_mature_due(m,due).unwrap();
            assert_eq!(m.auto_quality[5],700);
            // Test advances only the pure M2 clock by 9.2s. The native
            // Wintun/Stop owner retains real wall time; relinquish this
            // synthetic clock before verifying production Stop.
            m.mature=None;
        }
        assert_eq!(quiesce_wintun(&mut r,h,epoch,953,95),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

    #[test]
    fn m0_windows_fec2_revision_change_uses_linux_quiescent_and_new_m2_maturity(){
        let mut r=Registry{generation:987,entries:BTreeMap::new(),
            game_groups:BTreeMap::new()};
        let h=setup(&mut r,false,951,95);
        let ep=[2;16];
        {
            let mut e=r.entries[&h].lock().unwrap();
            m2_arm_entry(&mut e,ep,951,95).unwrap();
            assert_eq!(e.fec2_tx.as_ref().unwrap().revision().0,1);
            assert_eq!(fixed_initial_profile_entry(&mut e,ep,951,95,7),Err(INVALID));
            assert_eq!(fixed_initial_profile_entry(&mut e,ep,951,95,5),Ok(()));
            assert_eq!(e.fec2_tx.as_ref().unwrap().revision().0,1);
            assert_eq!(fixed_change_revision_entry(&mut e,ep,951,95,7,2),Err(INVALID));
            assert_eq!(fixed_change_revision_entry(&mut e,ep,951,95,2,1),Err(INVALID));
            // Simulate an actual M3-authenticated kind1 original event
            // before the new profile revision, not an outer TCP ACK.
            e.m2.as_mut().unwrap().fec_reverse_reports=3;
            assert_eq!(fixed_change_revision_entry(&mut e,ep,951,95,2,2),Ok(()));
            assert_eq!(e.fec2_tx.as_ref().unwrap().revision().0,2);
            let m=e.m2.as_ref().unwrap();
            assert_eq!(m.fec_copied_source,0);
            assert_eq!(m.fec_copied_parity,0);
            assert_eq!(m.fec_positive_2s,0);
            assert_eq!(m.fec_reverse_reports,0);
            assert_eq!(m.auto_reverse_base,3);
            // Real public Applied remains UNKNOWN: a new revision's
            // TLS-bound sender has NOT yet received M4 or mature M2 proof.
            let mut out=[0u8;2048];
            let frame=data(11);
            let (used,seq,pn)=stage_fixed_source_entry(
                &mut e,ep,951,95,&frame,&mut out
            ).expect("non-1 authenticated revision source must remain live");
            assert!(used>51);
            assert_eq!(seq,600);
            assert_eq!(pn,0);
            assert_eq!(m2_kernel_firstsend_entry(
                &mut e,ep,951,95,pn,seq,used,1),Ok(1));
            assert_eq!(e.m2.as_ref().unwrap().fec_copied_source,1);
            assert_eq!(e.m2.as_ref().unwrap().fec_copied_parity,0);
        }
        assert_eq!(quiesce_wintun(&mut r,h,ep,951,95),OK);
        assert_eq!(stop(&mut r,h),OK);
        assert_eq!(release(&mut r,h),OK);
    }

    #[test]
    fn plan027_windows_fixed6_no_per_record_reverse_m2_after_real_source(){
        // The genuine feature7 original-M3 source opener must emit a
        // canonical M2 kind1 through the SAME Rust M1 PN/SEQ owner.
        // NPF send disposition is simulated here, so no OS Applied claim.
        let mut r=Registry{generation:850,entries:BTreeMap::new(),game_groups:BTreeMap::new()};
        let client=setup(&mut r,false,821,82);
        let server=setup(&mut r,true,822,83);
        let epoch=[2;16];
        {
            let mut e=r.entries[&client].lock().unwrap();
            m2_arm_entry(&mut e,epoch,821,82).unwrap();
        }
        {
            let mut e=r.entries[&server].lock().unwrap();
            m2_arm_entry(&mut e,epoch,822,83).unwrap();
        }
        let original=data(7);
        let payload={
            let e=r.entries[&server].lock().unwrap();
            let b=normal_off_windows_budget(&e).unwrap();
            fec_v2::source_owned(75,0,&original,b.record_payload_mtu).unwrap()
        };
        let (wire,seq,pn)=send(&mut r,server,822,83,2,&payload);
        {
            let mut e=r.entries[&server].lock().unwrap();
            assert_eq!(m2_kernel_firstsend_entry(&mut e,epoch,822,83,
                pn,seq,wire.len(),1),Ok(1));
        }
        let delivered=open_symbol(&mut r,client,epoch,821,82,seq,&wire).unwrap();
        assert_eq!(delivered.len(),1);
        assert_eq!(&delivered[0].frame[..delivered[0].length as usize],original.as_slice());
        {
            let mut e=r.entries[&client].lock().unwrap();
            let mut out=[0u8;2048];
            assert_eq!(m2_next_feedback_entry(
                &mut e,epoch,821,82,&mut out),Ok(None),
                "Fixed6 authenticated real source does not schedule M2 bitmap");
        }
        assert_eq!(r.entries[&server].lock().unwrap().m2.as_ref().unwrap()
            .shadow.outstanding(),1,
            "without a scoped outer ACK the optional ciphertext shadow remains");
        for (h,luid,index) in [(client,821,82),(server,822,83)]{
            assert_eq!(quiesce_wintun(&mut r,h,epoch,luid,index),OK);
            assert_eq!(stop(&mut r,h),OK);
            assert_eq!(release(&mut r,h),OK);
        }
    }

}
