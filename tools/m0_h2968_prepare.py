#!/usr/bin/env python3
"""Patch only a diagnostic Actions checkout. No delivery binary uses these hooks."""
from pathlib import Path
import hashlib,json,subprocess
root=Path(__file__).resolve().parents[1]
def read(p):return (root/p).read_text()
def write(p,s):(root/p).write_text(s,encoding="utf-8",newline="\n")
def one(s,a,b):
    assert s.count(a)==1,("audit anchor",a,s.count(a))
    return s.replace(a,b,1)
def change(p,fn):write(p,fn(read(p)))
types="crates/wbd-types/src/"
codec="crates/wbd-codec/src/"
engine="crates/wbd-engine/src/"
platform="crates/wbd-platform/src/"
assert not (root/types/"h2968_audit.rs").exists()
write(types+"h2968_audit.rs",read("tools/m0_h2968_trace.rs"))
change(types+"lib.rs",lambda s:s+"\npub mod h2968_audit;\n")
def crypto(s):
    s=one(s,"        let plain_end = used - AEAD_TAG_LEN;",
        "        let audit_meta=h2968_symbol(kind,&wire[14..14+payload_len]);\n        let plain_end = used - AEAD_TAG_LEN;")
    s=one(s,"        Ok((pn,used))",
        """        if let (Some(meta),Some(tag))=(audit_meta,wbd_types::h2968_audit::tag(&wire[..used])){
            wbd_types::h2968_audit::event(format_args!("T {:032x} {} {}",tag,pn,meta));
        }
        Ok((pn,used))""")
    s=one(s,"        if wire.len() < FIXED_WIRE_OVERHEAD || wire.len() > self.max_wire {",
        """        let audit_tag=wbd_types::h2968_audit::tag(wire);
        if let Some(tag)=audit_tag{wbd_types::h2968_audit::event(format_args!("ATT {:032x}",tag));}
        if wire.len() < FIXED_WIRE_OVERHEAD || wire.len() > self.max_wire {""")
    s=one(s,"        Ok(OpenedRecord { pn, kind, payload:&plain[1..marker_at] })",
        """        let payload=&plain[1..marker_at];
        if let (Some(tag),Some(meta))=(audit_tag,h2968_symbol(kind,payload)){
            wbd_types::h2968_audit::event(format_args!("A {:032x} {} {}",tag,pn,meta));
        }
        Ok(OpenedRecord { pn, kind, payload })""")
    return s+read("tools/m0_h2968_codec_trace.rs")
change(codec+"record_crypto.rs",crypto)
def replay(s):
    for a in ("        let record=match self.crypto.open_in_place(wire) {",
              "        let record=match self.crypto.open_with_fec2_after_admission_in_place(wire){"):
        s=one(s,a,"        let audit_tag=wbd_types::h2968_audit::tag(wire);\n"+a)
    a="        self.replay.observe_authenticated(record.pn)?;"
    assert s.count(a)==2
    return s.replace(a,"""        let admission=self.replay.observe_authenticated(record.pn);
        if let Some(tag)=audit_tag{
            match &admission{
                Ok(_)=>wbd_types::h2968_audit::event(format_args!("U {:032x}",tag)),
                Err(e)=>wbd_types::h2968_audit::event(format_args!("X {:032x} {:?}",tag,e)),
            }
        }
        admission?;""")
change(codec+"record_replay.rs",replay)
def raw(s):
    s=one(s,"        self.publish(n,limit)\n    }",
        """        let report=self.publish(n,limit);
        for record in &records[..report.outcome.accepted_prefix]{
            let payload=wbd_types::buffer_contract::driver_read(record);
            wbd_types::h2968_audit::tag_event("M4",payload.wire);
        }
        report
    }""")
    s=one(s,"        if report.outcome.accepted_prefix==1{Ok(packet.len())}else{Err(RawTxError::Kernel(11))}",
        '        if report.outcome.accepted_prefix==1{wbd_types::h2968_audit::ip_event("M4",packet);Ok(packet.len())}else{Err(RawTxError::Kernel(11))}')
    s=one(s,"            if n<40 {continue}\n            let parsed=match parse_data_packet_fast",
        '            wbd_types::h2968_audit::ip_event("RAW",&buffer[..n]);\n            if n<40 {continue}\n            let parsed=match parse_data_packet_fast')
    s=one(s,"            let start=n-parsed.ciphertext.len();",
        '            wbd_types::h2968_audit::tag_event("PARSED",parsed.ciphertext);\n            let start=n-parsed.ciphertext.len();')
    s=one(s,"            if n<40{outcome.entries[i]=RawReadyEntry::Rejected;continue}",
        '            wbd_types::h2968_audit::ip_event("RAW",&slot[..n]);\n            if n<40{outcome.entries[i]=RawReadyEntry::Rejected;continue}')
    s=one(s,"            let begin=n-parsed.ciphertext.len();",
        '            wbd_types::h2968_audit::tag_event("PARSED",parsed.ciphertext);\n            let begin=n-parsed.ciphertext.len();')
    s=one(s,"                    let parsed=if len<=mtu{",
        '                    wbd_types::h2968_audit::ip_event("RAW",&slot[..len]);\n                    let parsed=if len<=mtu{')
    s=one(s,"                            let begin=len-p.ciphertext.len();",
        '                            wbd_types::h2968_audit::tag_event("PARSED",p.ciphertext);\n                            let begin=len-p.ciphertext.len();')
    return s
change(platform+"linux_raw_carrier.rs",raw)
def tun(s):
    a="        let n=self.write_datagram(packet);\n        if n<0 {"
    return one(s,a,"        let n=self.write_datagram(packet);\n        wbd_types::h2968_audit::tun_event(packet,n>=0&&n as usize==packet.len());\n        if n<0 {")
change(platform+"linux_tun_sink.rs",tun)
def decoder(s):
    s=one(s,"        if let Some(block)=self.blocks.remove(&id){",
        """        if let Some(block)=self.blocks.remove(&id){
            wbd_types::h2968_audit::event(format_args!("R {} {} {} {} {}",
                id,reason,block.delivered,block.actual_k.unwrap_or(0),block.touched.0));""")
    a="        ->Result<Vec<FirstDelivery>,ReceiveError>{\n        if self.stopped{return Err(ReceiveError::Stopped)}"
    s=one(s,a,"""        ->Result<Vec<FirstDelivery>,ReceiveError>{
        let audit_meta=wbd_codec::record_crypto::h2968_symbol(kind,payload);
        let mut audit_reason="accepted";
        let result=(||{
        if self.stopped{return Err(ReceiveError::Stopped)}""")
    s=one(s,"        if id==0||id<self.highest_block.saturating_sub(BLOCK_REORDER_SPAN){",
        '        if id==0||id<self.highest_block.saturating_sub(BLOCK_REORDER_SPAN){\n            audit_reason="outside_span";')
    s=one(s,"                *delivered|=1u16<<index;","                audit_reason=\"late_first_source\";\n                *delivered|=1u16<<index;")
    s=one(s,"            self.capacity_report.invalid_retired+=1;",
        '            audit_reason=if actual_k.is_some_and(|k|*delivered&(u16::MAX>>(16-k as usize))==(u16::MAX>>(16-k as usize))){"retired_complete"}else{"retired_incomplete_or_unknown"};\n            self.capacity_report.invalid_retired+=1;')
    s=one(s,"        if old.is_some_and(|b|b.touched.0>now.0){return Err(ReceiveError::Invalid)}",
        '        if old.is_some_and(|b|b.touched.0>now.0){audit_reason="clock";return Err(ReceiveError::Invalid)}')
    s=one(s,"        if body.len()>MAX_STORED_BYTES.saturating_sub(self.stored){",
        '        if body.len()>MAX_STORED_BYTES.saturating_sub(self.stored){\n            audit_reason="storage";')
    s=one(s,"                    self.capacity_report.late_complete_repair_skips+=1;",
        '                    audit_reason="late_complete";\n                    self.capacity_report.late_complete_repair_skips+=1;')
    s=one(s,"            }else if previous.repairs[index as usize].is_some(){",
        '            }else if previous.repairs[index as usize].is_some(){\n                audit_reason="duplicate_row";')
    s=one(s,"        Ok(output)\n    }\n}",
        """        Ok(output)
        })();
        if let Some(meta)=audit_meta{
            let status=match &result{Ok(_)=>"ok".to_string(),Err(e)=>format!("{:?}",e)};
            wbd_types::h2968_audit::event(format_args!("D {} {} {} {} {}",now.0,scope.generation,meta,audit_reason,status));
            if let Ok(outputs)=&result{for f in outputs{
                wbd_types::h2968_audit::event(format_args!("O {} {} {} {} {}",
                    f.block_id,f.index,u8::from(f.recovered),
                    wbd_codec::record_crypto::h2968_hash(&f.frame),wbd_codec::record_crypto::h2968_app(&f.frame)));
            }}
        }
        result
    }
}""")
    return s+read("tools/m0_h2967_rx_oracle.rs")
change(engine+"v4_fec2_live_rx.rs",decoder)
def game(s):
    a="        ->Result<Option<PreparedGameFecBatch>,Error>{\n        if self.stopped||self.fec.is_none(){return Err(Error::Invalid)}\n        if payload.len()>self.inner_mtu{return Err(Error::Invalid)}"
    s=one(s,a,"""        ->Result<Option<PreparedGameFecBatch>,Error>{
        let audit_meta=payload.split_first().and_then(|(&kind,body)|wbd_codec::record_crypto::h2968_symbol(kind,body));
        let result=(||{
        if self.stopped||self.fec.is_none(){return Err(Error::Invalid)}
        if payload.len()>self.inner_mtu{return Err(Error::Invalid)}""")
    return one(s,"        Ok(Some(PreparedGameFecBatch{id,lane:lane_key,slab,frames}))\n    }",
        """        Ok(Some(PreparedGameFecBatch{id,lane:lane_key,slab,frames}))
        })();
        if let Some(meta)=audit_meta{
            let status=match &result{Ok(Some(_))=>"ok",Ok(None)=>"duplicate_or_pending",Err(_)=>"error"};
            wbd_types::h2968_audit::event(format_args!("G {} {} {}",id.0,meta,status));
        }
        result
    }""")
change(engine+"v4_game_lane.rs",game)
diff=subprocess.check_output(["git","diff","--binary"],cwd=root)
module=(root/types/"h2968_audit.rs").read_bytes()
receipt={"source_sha":subprocess.check_output(["git","rev-parse","HEAD"],cwd=root,text=True).strip(),
         "diagnostic_only":True,"patch_sha256":hashlib.sha256(diff+b"\n"+module).hexdigest()}
write("h2968-audit-build.json",json.dumps(receipt,indent=2)+"\n")
print("H2968_DIAGNOSTIC_SOURCE",json.dumps(receipt),flush=True)
