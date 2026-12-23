//! Android AF_PACKET only. One control buffer per receive slot. The driver
//! may supply CHECKSUM_PARTIAL on both Wi-Fi and raw-IP mobile interfaces.
//! No state lives beyond the syscall and no metadata comes from a second fd.
use super::{CIovec, CMsghdr, RawFd, MSG_CTRUNC, MSG_DONTWAIT, MSG_TRUNC};
use crate::ipv4_tcp::{finish_checksum, sum_words};
use std::mem::size_of;

pub(crate) const SOL_PACKET: i32 = 263;
pub(crate) const PACKET_AUXDATA: i32 = 8;
const NOT_READY: u32 = 1 << 3;
const VALID: u32 = 1 << 7;

// Native cmsghdr + tpacket_auxdata + CMSG_ALIGN padding. This driver only
// targets 64-bit Linux/Android. No timestamp or other control option enabled.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct Aux {
    len: usize,
    level: i32,
    kind: i32,
    status: u32,
    rest: [u8; 16],
    pad: u32,
}
const _: () = assert!(size_of::<Aux>() == 40);

impl Aux {
    pub(super) fn attach(&mut self, header: &mut CMsghdr) {
        header.msg_control = std::ptr::from_mut(self).cast();
        header.msg_controllen = size_of::<Self>();
    }

    #[inline]
    pub(super) fn finish_ack(&self, header: &CMsghdr, ip: &mut [u8]) {
        // DATA already goes to the authenticated fast parser. Never scan or
        // rewrite its payload. The largest IPv6 pure ACK is 40 + 60 bytes.
        if ip.len() > 100
            || self.status & (NOT_READY | VALID) != NOT_READY
            || header.msg_flags & (MSG_TRUNC | MSG_CTRUNC) != 0
            || !(36..=40).contains(&header.msg_controllen)
            || self.len != 36
            || self.level != SOL_PACKET
            || self.kind != PACKET_AUXDATA
        {
            return;
        }
        let (offset, addresses) = match ip.first() {
            Some(0x45)
                if ip.len() >= 40
                    && ip[9] == 6
                    && usize::from(u16::from_be_bytes([ip[2], ip[3]])) == ip.len()
                    && ip[6] & 0x3f == 0
                    && ip[7] == 0 =>
            {
                (20, 12)
            }
            Some(v)
                if v >> 4 == 6
                    && ip.len() >= 60
                    && ip[6] == 6
                    && usize::from(u16::from_be_bytes([ip[4], ip[5]])) == ip.len() - 40 =>
            {
                (40, 8)
            }
            _ => return,
        };
        let (network, tcp) = ip.split_at_mut(offset);
        if tcp[13] != 0x10 || tcp[12] & 0x0f != 0 || usize::from(tcp[12] >> 4) * 4 != tcp.len() {
            return;
        }
        let seed = !finish_checksum(sum_words(&network[addresses..]) + 6 + tcp.len() as u64);
        if u16::from_be_bytes([tcp[16], tcp[17]]) == seed {
            // TCP already includes the uncomplemented pseudo-header sum.
            // The original strict tuple/options/checksum parser runs next.
            let completed = finish_checksum(sum_words(tcp));
            tcp[16..18].copy_from_slice(&completed.to_be_bytes());
        }
    }
}

unsafe extern "C" {
    fn recvmsg(fd: i32, msg: *mut CMsghdr, flags: i32) -> isize;
}

/// Same MSG_TRUNC wire length contract as the single-slot recvfrom path.
pub(crate) fn receive_one(fd: RawFd, slot: &mut [u8]) -> isize {
    let mut aux = Aux::default();
    let mut iov = CIovec {
        iov_base: slot.as_mut_ptr().cast(),
        iov_len: slot.len(),
    };
    let mut header = CMsghdr::empty();
    header.msg_iov = &mut iov;
    header.msg_iovlen = 1;
    aux.attach(&mut header);
    // SAFETY: stack header, iovec, control and borrowed slot all live until
    // the synchronous call returns. No fd ownership or pointers escape.
    let n = unsafe { recvmsg(fd, &mut header, MSG_DONTWAIT | MSG_TRUNC) };
    if n >= 0 && n as usize <= slot.len() {
        aux.finish_ack(&header, &mut slot[..n as usize]);
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ipv4_tcp::{self, Ipv4Tuple, PacketPersona, SackRange32};
    use crate::ipv6_tcp::{self, Ipv6Tuple};
    use crate::linux_rx_batch::{receive_impl, BorrowFence, RxEntry};
    use std::net::UdpSocket;
    use std::os::fd::AsRawFd;

    #[test]
    fn partial_ack_slots_are_independent() {
        let v6 = Ipv6Tuple {
            src_ip: &[0x23; 16],
            dst_ip: &[0x24; 16],
            src_port: 443,
            dst_port: 51000,
        };
        let v4 = Ipv4Tuple {
            src_ip: &[192, 0, 2, 1],
            dst_ip: &[192, 0, 2, 2],
            src_port: 443,
            dst_port: 51000,
        };
        let mut scratch = [0; 100];
        let ack6 = ipv6_tcp::build_presentation_ack_sack(
            v6,
            1,
            9,
            PacketPersona::Legacy,
            1460,
            &[SackRange32 { start: 17, end: 29 }],
            &mut scratch,
        )
        .unwrap()
        .to_vec();
        let ack4 = ipv4_tcp::build_presentation_ack_sack(
            v4,
            1,
            9,
            1,
            PacketPersona::Legacy,
            1460,
            &[],
            &mut scratch,
        )
        .unwrap()
        .to_vec();
        let aux = Aux {
            len: 36,
            level: SOL_PACKET,
            kind: PACKET_AUXDATA,
            status: NOT_READY | 1,
            ..Aux::default()
        };
        let mut header = CMsghdr::empty();
        header.msg_controllen = 40;
        for (original, offset, addr) in [(ack4, 20, 12), (ack6, 40, 8)] {
            let mut partial = original.clone();
            let seed = !finish_checksum(
                sum_words(&original[addr..offset]) + 6 + (original.len() - offset) as u64,
            );
            partial[offset + 16..offset + 18].copy_from_slice(&seed.to_be_bytes());
            assert_ne!(partial, original);
            let mut copy = partial.clone();
            for invalid in [
                Aux::default(),
                Aux {
                    status: VALID,
                    ..aux
                },
                Aux {
                    status: VALID | NOT_READY,
                    ..aux
                },
                Aux { kind: 0, ..aux },
                Aux { len: 0, ..aux },
            ] {
                invalid.finish_ack(&header, &mut copy);
                assert_eq!(copy, partial);
            }
            for flags in [MSG_TRUNC, MSG_CTRUNC] {
                aux.finish_ack(
                    &CMsghdr {
                        msg_flags: flags,
                        ..header
                    },
                    &mut copy,
                );
                assert_eq!(copy, partial);
            }
            aux.finish_ack(&header, &mut copy);
            assert_eq!(copy, original);
            Aux::default().finish_ack(&header, &mut partial);
            assert_ne!(partial, original);
            for (pos, mask) in [
                (offset + 16, 1),
                (offset + 13, 1),
                (offset + 12, 1),
                (offset + 12, 0x10),
            ] {
                let mut bad = partial.clone();
                bad[pos] ^= mask;
                let before = bad.clone();
                aux.finish_ack(&header, &mut bad);
                assert_eq!(bad, before);
            }
        }
    }

    // An ordinary datagram fd returns no packet auxdata. Exercise the same
    // ABI and no-metadata fallback for both single and multiple receives.
    #[test]
    fn missing_control_preserves_bytes() {
        let rx = UdpSocket::bind("127.0.0.1:0").unwrap();
        let tx = UdpSocket::bind("127.0.0.1:0").unwrap();
        for b in [1u8, 2, 3] {
            tx.send_to(&[b; 72], rx.local_addr().unwrap()).unwrap();
        }
        let mut a = [0; 72];
        let mut b = [0; 72];
        assert_eq!(receive_one(rx.as_raw_fd(), &mut a), 72);
        assert_eq!(a, [1; 72]);
        let batch = receive_impl::<true>(
            rx.as_raw_fd(),
            &mut [&mut a, &mut b],
            &BorrowFence::default(),
        );
        assert_eq!(batch.received, 2);
        assert_eq!(batch.entries[1], RxEntry::Complete { len: 72 });
        assert_eq!((a, b), ([2; 72], [3; 72]));
    }
}
