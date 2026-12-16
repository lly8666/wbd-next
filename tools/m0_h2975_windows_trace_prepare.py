#!/usr/bin/env python3
"""Extend H2968 diagnostic checkout to actual WinXDP/Wintun boundaries."""
import hashlib,json,subprocess
from pathlib import Path
root=Path(__file__).resolve().parents[1]
def one(path,a,b):
    p=root/path;s=p.read_text(encoding="utf-8")
    assert s.count(a)==1,(path,a,s.count(a))
    p.write_text(s.replace(a,b),encoding="utf-8",newline="\n")
platform="crates/wbd-platform/src/"
engine="crates/wbd-engine/src/"
# RX descriptor bytes before the owner's tuple/parser check.
one(platform+"windows_xdp_rx.rs",
    "        unsafe{slice::from_raw_parts(f.data,f.len)}",
    """        let frame=unsafe{slice::from_raw_parts(f.data,f.len)};
        if frame.len()>=14&&frame[12..14]==[8,0]{
            wbd_types::h2968_audit::ip_event("RAW",&frame[14..]);
        }
        frame""")
# Read unpublished UMEM while loan still owned. Publish fact only on actual
# success; don't change existing TxBatchOutcome behavior.
one(platform+"windows_xdp_tx.rs",
    "        let ok=unsafe{wbd_xdp_tx_publish(self.tx.owner.as_ptr(),lengths.as_ptr(),count)}!=0;",
    """        let tags:Vec<_>=self.frames[..count].iter().zip(lengths).map(|(&ptr,&n)|{
            let f=unsafe{slice::from_raw_parts(ptr,n)};
            if f.len()>=54&&f[12..14]==[8,0]{
                let ip=&f[14..];let ih=(ip[0]&15)as usize*4;
                if ih>=20&&ih+20<=ip.len()&&ip[9]==6{
                    let th=(ip[ih+12]>>4)as usize*4;
                    if th>=20&&ih+th<=ip.len(){
                        let n=u16::from_be_bytes([ip[2],ip[3]])as usize;
                        if n<=ip.len()&&ih+th<=n{return wbd_types::h2968_audit::tag(&ip[ih+th..n]);}
                    }
                }
            }
            None
        }).collect();
        let ok=unsafe{wbd_xdp_tx_publish(self.tx.owner.as_ptr(),lengths.as_ptr(),count)}!=0;
        if ok{for tag in tags.into_iter().flatten(){wbd_types::h2968_audit::event(format_args!("M4 {:032x}",tag));}}""")
# Only the live parsed packet. The other open_and_deliver call drains
# Go's early handoff queue and has no local sealed packet to observe.
one(engine+"v4_windows_native_runtime.rs",
    """              let Ok(sealed)=parse_data_packet_fast(packet,trusted)else{
                 counters.rejected.fetch_add(1,Ordering::Relaxed);continue
             };""",
    """              let Ok(sealed)=parse_data_packet_fast(packet,trusted)else{
                 counters.rejected.fetch_add(1,Ordering::Relaxed);continue
             };
             wbd_types::h2968_audit::tag_event("PARSED",sealed.ciphertext);""")
one(engine+"v4_windows_game_native_runtime.rs",
    "                let Ok(p)=parse_data_packet_fast(ipv4,trusted)else{return Ok(false)};",
    """                let Ok(p)=parse_data_packet_fast(ipv4,trusted)else{return Ok(false)};
                wbd_types::h2968_audit::tag_event("PARSED",p.ciphertext);""")
one(platform+"windows_native_io.rs",
    """    pub fn deliver_authenticated(&mut self, packet: &[u8]) -> Result<(), NativeIoError> {
        self.deliver_ipv4_bytes(packet)
    }""",
    """    pub fn deliver_authenticated(&mut self, packet: &[u8]) -> Result<(), NativeIoError> {
        let r=self.deliver_ipv4_bytes(packet);
        wbd_types::h2968_audit::tun_event(packet,r.is_ok());
        r
    }""")
receipt=root/"h2968-audit-build.json"
r=json.loads(receipt.read_text())
r["windows_boundary_patch_sha256"]=hashlib.sha256(subprocess.check_output(["git","diff","--binary"],cwd=root)+(root/"crates/wbd-types/src/h2968_audit.rs").read_bytes()).hexdigest()
receipt.write_text(json.dumps(r,indent=2)+"\n")
print("H2975_WINDOWS_DIAGNOSTIC",json.dumps(r),flush=True)
