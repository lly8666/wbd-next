//! Complete native IPv6/TCP-looking outer packets, not IPv6 business traffic.
//! Uses the original frozen record, TCP presentation and ACK/SACK semantics.
//! No allocation, fragment/extension-header processing, TLS or socket I/O.
//! The authenticated cold owner supplies both 128-bit endpoint addresses.
use std::net::Ipv6Addr;
use crate::ipv4_tcp::{self, PacketPersona, Presentation, SackRange32, WireMeasure, TCP_DATA_FLAGS};
use crate::rx_ipv4_tcp::{self, RxError, UnauthenticatedAck, UnauthenticatedData};
use wbd_types::buffer_contract::{driver_read, FrozenRecordHandle};

pub const IPV6_HEADER_LEN: usize = 40;
pub const TCP_HEADER_LEN: usize = 20;
pub const BASE_OVERHEAD: usize = IPV6_HEADER_LEN + TCP_HEADER_LEN;
pub const MAX_HEADER_LEN: usize = BASE_OVERHEAD + 40;
const TCP_PROTOCOL: u8 = 6;

#[derive(Clone, Copy, Debug)]
pub struct Ipv6Tuple<'a> {
    pub src_ip: &'a [u8; 16],
    pub dst_ip: &'a [u8; 16],
    pub src_port: u16,
    pub dst_port: u16,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PacketError {
    InvalidTuple, InvalidPort, EmptyRecord, UnsupportedOptions,
    PayloadTooLong, MtuExceeded { required: usize, mtu: usize },
    ScratchTooSmall { required: usize, available: usize },
}

fn native_unicast(ip: &[u8; 16]) -> bool {
    let ip = Ipv6Addr::from(*ip);
    !ip.is_unspecified() && !ip.is_multicast() && ip.to_ipv4_mapped().is_none()
}

pub(crate) fn check_tuple(t: Ipv6Tuple<'_>) -> Result<(), PacketError> {
    if !native_unicast(t.src_ip) || !native_unicast(t.dst_ip) {
        return Err(PacketError::InvalidTuple);
    }
    if t.src_port == 0 || t.dst_port == 0 { return Err(PacketError::InvalidPort); }
    Ok(())
}

pub fn measure(record_len: usize, authenticated_options: Option<&[u8]>)
    -> Result<WireMeasure, PacketError>
{
    if record_len == 0 { return Err(PacketError::EmptyRecord); }
    let options = authenticated_options.unwrap_or(&[]);
    ipv4_tcp::check_options(options).map_err(|_| PacketError::UnsupportedOptions)?;
    let overhead = BASE_OVERHEAD + options.len();
    let required = overhead.checked_add(record_len).ok_or(PacketError::PayloadTooLong)?;
    // IPv6 Payload Length excludes the fixed 40-byte IPv6 header.
    if required - IPV6_HEADER_LEN > usize::from(u16::MAX) {
        return Err(PacketError::PayloadTooLong);
    }
    Ok(WireMeasure { required, overhead })
}

fn check_capacity(required: usize, mtu: usize, available: usize, scratch_need: usize)
    -> Result<(), PacketError>
{
    if required > mtu { return Err(PacketError::MtuExceeded { required, mtu }); }
    if scratch_need > available {
        return Err(PacketError::ScratchTooSmall { required: scratch_need, available });
    }
    Ok(())
}

// The 32-bit pseudo-header upper-layer length includes TCP header/options,
// not the IPv6 header. With no jumbograms its upper 16 bits are zero.
fn checksum_seed(t: Ipv6Tuple<'_>, tcp_len: usize) -> u64 {
    ipv4_tcp::sum_words(t.src_ip) + ipv4_tcp::sum_words(t.dst_ip)
        + (tcp_len >> 16) as u64 + (tcp_len & 0xffff) as u64 + u64::from(TCP_PROTOCOL)
}

fn write_header(
    t: Ipv6Tuple<'_>, p: Presentation, seq: u32, flags: u8,
    options: &[u8], required: usize, header: &mut [u8],
) {
    header.fill(0);
    let (ip, tcp) = header.split_at_mut(IPV6_HEADER_LEN);
    ip[0] = 0x60;
    ip[4..6].copy_from_slice(&((required - IPV6_HEADER_LEN) as u16).to_be_bytes());
    ip[6] = TCP_PROTOCOL;
    ip[7] = p.persona.ttl();
    ip[8..24].copy_from_slice(t.src_ip);
    ip[24..40].copy_from_slice(t.dst_ip);
    tcp[0..2].copy_from_slice(&t.src_port.to_be_bytes());
    tcp[2..4].copy_from_slice(&t.dst_port.to_be_bytes());
    tcp[4..8].copy_from_slice(&seq.to_be_bytes());
    tcp[8..12].copy_from_slice(&p.ack32.to_be_bytes());
    tcp[12] = (((TCP_HEADER_LEN + options.len()) / 4) as u8) << 4;
    tcp[13] = flags;
    tcp[14..16].copy_from_slice(&p.advertised_window.to_be_bytes());
    tcp[TCP_HEADER_LEN..].copy_from_slice(options);
}

fn finish_contiguous(t: Ipv6Tuple<'_>, packet: &mut [u8]) {
    let tcp = &mut packet[IPV6_HEADER_LEN..];
    let sum = checksum_seed(t, tcp.len()) + ipv4_tcp::sum_words(tcp);
    tcp[16..18].copy_from_slice(&ipv4_tcp::finish_checksum(sum).to_be_bytes());
}

pub fn build_bytes<'b>(
    t: Ipv6Tuple<'_>, p: Presentation, seq: u64, wire: &[u8],
    options: Option<&[u8]>, mtu: usize, scratch: &'b mut [u8],
) -> Result<&'b [u8], PacketError> {
    check_tuple(t)?;
    let plan = measure(wire.len(), options)?;
    check_capacity(plan.required, mtu, scratch.len(), plan.required)?;
    let packet = &mut scratch[..plan.required];
    packet[plan.overhead..].copy_from_slice(wire);
    write_header(t, p, seq as u32, TCP_DATA_FLAGS, options.unwrap_or(&[]),
                 plan.required, &mut packet[..plan.overhead]);
    finish_contiguous(t, packet);
    Ok(packet)
}

pub fn build<'b, H: FrozenRecordHandle>(
    t: Ipv6Tuple<'_>, p: Presentation, record: &H, options: Option<&[u8]>,
    mtu: usize, scratch: &'b mut [u8],
) -> Result<&'b [u8], PacketError> {
    build_bytes(t, p, record.metadata().seq.0, driver_read(record).wire,
                options, mtu, scratch)
}

/// Native WinXDP can stage ciphertext directly at BASE_OVERHEAD.
pub fn finish_bytes_in_place<'b>(
    t: Ipv6Tuple<'_>, p: Presentation, seq: u64, wire_len: usize,
    mtu: usize, scratch: &'b mut [u8],
) -> Result<&'b [u8], PacketError> {
    check_tuple(t)?;
    let plan = measure(wire_len, None)?;
    check_capacity(plan.required, mtu, scratch.len(), plan.required)?;
    let packet = &mut scratch[..plan.required];
    write_header(t, p, seq as u32, TCP_DATA_FLAGS, &[], plan.required,
                 &mut packet[..plan.overhead]);
    finish_contiguous(t, packet);
    Ok(packet)
}

/// Header-only counterpart for ready-only native scatter/gather.
/// Frozen ciphertext is read for the checksum, never copied/resealed here.
pub fn build_scatter_header<H: FrozenRecordHandle>(
    t: Ipv6Tuple<'_>, p: Presentation, record: &H, options: Option<&[u8]>,
    mtu: usize, header: &mut [u8],
) -> Result<usize, PacketError> {
    check_tuple(t)?;
    let wire = driver_read(record).wire;
    let plan = measure(wire.len(), options)?;
    check_capacity(plan.required, mtu, header.len(), plan.overhead)?;
    let header = &mut header[..plan.overhead];
    write_header(t, p, record.metadata().seq.0 as u32, TCP_DATA_FLAGS,
                 options.unwrap_or(&[]), plan.required, header);
    let tcp = &mut header[IPV6_HEADER_LEN..];
    let sum = checksum_seed(t, plan.required - IPV6_HEADER_LEN)
        + ipv4_tcp::sum_words(tcp) + ipv4_tcp::sum_words(wire);
    tcp[16..18].copy_from_slice(&ipv4_tcp::finish_checksum(sum).to_be_bytes());
    Ok(plan.overhead)
}

/// ACK/SACK stays an unauthenticated presentation hint. No AEAD PN consumed.
pub fn build_presentation_ack_sack<'a>(
    t: Ipv6Tuple<'_>, seq32: u32, ack32: u32, persona: PacketPersona,
    mtu: usize, sacks: &[SackRange32], scratch: &'a mut [u8],
) -> Result<&'a [u8], PacketError> {
    check_tuple(t)?;
    if sacks.len() > 4 || sacks.iter().any(|r| r.start == r.end) {
        return Err(PacketError::UnsupportedOptions);
    }
    let mut storage = [0u8; 36];
    let opt_len = if sacks.is_empty() { 0 } else { 4 + 8*sacks.len() };
    if opt_len != 0 {
        storage[..4].copy_from_slice(&[1, 1, 5, (2+8*sacks.len()) as u8]);
        for (i, range) in sacks.iter().enumerate() {
            let at = 4 + 8*i;
            storage[at..at+4].copy_from_slice(&range.start.to_be_bytes());
            storage[at+4..at+8].copy_from_slice(&range.end.to_be_bytes());
        }
    }
    let required = BASE_OVERHEAD + opt_len;
    check_capacity(required, mtu, scratch.len(), required)?;
    let packet = &mut scratch[..required];
    write_header(t, Presentation { ack32, advertised_window: 65535, ip_id: 0, persona },
                 seq32, 0x10, &storage[..opt_len], required, packet);
    finish_contiguous(t, packet);
    Ok(packet)
}

#[derive(Clone, Copy, Debug)]
pub struct TrustedRx<'a> {
    pub tuple: Ipv6Tuple<'a>,
    pub mtu: usize,
    pub authenticated_options: Option<&'a [u8]>,
}

// The kernel delivers a complete IPv6 packet, with a fixed native IPv6
// header and next-header TCP. WBD does not generate fragmentation or
// extension headers. The DATA fast path still relies on M3 AEAD/replay,
// not an extra O(ciphertext) checksum traversal on each received record.
fn tcp_view<'a>(packet: &'a [u8], trusted: TrustedRx<'_>)
    -> Result<&'a [u8], RxError>
{
    let t = trusted.tuple;
    check_tuple(t).map_err(|_| RxError::InvalidTrustedTuple)?;
    if packet.len() > IPV6_HEADER_LEN + usize::from(u16::MAX) { return Err(RxError::TooLong); }
    if packet.len() > trusted.mtu {
        return Err(RxError::ExceedsMtu { actual: packet.len(), mtu: trusted.mtu });
    }
    if packet.len() < BASE_OVERHEAD { return Err(RxError::TooShort); }
    if packet[0] >> 4 != 6 { return Err(RxError::WrongVersionOrIhl); }
    if packet[6] != TCP_PROTOCOL { return Err(RxError::WrongProtocol); }
    if packet[7] == 0 { return Err(RxError::WrongIpHeader); }
    if usize::from(rx_ipv4_tcp::be16(&packet[4..6])) != packet.len()-IPV6_HEADER_LEN {
        return Err(RxError::TotalLengthMismatch);
    }
    if &packet[8..24] != t.src_ip || &packet[24..40] != t.dst_ip {
        return Err(RxError::WrongTuple);
    }
    let tcp = &packet[IPV6_HEADER_LEN..];
    if rx_ipv4_tcp::be16(&tcp[..2]) != t.src_port || rx_ipv4_tcp::be16(&tcp[2..4]) != t.dst_port {
        return Err(RxError::WrongTuple);
    }
    Ok(tcp)
}

fn checksum_valid(t: Ipv6Tuple<'_>, tcp: &[u8]) -> bool {
    rx_ipv4_tcp::checksum_is_valid(rx_ipv4_tcp::add_bytes(checksum_seed(t, tcp.len()), tcp))
}

pub fn parse_data_packet<'a>(packet: &'a [u8], trusted: TrustedRx<'_>)
    -> Result<UnauthenticatedData<'a>, RxError>
{
    parse_data(packet, trusted, true)
}

pub fn parse_data_packet_fast<'a>(packet: &'a [u8], trusted: TrustedRx<'_>)
    -> Result<UnauthenticatedData<'a>, RxError>
{
    parse_data(packet, trusted, false)
}

fn parse_data<'a>(packet: &'a [u8], trusted: TrustedRx<'_>, strict: bool)
    -> Result<UnauthenticatedData<'a>, RxError>
{
    let opts = trusted.authenticated_options.unwrap_or(&[]);
    if strict && !rx_ipv4_tcp::valid_options(opts) { return Err(RxError::InvalidTrustedOptions); }
    let tcp = tcp_view(packet, trusted)?;
    let header = usize::from(tcp[12] >> 4)*4;
    if !(TCP_HEADER_LEN..=TCP_HEADER_LEN+40).contains(&header) || header > tcp.len() {
        return Err(RxError::InvalidTcpHeader);
    }
    if tcp[13] != TCP_DATA_FLAGS { return Err(RxError::InvalidDataFlags); }
    if header == tcp.len() { return Err(RxError::EmptyData); }
    if strict {
        if tcp[12] & 15 != 0 || tcp[18] != 0 || tcp[19] != 0 { return Err(RxError::InvalidTcpHeader); }
        if &tcp[TCP_HEADER_LEN..header] != opts { return Err(RxError::UnsupportedOptions); }
        if !checksum_valid(trusted.tuple, tcp) { return Err(RxError::TcpChecksum); }
    }
    Ok(UnauthenticatedData {
        ciphertext: &tcp[header..], seq32: rx_ipv4_tcp::be32(&tcp[4..8]),
        presentation_ack32: rx_ipv4_tcp::be32(&tcp[8..12]),
        presentation_window: rx_ipv4_tcp::be16(&tcp[14..16]),
        ip_id: 0, // IPv6 has no IP identification outside a fragment header.
        ip_header_len: IPV6_HEADER_LEN, tcp_header_len: header,
    })
}

pub fn parse_ack_packet(packet: &[u8], trusted: TrustedRx<'_>, sack_negotiated: bool)
    -> Result<UnauthenticatedAck, RxError>
{
    let tcp = tcp_view(packet, trusted)?;
    let header = usize::from(tcp[12] >> 4)*4;
    if tcp[12]&15 != 0 || !(TCP_HEADER_LEN..=TCP_HEADER_LEN+40).contains(&header)
        || header != tcp.len() || tcp[18] != 0 || tcp[19] != 0 {
        return Err(RxError::InvalidTcpHeader);
    }
    if tcp[13] != 0x10 { return Err(RxError::InvalidDataFlags); }
    let opts = &tcp[TCP_HEADER_LEN..];
    let mut sacks = [SackRange32 { start: 0, end: 0 }; 4];
    let mut count = 0usize;
    if !opts.is_empty() {
        if !sack_negotiated || opts.len() < 12 || opts.len() > 36 || (opts.len()-4)%8 != 0 {
            return Err(RxError::UnsupportedOptions);
        }
        count = (opts.len()-4)/8;
        if opts[..4] != [1, 1, 5, (2+8*count) as u8] { return Err(RxError::UnsupportedOptions); }
        for (i, slot) in sacks.iter_mut().take(count).enumerate() {
            let at = 4 + 8*i;
            *slot = SackRange32 {
                start: rx_ipv4_tcp::be32(&opts[at..at+4]), end: rx_ipv4_tcp::be32(&opts[at+4..at+8]),
            };
            if slot.start == slot.end { return Err(RxError::UnsupportedOptions); }
        }
    }
    if !checksum_valid(trusted.tuple, tcp) { return Err(RxError::TcpChecksum); }
    Ok(UnauthenticatedAck {
        seq32: rx_ipv4_tcp::be32(&tcp[4..8]), ack32: rx_ipv4_tcp::be32(&tcp[8..12]),
        sacks, sack_count: count as u8,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    const SRC: [u8;16] = [0x20,1,0x0d,0xb8,0,1,0,0,0,0,0,0,0,0,0,2];
    const DST: [u8;16] = [0x20,1,0x0d,0xb8,0,2,0,0,0,0,0,0,0,0,0,3];
    fn tuple() -> Ipv6Tuple<'static> { Ipv6Tuple { src_ip:&SRC,dst_ip:&DST,src_port:43000,dst_port:443 } }
    fn presentation() -> Presentation { Presentation { ack32:123,advertised_window:65535,ip_id:33,persona:PacketPersona::Windows11 } }
    fn trusted() -> TrustedRx<'static> { TrustedRx { tuple:tuple(),mtu:1460,authenticated_options:None } }

    // Independent pseudoheader oracle, byte-wise, explicit 32-bit length.
    fn oracle(packet:&[u8]) -> u16 {
        let mut b = Vec::new();
        b.extend_from_slice(&packet[8..40]);
        b.extend_from_slice(&((packet.len()-40) as u32).to_be_bytes());
        b.extend_from_slice(&[0,0,0,6]);
        b.extend_from_slice(&packet[40..]);
        if b.len()%2!=0 { b.push(0); }
        let mut sum:u64=b.chunks_exact(2).map(|w| ((w[0] as u64)<<8)|(w[1] as u64)).sum();
        while sum>>16!=0 { sum=(sum&0xffff)+(sum>>16); }
        !(sum as u16)
    }
    #[test]
    fn ipv6_tcp_data_and_ack_odd_bytes_and_exact_mtu() {
        let mut scratch=[0u8;1500];
        let payload=[0x11,0x22,0x33,0x44,0x55];
        let packet=build_bytes(tuple(),presentation(),0x1_0000_0003,&payload,None,1460,&mut scratch).unwrap();
        assert_eq!(packet.len(),65);
        assert_eq!(&packet[..8], &[0x60,0,0,0,0,25,6,128]);
        assert_eq!(oracle(packet),0);
        let data=parse_data_packet(packet,trusted()).unwrap();
        assert_eq!((data.seq32,data.presentation_ack32,data.ciphertext),(3,123,&payload[..]));
        assert_eq!(parse_data_packet_fast(packet,trusted()).unwrap(),data);
        let mut bad=packet.to_vec(); bad[64]^=1;
        assert_eq!(parse_data_packet(&bad,trusted()),Err(RxError::TcpChecksum));
        assert!(parse_data_packet_fast(&bad,trusted()).is_ok()); // M3 still must authenticate
        let mut extended=packet.to_vec();extended[6]=44;
        assert_eq!(parse_data_packet_fast(&extended,trusted()),Err(RxError::WrongProtocol));
        let mut wrong=packet.to_vec();wrong[23]^=1;
        assert_eq!(parse_data_packet_fast(&wrong,trusted()),Err(RxError::WrongTuple));
        let ranges=[SackRange32{start:100,end:200},SackRange32{start:300,end:400}];
        let ack=build_presentation_ack_sack(tuple(),12,34,PacketPersona::Legacy,1460,&ranges,&mut scratch).unwrap();
        assert_eq!(oracle(ack),0);
        let got=parse_ack_packet(ack,trusted(),true).unwrap();
        assert_eq!((got.seq32,got.ack32,got.sacks()),(12,34,&ranges[..]));
        assert_eq!(parse_ack_packet(ack,trusted(),false),Err(RxError::UnsupportedOptions));
        assert_eq!(build_bytes(tuple(),presentation(),1,&[0u8;1400],None,1460,&mut scratch).unwrap().len(),1460);
        assert_eq!(build_bytes(tuple(),presentation(),1,&[0u8;1401],None,1460,&mut scratch),Err(PacketError::MtuExceeded{required:1461,mtu:1460}));
    }

    #[test]
    fn ipv6_tcp_scatter_and_in_place_match_frozen_bytes() {
        use wbd_types::{BufferKey,LaneKey,RecordPn,SeqOffset,TunnelKey};
        use wbd_types::buffer_contract::{BufferOrigin,FrozenMetadata};
        #[derive(Clone)]
        struct Frozen(Vec<u8>);
        impl FrozenRecordHandle for Frozen {
            fn origin(&self)->BufferOrigin{BufferOrigin{owner_arena:7,key:BufferKey{slot:1,generation:1}}}
            fn metadata(&self)->FrozenMetadata{FrozenMetadata{
                lane:LaneKey{tunnel:TunnelKey{slot:1,generation:1},slot:2,generation:1},
                seq:SeqOffset(0x1_0000_0003),pn:RecordPn(99),carrier_snapshot:8}}
            fn bytes(&self)->&[u8]{&self.0}
        }
        let record=Frozen(vec![0x31;1399]);
        let mut scratch=[0u8;1500];
        let wire=build(tuple(),presentation(),&record,None,1460,&mut scratch).unwrap().to_vec();
        let mut h=[0u8;MAX_HEADER_LEN];
        let n=build_scatter_header(tuple(),presentation(),&record,None,1460,&mut h).unwrap();
        assert_eq!(n,60);
        assert_eq!(&h[..n],&wire[..n]);
        scratch[60..60+record.0.len()].copy_from_slice(&record.0);
        assert_eq!(finish_bytes_in_place(tuple(),presentation(),0x1_0000_0003,record.0.len(),1460,&mut scratch).unwrap(),&wire[..]);
        assert_eq!(oracle(&wire),0);
    }
}
