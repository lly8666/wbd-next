//! PLAN027A shared bounded RFC791 IPv4 slow path, not a LINK format.
//! Reuses the IP endpoints' reassembly; no per-session reassembly table.
 //! Cold/exception-only allocation. Ordinary packets never enter here.
#![forbid(unsafe_code)]

#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum FragmentError {
    Malformed, BadChecksum, DfSet, AlreadyFragmented, NoFragmentNeeded,
    TooSmall, TooManyFragments, NotEligibleIcmp,
}

fn be16(data:&[u8],at:usize)->u16{
    u16::from_be_bytes([data[at],data[at+1]])
}
fn checksum(data:&[u8])->u16{
    let mut sum=0u32;
    for pair in data.chunks_exact(2){
        sum+=u32::from(u16::from_be_bytes([pair[0],pair[1]]));
    }
    if data.len()%2==1{sum+=u32::from(data[data.len()-1])<<8}
    while sum>>16!=0{sum=(sum&0xffff)+(sum>>16)}
    !(sum as u16)
}
fn parse_ipv4(packet:&[u8])->Result<(usize,u16),FragmentError>{
    if packet.len()<20||packet.len()>65_535||packet[0]>>4!=4{
        return Err(FragmentError::Malformed)
    }
    let ihl=usize::from(packet[0]&15)*4;
    if !(20..=60).contains(&ihl)||ihl>packet.len()||
        usize::from(be16(packet,2))!=packet.len()||
        packet[8]==0 {
        return Err(FragmentError::Malformed)
    }
    if checksum(&packet[..ihl])!=0{return Err(FragmentError::BadChecksum)}
    let flags=be16(packet,6);
    if flags&0x8000!=0{return Err(FragmentError::Malformed)}
    Ok((ihl,flags))
}
fn later_fragment_options(original:&[u8],nonfirst:bool)->Result<Vec<u8>,FragmentError>{
    let mut copied=Vec::new();
    let mut at=0usize;
    while at<original.len(){
        match original[at]{
            0=>{
                // RFC791 header padding after EOL consists of zero octets.
                if original[at..].iter().any(|v|*v!=0){return Err(FragmentError::Malformed)}
                break
            },
            1=>at+=1, // NOP belongs only to the original first header
            kind=>{
                if at+2>original.len(){return Err(FragmentError::Malformed)}
                let count=usize::from(original[at+1]);
                if count<2||at+count>original.len(){
                    return Err(FragmentError::Malformed)
                }
                if kind&0x80!=0{copied.extend_from_slice(&original[at..at+count])}
                else if nonfirst{return Err(FragmentError::Malformed)}
                at+=count
            },
        }
    }
    while copied.len()%4!=0{copied.push(0)}
    if copied.len()>40{return Err(FragmentError::Malformed)}
    Ok(copied)
}
/// Split an original DF0 IPv4 packet or re-fragment a valid DF0 IP fragment.
/// Preserve original datagram ID and absolute 8-byte offset; the original MF
/// bit is inherited on the final output piece. No reassembly, packet format
/// change, or relaxation of DF1/PMTU. At most 32 pieces, atomically returned.
pub fn fragment_ipv4_df0(packet:&[u8],mtu:usize,max_fragments:usize)
    ->Result<Vec<Vec<u8>>,FragmentError>
{
    let (first_ihl,flags)=parse_ipv4(packet)?;
    if flags&0x4000!=0{return Err(FragmentError::DfSet)}
    let original_offset=usize::from(flags&0x1fff)*8;
    let original_more=flags&0x2000!=0;
    let already_nonfirst=original_offset!=0;
    let payload=&packet[first_ihl..];
    // Every non-final IP fragment must carry a nonempty multiple of eight
    // bytes. A nonfirst final fragment may have an odd-length tail.
    if (original_more||already_nonfirst)&&payload.is_empty()||
        original_more&&payload.len()%8!=0{
        return Err(FragmentError::Malformed)
    }
    let copied=later_fragment_options(&packet[20..first_ihl],already_nonfirst)?;
    // For an input with nonzero original offset all substantive options
    // must already have their copy bit set. Preserve that legal header's
    // alignment NOPs/padding verbatim on ALL subfragments.
    let next_ihl=if already_nonfirst{first_ihl}else{20+copied.len()};
    // The original datagram length includes its first IPv4 header. For a
    // nonfirst input we do not know that header's exact length; its minimum
    // is the fixed header plus the mandatory copied options.
    let first_min=if already_nonfirst{20+copied.len()}else{first_ihl};
    let end=original_offset.checked_add(payload.len()).ok_or(FragmentError::Malformed)?;
    let max_payload=65_535usize-first_min;
    if end>max_payload||original_more&&end==max_payload{
        return Err(FragmentError::Malformed)
    }
    if packet.len()<=mtu{return Err(FragmentError::NoFragmentNeeded)}
    if mtu<68||mtu<first_ihl+8||max_fragments==0||mtu<next_ihl+8{
        return Err(FragmentError::TooSmall)
    }
    let max_fragments=max_fragments.min(32);
    let mut parts=Vec::with_capacity(4);
    let mut offset=0usize;
    while offset<payload.len(){
        let first=offset==0;
        let hlen=if first{first_ihl}else{next_ihl};
        let room=mtu-hlen;
        let last=payload.len()-offset<=room;
        let chunk=if last{payload.len()-offset}else{room&!7};
        let more=!last||original_more;
        if chunk==0||(!last&&chunk<8){return Err(FragmentError::TooSmall)}
        if more&&chunk%8!=0{return Err(FragmentError::Malformed)}
        if parts.len()==max_fragments{return Err(FragmentError::TooManyFragments)}
        let absolute=original_offset.checked_add(offset).ok_or(FragmentError::Malformed)?;
        if absolute%8!=0||absolute/8>0x1fff{return Err(FragmentError::Malformed)}
        let mut frame=vec![0u8;hlen+chunk];
        frame[..20].copy_from_slice(&packet[..20]);
        if first||already_nonfirst{
            frame[20..first_ihl].copy_from_slice(&packet[20..first_ihl]);
        }else{
            frame[20..next_ihl].copy_from_slice(&copied);
        }
        frame[0]=(4<<4)|((hlen/4) as u8);
        frame[2..4].copy_from_slice(&((hlen+chunk) as u16).to_be_bytes());
        // Preserve original DF0 identification, not "repair" PN or LINK ID.
        let fragment_flags=(absolute/8) as u16|if more{0x2000}else{0};
        frame[6..8].copy_from_slice(&fragment_flags.to_be_bytes());
        frame[10..12].fill(0);
        let header_checksum=checksum(&frame[..hlen]);
        frame[10..12].copy_from_slice(&header_checksum.to_be_bytes());
        frame[hlen..].copy_from_slice(&payload[offset..offset+chunk]);
        parts.push(frame);
        offset+=chunk;
    }
    if parts.len()<2{return Err(FragmentError::NoFragmentNeeded)}
    Ok(parts)
}
/// Build an RFC1191 Type3/Code4 response to an already-consumed oversized
/// DF packet. The owner must supply its own trusted router source IPv4 and
/// bounded control credit, not invent it from the remote peer/ciphertext.
/// This pure encoder is NOT an OS delivery receipt.
pub fn icmp_fragmentation_needed(original:&[u8],router_ip:[u8;4],inner_mtu:u16)
    ->Result<Vec<u8>,FragmentError>
{
    let (hlen,flags)=parse_ipv4(original)?;
    if flags&0x4000==0||flags&0x3fff!=0||
        inner_mtu<68||original.len()<=usize::from(inner_mtu){
        return Err(FragmentError::NotEligibleIcmp)
    }
    let src=&original[12..16];
    let dst=&original[16..20];
    if src==[0,0,0,0]||src==[255,255,255,255]||
       src[0]>=224||dst[0]>=224||dst==[255,255,255,255]||
       router_ip==[0,0,0,0]||router_ip[0]>=224{
        return Err(FragmentError::NotEligibleIcmp)
    }
    // No ICMP error caused by another ICMP error (RFC1812).
    if original[9]==1 && hlen<original.len() &&
        matches!(original[hlen],3|4|5|11|12) {
        return Err(FragmentError::NotEligibleIcmp)
    }
    let quote_len=(hlen+8).min(original.len());
    let total=20+8+quote_len;
    let mut reply=vec![0u8;total];
    reply[0]=0x45;
    reply[2..4].copy_from_slice(&(total as u16).to_be_bytes());
    reply[4..6].copy_from_slice(&be16(original,4).wrapping_add(1).to_be_bytes());
    reply[8]=64;
    reply[9]=1;
    reply[12..16].copy_from_slice(&router_ip);
    reply[16..20].copy_from_slice(src);
    reply[20]=3;reply[21]=4;
    reply[26..28].copy_from_slice(&inner_mtu.to_be_bytes());
    reply[28..].copy_from_slice(&original[..quote_len]);
    let c=checksum(&reply[20..]);
    reply[22..24].copy_from_slice(&c.to_be_bytes());
    let c=checksum(&reply[..20]);
    reply[10..12].copy_from_slice(&c.to_be_bytes());
    Ok(reply)
}
#[cfg(test)]
mod tests{
    use super::*;
    fn packet(payload:usize,df:bool,options:&[u8])->Vec<u8>{
        let hlen=20+options.len();
        assert!(options.len()%4==0);
        let mut data=vec![0u8;hlen+payload];
        data[0]=0x40|((hlen/4) as u8);
        data[2..4].copy_from_slice(&((hlen+payload) as u16).to_be_bytes());
        data[4..6].copy_from_slice(&0x2244u16.to_be_bytes());
        data[6..8].copy_from_slice(&(if df{0x4000u16}else{0}).to_be_bytes());
        data[8]=64;data[9]=17;
        data[12..16].copy_from_slice(&[10,8,0,1]);
        data[16..20].copy_from_slice(&[10,8,0,2]);
        data[20..hlen].copy_from_slice(options);
        for (i,byte) in data[hlen..].iter_mut().enumerate(){*byte=(i%251) as u8;}
        let header_checksum=checksum(&data[..hlen]);
        data[10..12].copy_from_slice(&header_checksum.to_be_bytes());
        data
    }
    #[test]
    fn df0_exact_fragment_offsets_options_and_unmodified_udp_payload(){
        let opts=[0x82,4,0xaa,0xbb, 0x44,4,0xcc,0xdd];
        let input=packet(3000,false,&opts);
        let fragments=fragment_ipv4_df0(&input,576,32).unwrap();
        assert_eq!(fragments.len(),6);
        let mut recovered=Vec::new();
        for (i,p) in fragments.iter().enumerate(){
            let hlen=usize::from(p[0]&15)*4;
            assert!(p.len()<=576);
            assert_eq!(checksum(&p[..hlen]),0);
            assert_eq!(be16(p,4),0x2244);
            assert_eq!(usize::from(be16(p,6)&0x1fff)*8,recovered.len());
            if i+1!=fragments.len(){
                assert!(be16(p,6)&0x2000!=0);
                assert_eq!((p.len()-hlen)%8,0);
            }else{assert_eq!(be16(p,6)&0x2000,0)}
            if i==0{assert_eq!(&p[20..hlen],&opts)}
            else{assert_eq!(&p[20..hlen],&opts[..4])}
            recovered.extend_from_slice(&p[hlen..]);
        }
        assert_eq!(recovered,&input[28..]);
        assert_eq!(fragment_ipv4_df0(&input,576,4),Err(FragmentError::TooManyFragments));
        assert_eq!(fragment_ipv4_df0(&packet(100,false,&[]),576,32),
                   Err(FragmentError::NoFragmentNeeded));
    }
    #[test]
    fn df1_uses_correct_icmp3_code4_quote_and_pmtu_and_blocks_error_loop(){
        let input=packet(2600,true,&[]);
        assert_eq!(fragment_ipv4_df0(&input,1200,32),Err(FragmentError::DfSet));
        let reply=icmp_fragmentation_needed(&input,[10,8,0,254],1200).unwrap();
        assert_eq!((&reply[12..16],&reply[16..20]),(&[10,8,0,254][..],&[10,8,0,1][..]));
        assert_eq!((&reply[20..22],be16(&reply,26)),(&[3,4][..],1200));
        assert_eq!(checksum(&reply[..20]),0);
        assert_eq!(checksum(&reply[20..]),0);
        assert_eq!(&reply[28..],&input[..28]);
        let mut fragmented=input.clone();
        fragmented[6..8].copy_from_slice(&0x4001u16.to_be_bytes());
        fragmented[10..12].fill(0);
        let header_checksum=checksum(&fragmented[..20]);
        fragmented[10..12].copy_from_slice(&header_checksum.to_be_bytes());
        assert_eq!(icmp_fragmentation_needed(&fragmented,[10,8,0,254],1200),
                   Err(FragmentError::NotEligibleIcmp));
    }
    #[test]
    fn malformed_header_checksum_and_tampered_options_are_rejected(){
        let mut input=packet(2000,false,&[]);
        input[2]=0;
        assert_eq!(fragment_ipv4_df0(&input,1200,32),Err(FragmentError::Malformed));
        input=packet(2000,false,&[]);
        input[8]=1;
        assert_eq!(fragment_ipv4_df0(&input,1200,32),Err(FragmentError::BadChecksum));
        input=packet(2000,false,&[0x82,1,0,0]);
        assert_eq!(fragment_ipv4_df0(&input,1200,32),Err(FragmentError::Malformed));
    }
    fn set_flags(mut input:Vec<u8>,flags:u16)->Vec<u8>{
        let hlen=usize::from(input[0]&15)*4;
        input[6..8].copy_from_slice(&flags.to_be_bytes());
        input[10..12].fill(0);
        let c=checksum(&input[..hlen]);
        input[10..12].copy_from_slice(&c.to_be_bytes());
        input
    }
    #[test]
    fn h3281_original_shared_tun_1388_fragments_refragment_to_small_lease(){
        let original=packet(4099,false,&[]);
        let before=fragment_ipv4_df0(&original,1389,32).unwrap();
        assert_eq!(before[0].len(),1388);
        assert_eq!(be16(&before[0],6),0x2000);
        assert_eq!(be16(&before[1],6)&0x1fff,171);
        let mut after=Vec::new();
        for fragment in &before{
            if fragment.len()>1209{after.extend(fragment_ipv4_df0(fragment,1209,32).unwrap());}
            else{after.push(fragment.clone());}
        }
        assert!(after.len()>before.len());
        let mut recovered=Vec::new();
        for (i,p) in after.iter().enumerate(){
            let hlen=usize::from(p[0]&15)*4;
            assert_eq!(checksum(&p[..hlen]),0);
            assert_eq!(be16(p,4),0x2244);
            assert_eq!(usize::from(be16(p,6)&0x1fff)*8,recovered.len());
            assert_eq!(be16(p,6)&0x2000!=0,i+1!=after.len());
            if i+1!=after.len(){assert_eq!((p.len()-hlen)%8,0);}
            assert!(p.len()<=1209);
            recovered.extend_from_slice(&p[hlen..]);
        }
        assert_eq!(recovered,&original[20..]);
        // The last piece of the ORIGINAL first fragment remains MF=1.
        let first_parts=fragment_ipv4_df0(&before[0],1209,32).unwrap();
        assert_eq!(first_parts.len(),2);
        assert_ne!(be16(first_parts.last().unwrap(),6)&0x2000,0);
    }
    #[test]
    fn h3281_nonfirst_final_odd_tail_and_copied_option_alignment(){
        let opts=[1,0x82,4,0xaa,0xbb,0,0,0];
        let input=set_flags(packet(1403,false,&opts),171);
        let parts=fragment_ipv4_df0(&input,900,32).unwrap();
        assert_eq!(parts.len(),2);
        let mut offset=171*8;
        let mut recovered=Vec::new();
        for (i,p) in parts.iter().enumerate(){
            let hlen=usize::from(p[0]&15)*4;
            assert_eq!(&p[20..hlen],&opts);
            assert_eq!(be16(p,4),0x2244);
            assert_eq!(checksum(&p[..hlen]),0);
            assert_eq!(usize::from(be16(p,6)&0x1fff)*8,offset);
            assert_eq!(be16(p,6)&0x2000!=0,i==0);
            offset+=p.len()-hlen;recovered.extend_from_slice(&p[hlen..]);
        }
        assert_eq!(recovered,&input[28..]);
        let first=set_flags(packet(1360,false,&[0x82,4,0xaa,0xbb,0x44,4,0xcc,0xdd]),0x2000);
        let parts=fragment_ipv4_df0(&first,800,32).unwrap();
        assert_eq!(&parts[0][20..28],&first[20..28]);
        assert_eq!(&parts[1][20..24],&first[20..24]);
        assert_eq!(be16(&parts[1],6)&0x2000,0x2000);
    }
    #[test]
    fn h3281_reject_malformed_fragment_geometry_options_and_bound(){
        assert_eq!(fragment_ipv4_df0(&set_flags(packet(1401,false,&[]),0x2000),900,32),Err(FragmentError::Malformed));
        assert_eq!(fragment_ipv4_df0(&set_flags(packet(0,false,&[]),1),900,32),Err(FragmentError::Malformed));
        assert_eq!(fragment_ipv4_df0(&set_flags(packet(8,false,&[]),0x1fff),900,32),Err(FragmentError::Malformed));
        assert_eq!(fragment_ipv4_df0(&set_flags(packet(1400,false,&[0x44,4,1,2]),171),900,32),Err(FragmentError::Malformed));
        assert_eq!(fragment_ipv4_df0(&packet(1400,false,&[0,1,0,0]),900,32),Err(FragmentError::Malformed));
        assert_eq!(fragment_ipv4_df0(&set_flags(packet(1400,false,&[]),0x4001),900,32),Err(FragmentError::DfSet));
        assert_eq!(fragment_ipv4_df0(&packet(2000,false,&[]),68,usize::MAX),Err(FragmentError::TooManyFragments));
        assert_eq!(fragment_ipv4_df0(&set_flags(packet(80,false,&[]),0x2000|171),900,32),Err(FragmentError::NoFragmentNeeded));
    }

}
