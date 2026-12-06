//! Local managed DNS empty response; upstream real answers are retained.
const DNS_WIRE_CAP:usize=1232;
#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub(crate) enum FakeDnsWireError{
    NotCnAAnswer,InvalidName,Capacity,
}
fn encode_name(name:&str,out:&mut Vec<u8>)->Result<(),FakeDnsWireError>{
    if name.is_empty()||name.len()>253||!name.is_ascii(){
        return Err(FakeDnsWireError::InvalidName)
    }
    for l in name.split('.') {
        if l.is_empty()||l.len()>63||
            l.as_bytes().first()==Some(&b'-')||
            l.as_bytes().last()==Some(&b'-')||
            !l.bytes().all(|b|b.is_ascii_lowercase()||b.is_ascii_digit()||b==b'-'){
            return Err(FakeDnsWireError::InvalidName)
        }
        out.push(l.len() as u8);out.extend_from_slice(l.as_bytes());
    }
    out.push(0);
    if out.len()>DNS_WIRE_CAP{return Err(FakeDnsWireError::Capacity)}
    Ok(())
}
fn question(out:&mut Vec<u8>,qname:&str,qtype:u16)->Result<(),FakeDnsWireError>{
    encode_name(qname,out)?;
    out.extend_from_slice(&qtype.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes());
    Ok(())
}
fn header(id:u16,answers:u16,rcode:u16)->Vec<u8>{
    let mut h=vec![0u8;12];
    h[0..2].copy_from_slice(&id.to_be_bytes());
    // QR=1, standard response, RD=1, RA=1; AD=0, not DNSSEC signed.
    // No additional records in this local empty reply.
    h[2..4].copy_from_slice(&(0x8180u16|(rcode&0xf)).to_be_bytes());
    h[4..6].copy_from_slice(&1u16.to_be_bytes());
    h[6..8].copy_from_slice(&answers.to_be_bytes());
    h
}
/// Existing local empty DNS response helper. Product callers use AAAA;
pub(crate) fn synthesize_cn_nodata(id:u16,qname:&str,qtype:u16,
    upstream_nxdomain:bool)->Result<Vec<u8>,FakeDnsWireError>{
    if !matches!(qtype,28|64|65) {
        return Err(FakeDnsWireError::NotCnAAnswer)
    }
    let mut packet=header(id,0,if upstream_nxdomain{3}else{0});
    question(&mut packet,qname,qtype)?;
    Ok(packet)
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn plan029_cn_dns_wire_aaaa_svcb_https_explicit_nodata_no_hint_leak(){
        for qtype in [28,64,65]{
            let resp=synthesize_cn_nodata(513,"www.cn.example",qtype,false).unwrap();
            assert_eq!(u16::from_be_bytes([resp[6],resp[7]]),0);
            assert_eq!(resp[3]&0xf,0);
            assert_eq!(resp[3]&0x20,0);
            let nx=synthesize_cn_nodata(514,"www.cn.example",qtype,true).unwrap();
            assert_eq!(nx[3]&0xf,3);
        }
        assert_eq!(synthesize_cn_nodata(1,"world.example",1,false),
            Err(FakeDnsWireError::NotCnAAnswer));
    }
}
