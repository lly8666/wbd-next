
// Appended to the exact production receiver only in the Actions test checkout.
// Independent parity bytes: do not use production encoding, tables or cache.
#[cfg(test)]
mod h2967_independent_oracle {
    use super::*;
    use wbd_codec::record_crypto::{LaneTxCrypto,DirectionKeys,RecordSuite};
    fn mul(mut a:u8,mut b:u8)->u8{
        let mut v=0;
        while b!=0{if b&1!=0{v^=a}let hi=a&128;a<<=1;if hi!=0{a^=0x1d}b>>=1;}
        v
    }
    fn inv(a:u8)->u8{assert_ne!(a,0);let mut v=1;for _ in 0..254{v=mul(v,a)}v}
    fn coeff(row:usize,col:usize,k:usize)->u8{
        if row==0||k==1{1}else{let y=32+col as u8;mul(y,inv(y^row as u8))}
    }
    fn src(id:u64,i:usize,frame:&[u8])->Vec<u8>{
        let mut p=id.to_be_bytes().to_vec();p.extend([i as u8,0]);p.extend(frame);p
    }
    fn repair(id:u64,row:usize,frames:&[Vec<u8>])->Vec<u8>{
        let len=frames.iter().map(Vec::len).max().unwrap()+2;
        let mut p=id.to_be_bytes().to_vec();p.extend([row as u8,frames.len() as u8]);
        p.extend((len as u16).to_be_bytes());p.resize(12+len,0);
        for (i,frame) in frames.iter().enumerate(){
            for (j,&b) in (frame.len() as u16).to_be_bytes().iter().chain(frame.iter()).enumerate(){
                p[12+j]^=mul(coeff(row,i,frames.len()),b);
            }
        }
        p
    }
    fn keys()->DirectionKeys{DirectionKeys{aead_key:[17;32],iv:[18;12],hp_key:[19;32]}}
    fn epoch()->VerifiedReceiveEpoch{VerifiedReceiveEpoch{generation:7,epoch:[9;16],negotiated_features:7,direction_s2c:true}}
    fn send(tx:&mut LaneTxCrypto,rx:&mut Fec2LiveRx,kind:u8,payload:&[u8],at:u64)->Result<Vec<FirstDelivery>,ReceiveError>{
        let mut wire=vec![0;1400];wire[14..14+payload.len()].copy_from_slice(payload);
        let (_,n)=tx.seal_fec2_after_admission_in_place(kind,&mut wire,payload.len(),0).unwrap();
        rx.consume(epoch(),&mut wire[..n],MonoNs(at))
    }
    #[test]
    fn h2967_independent_rank_all_k_interleaved_actual_aead(){
        let mut cases=0;let mut recovered=0;
        for suite in [RecordSuite::ChaCha20Poly1305,RecordSuite::Aes128Gcm,RecordSuite::Aes256Gcm]{
            for k in 1..=16usize{
                let opener=ReplayProtectedLaneRx::new_for_suite(keys(),1400,suite,ReplayWindowConfig{
                    pn_per_second:20000,cache_horizon_ms:200,fec_horizon_ms:150,rtt_ms:100,metadata_budget_bytes:256*1024}).unwrap();
                let mut rx=Fec2LiveRx::from_original_owner(epoch(),opener,1400).unwrap();
                let mut tx=LaneTxCrypto::new_for_suite(keys(),1400,suite).unwrap();
                let frames:Vec<Vec<Vec<u8>>>=(0..2).map(|b|(0..k).map(|i|
                    (0..(700+i*7)).map(|j|((j*11+i*17+b*43)%251) as u8).collect()).collect()).collect();
                let missing:Vec<usize>=(0..k).filter(|i|i%3==0).collect();
                let rows:Vec<usize>=(0..(5*k+3)/4).rev().take(missing.len()).collect();
                let mut seen=vec![vec![false;k];2];let mut at=0u64;
                let mut accept=|out:Vec<FirstDelivery>|{
                    for f in out{
                        let b=(f.block_id-1) as usize;let i=f.index as usize;
                        assert_eq!(f.frame,frames[b][i]);assert!(!seen[b][i]);
                        assert_eq!(f.recovered,missing.contains(&i));
                        seen[b][i]=true;if f.recovered{recovered+=1}
                    }
                };
                // Reversed and interleaved sources; no batch-fill wait.
                for i in (0..k).rev(){
                    if missing.contains(&i){continue}
                    for b in (0..2).rev(){at+=1000;accept(send(&mut tx,&mut rx,2,&src(b as u64+1,i,&frames[b][i]),at).unwrap());}
                }
                for &row in &rows{
                    for b in (0..2).rev(){at+=1000;accept(send(&mut tx,&mut rx,3,&repair(b as u64+1,row,&frames[b]),at).unwrap());}
                }
                assert!(seen.iter().flatten().all(|v|*v));
                // Valid repair after complete must not create another output.
                for b in 0..2{at+=1000;assert!(send(&mut tx,&mut rx,3,&repair(b as u64+1,0,&frames[b]),at).unwrap().is_empty());}
                assert_eq!(rx.capacity_report().evicted_pressure,0);
                assert_eq!(rx.capacity_report().refused_bytes,0);
                rx.stop();assert_eq!(rx.stored_bytes(),0);cases+=1;
            }
        }
        eprintln!("H2967_INDEPENDENT_ORACLE cases={} recovered={}",cases,recovered);
    }
    #[test]
    fn h2967_independent_rank_insufficient_and_retired_first_source(){
        let f=vec![vec![7u8;900],vec![11u8;901],vec![13u8;902]];
        let mut rx=Fec2LiveRx::from_authenticated_scope(epoch(),1400).unwrap();
        assert_eq!(rx.accept_authenticated(epoch(),2,&src(1,0,&f[0]),MonoNs(1)).unwrap().len(),1);
        assert!(rx.accept_authenticated(epoch(),3,&repair(1,2,&f),MonoNs(2)).unwrap().is_empty());
        assert_eq!(rx.accept_authenticated(epoch(),2,&src(2,0,&f[0]),MonoNs(151_000_003)).unwrap().len(),1);
        assert!(rx.accept_authenticated(epoch(),3,&repair(1,1,&f),MonoNs(151_000_004)).is_err());
        let got=rx.accept_authenticated(epoch(),2,&src(1,1,&f[1]),MonoNs(151_000_005)).unwrap();
        assert_eq!(got.len(),1);assert_eq!(got[0].frame,f[1]);assert!(!got[0].recovered);
        assert!(rx.accept_authenticated(epoch(),2,&src(1,1,&f[1]),MonoNs(151_000_006)).is_err());
        rx.stop();assert_eq!(rx.stored_bytes(),0);
    }
}
