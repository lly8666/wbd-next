//! Linux TUN -> Rust, local virtio metadata only. No vnet header or oversized
//! packet escapes this boundary. One scratch buffer is consumed in order.
use super::*;
use crate::ipv4_tcp::{finish_checksum, sum_words};

const NEEDS_CSUM: u8 = 1;
const DATA_VALID: u8 = 2;
const TCPV4: u8 = 1;
const ECN: u8 = 128;
fn be16(b: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([b[i], b[i + 1]])
}
fn le16(b: &[u8], i: usize) -> usize {
    usize::from(u16::from_le_bytes([b[i], b[i + 1]]))
}

#[derive(Clone, Copy, Default)]
pub struct IngressLayout {
    ip: usize,
    head: usize,
    mss: usize,
    flags: u8,
}
impl IngressLayout {
    pub fn aggregated(&self) -> bool {
        self.mss != 0
    }

    // Only Linux's own TCPv4 GSO is requested. A non-GSO frame can still
    // carry CHECKSUM_PARTIAL (notably UDP, SYNs and pure ACKs).
    pub(super) fn parse(v: &[u8; VNET_LEN], p: &mut [u8]) -> Option<Self> {
        if !ipv4_contract(p) || v[0] & !(NEEDS_CSUM | DATA_VALID) != 0 {
            return None;
        }
        let ip = usize::from(p[0] & 15) * 4;
        if v[1] == 0 {
            if v[0] & NEEDS_CSUM != 0 {
                let start = le16(v, 6);
                let field = start + le16(v, 8);
                if start < ip || field + 2 > p.len() {
                    return None;
                }
                // Linux supplied the pseudo-header seed in the checksum field.
                let mut c = finish_checksum(sum_words(&p[start..]));
                if c == 0 && p[9] == 17 {
                    c = 0xffff
                }
                p[field..field + 2].copy_from_slice(&c.to_be_bytes());
            }
            return Some(Self::default());
        }
        if (v[1] & !ECN) != TCPV4
            || p[9] != 6
            || be16(p, 6) & 0x3fff != 0
            || p.len() < ip + 20
            || (v[0] & NEEDS_CSUM != 0 && (le16(v, 6) != ip || le16(v, 8) != 16))
        {
            return None;
        }
        // hdr_len is a linear-buffer hint, not necessarily the TCP payload offset.
        let tcp = usize::from(p[ip + 12] >> 4) * 4;
        let head = ip + tcp;
        let flags = p[ip + 13];
        let mss = le16(v, 4);
        if tcp < 20 || head >= p.len() || mss == 0 || flags & 0x26 != 0 {
            return None;
        }
        Some(Self {
            ip,
            head,
            mss,
            flags,
        })
    }

    // The callback consumes each segment synchronously. Move ONLY the header
    // over already-consumed bytes. Unread payload is never moved or aliased.
    pub fn visit(&self, p: &mut [u8], mut emit: impl FnMut(&[u8])) {
        if !self.aggregated() {
            emit(p);
            return;
        }
        let (ip, h) = (self.ip, self.head);
        let mut id = be16(p, 4);
        let seq = u32::from_be_bytes(p[ip + 4..ip + 8].try_into().unwrap());
        let pseudo = sum_words(&p[12..20]) + 6;
        let mut off = 0;
        loop {
            let n = (p.len() - off).min(h + self.mss);
            let last = off + n == p.len();
            let seg = &mut p[off..off + n];
            seg[2..4].copy_from_slice(&(n as u16).to_be_bytes());
            seg[4..6].copy_from_slice(&id.to_be_bytes());
            seg[10..12].fill(0);
            let sum = finish_checksum(sum_words(&seg[..ip]));
            seg[10..12].copy_from_slice(&sum.to_be_bytes());
            seg[ip + 4..ip + 8].copy_from_slice(&seq.wrapping_add(off as u32).to_be_bytes());
            // FIN & PSH on the tail, CWR on the first segment only.
            seg[ip + 13] = self.flags
                & (if last { 0xff } else { !0x09 })
                & (if off == 0 { 0xff } else { !0x80 });
            seg[ip + 16..ip + 18].fill(0);
            let sum = finish_checksum(pseudo + (n - ip) as u64 + sum_words(&seg[ip..]));
            seg[ip + 16..ip + 18].copy_from_slice(&sum.to_be_bytes());
            emit(seg);
            if last {
                break;
            }
            p.copy_within(off..off + h, off + self.mss);
            off += self.mss;
            id = id.wrapping_add(1);
        }
    }
}

impl ScopedTunSink {
    /// Only the shared VNET client reader opts in, before any reader starts.
    /// The previous TUNSETOFFLOAD=0 configuration remains on refusal.
    pub fn enable_tcp4_ingress(&self) -> Result<bool, TunError> {
        if !self.vnet || !cfg!(target_os = "linux") {
            return Ok(false);
        }
        const TUNSETOFFLOAD: usize = 0x400454d0;
        const CSUM_TSO4: usize = 1 | 2;
        // SAFETY: owned validated TUN fd; TUNSETOFFLOAD takes a value, not a pointer.
        if unsafe { ioctl(self.fd.as_raw_fd(), TUNSETOFFLOAD as _, CSUM_TSO4) } < 0 {
            return Err(TunError::Kernel(
                io::Error::last_os_error().raw_os_error().unwrap_or(5),
            ));
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Independent Internet checksum oracle over a constructed pseudo-header.
    fn fold(b: &[u8]) -> u16 {
        let mut s = 0u32;
        for (i, x) in b.iter().enumerate() {
            s += (*x as u32) << if i % 2 == 0 { 8 } else { 0 };
            s = (s & 65535) + (s >> 16);
        }
        s as u16
    }
    fn pseudo(p: &[u8], ip: usize) -> Vec<u8> {
        let mut b = p[12..20].to_vec();
        b.extend([0, p[9]]);
        b.extend(((p.len() - ip) as u16).to_be_bytes());
        b
    }
    fn packet(n: usize) -> Vec<u8> {
        let mut b = vec![0u8; n];
        b[0] = 0x45;
        b[2..4].copy_from_slice(&(n as u16).to_be_bytes());
        b[4..6].fill(255);
        b[6] = 0x40;
        b[8] = 64;
        b[9] = 6;
        b[12..20].copy_from_slice(&[10, 1, 2, 3, 10, 2, 3, 4]);
        b
    }
    #[test]
    fn aggregate_wrap_options_odd_tail_and_tiny_mss() {
        for (ip, tcp, mss, total) in [
            (20, 20, 1300, 65000),
            (24, 32, 1299, 2603),
            (20, 32, 31, 93),
            (20, 20, 1350, 91),
        ] {
            let h = ip + tcp;
            let mut p = packet(h + total);
            p[0] = 0x40 | (ip / 4) as u8;
            p[20..ip].fill(1);
            p[ip + 4..ip + 8].copy_from_slice(&(u32::MAX - 16).to_be_bytes());
            p[ip + 12] = (tcp as u8 / 4) << 4;
            p[ip + 13] = 0x99;
            p[ip + 20..h].fill(1);
            for (i, b) in p[h..].iter_mut().enumerate() {
                *b = (i % 251) as u8
            }
            let original = p.clone();
            let mut v = [1, 0x81, 255, 255, 0, 0, ip as u8, 0, 16, 0];
            v[4..6].copy_from_slice(&(mss as u16).to_le_bytes());
            let mut done = 0;
            let mut i = 0u16;
            IngressLayout::parse(&v, &mut p)
                .unwrap()
                .visit(&mut p, |s| {
                    assert_eq!(s.len() - h, (total - done).min(mss));
                    assert_eq!(be16(s, 2) as usize, s.len());
                    assert_eq!(be16(s, 4), 65535u16.wrapping_add(i));
                    assert_eq!(fold(&s[..ip]), 65535);
                    assert_eq!(fold(&[pseudo(s, ip), s[ip..].to_vec()].concat()), 65535);
                    assert_eq!(&s[ip + 20..h], &original[ip + 20..h]);
                    assert_eq!(
                        &s[ip + 4..ip + 8],
                        &(u32::MAX - 16).wrapping_add(done as u32).to_be_bytes()
                    );
                    assert_eq!(s[ip + 13] & 128, if done == 0 { 128 } else { 0 });
                    assert_eq!(&s[h..], &original[h + done..done + s.len()]);
                    done += s.len() - h;
                    i += 1;
                    assert_eq!(s[ip + 13] & 9, if done == total { 9 } else { 0 });
                });
            assert_eq!(done, total);
        }
    }
    #[test]
    fn ordinary_and_partial_udp_and_tcp() {
        for (protocol, field, n) in [(6, 16, 40), (17, 6, 43)] {
            let mut p = packet(n);
            p[9] = protocol;
            let saved = p.clone();
            assert!(!IngressLayout::parse(&[0; 10], &mut p).unwrap().aggregated());
            assert_eq!(saved, p);
            let ph = pseudo(&p, 20);
            p[20 + field..22 + field].copy_from_slice(&fold(&ph).to_be_bytes());
            let v = [1, 0, 0, 0, 0, 0, 20, 0, field as u8, 0];
            assert!(!IngressLayout::parse(&v, &mut p).unwrap().aggregated());
            assert_eq!(fold(&[ph, p[20..].to_vec()].concat()), 65535);
        }
    }
    #[test]
    fn reject_malformed_before_emission() {
        let mut p = packet(1400);
        p[32] = 0x50;
        for (kind, mss, start, off) in [
            (4, 30, 20, 16),
            (1, 0, 20, 16),
            (1, 30, 22, 16),
            (0, 0, 20, 255),
        ] {
            let mut a = p.clone();
            let mut v = [1, kind, 0, 0, mss, 0, start, 0, off, 0];
            if kind == 0 {
                v[9] = 255;
            }
            assert!(IngressLayout::parse(&v, &mut a).is_none());
        }
        let v = [1, 1, 0, 0, 20, 0, 20, 0, 16, 0];
        p[6] = 0x20;
        assert!(IngressLayout::parse(&v, &mut p).is_none());
        p[6] = 0;
        p[32] = 0x40;
        assert!(IngressLayout::parse(&v, &mut p).is_none());
        assert!(IngressLayout::parse(&v, &mut p[..19]).is_none());
    }
}
