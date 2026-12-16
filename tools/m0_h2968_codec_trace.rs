
pub fn h2968_hash(bytes:&[u8])->String{
    use std::fmt::Write;
    let digest=aws_lc_rs::digest::digest(&aws_lc_rs::digest::SHA256,bytes);
    let mut s=String::with_capacity(64);
    for b in digest.as_ref(){write!(&mut s,"{:02x}",b).unwrap();}
    s
}
pub fn h2968_app(frame:&[u8])->String{
    wbd_types::h2968_audit::app_id(frame).map_or_else(||"-".into(),|(r,n)|format!("{}:{}",r as char,n))
}
pub fn h2968_symbol(kind:u8,payload:&[u8])->Option<String>{
    if !wbd_types::h2968_audit::enabled(){return None}
    let (kind,payload,logical)=if kind==1{
        let (id,p)=crate::decode_game(payload,2048).ok()?;
        let (&kind,p)=p.split_first()?;
        (kind,p,id.0.to_string())
    }else{(kind,payload,"-".into())};
    if !matches!(kind,2|3)||payload.len()<10{return None}
    let block=u64::from_be_bytes(payload[..8].try_into().ok()?);
    let row=payload[8];let k=if kind==3{payload[9]}else{0};
    let (frame,app)=if kind==2{(h2968_hash(&payload[10..]),h2968_app(&payload[10..]))}
        else{("-".into(),"-".into())};
    Some(format!("{} {} {} {} {} {} {} {}",kind,block,row,k,logical,h2968_hash(payload),frame,app))
}
