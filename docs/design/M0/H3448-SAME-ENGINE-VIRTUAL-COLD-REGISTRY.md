# H3448 same-engine rootless virtual cold registry and original Go gate

Experimental feature `virtual_lan_m4_experiment` in the existing `libwbd_engine.so`, Go tags `wbd_v4_embedded_go,wbd_v4_fec2_product,wbd_virtual_lan_m4_experiment`. No new production/default exports. Same engine internal Rust ownership, no Rust object pointer across DSOs. H3441 exact owner/platform source 6eb3d04d73f7e8d8cfb400ebdf5a4f12db705bcd.

## C ABI ownership, v1

| Entry prefix wbd_m0_android_virtual_cold_ | Arguments | Meaning |
|---|---|---|
| register_fd_v1 | fd:i32, name bytes*, len:size_t, max_l3:u32, uint64_t*out | Consumes a valid already authorized owned fd>=3 on every call, including error; actual TAP attach/real local readback. No duplicate/open. |
| establish_v1 | h:u64, mac*6, xid*4, info*, size:size_t | Real DORA/ARP setup outside table/slot lock; Stop sets cancellation, waits actual Setup return. |
| poll_read_v1 | h, ms:u16<=20 | finite non-consuming actual readiness, 1 readable,0 timeout |
| read_v1 | h, buf*, cap:size_t, n* | exact complete actual guest L3 packet (1), no packet (0), actual ARP through sole TX |
| submit_ipv4_v1 | h, pkt*, n | Actual full L3 submit (0) or definite EAGAIN (2)/uncertain (-5)/error |
| wait_write_v1 | h,ms<=20 | actual writable readiness, 1 ready, 0 timeout |
| quiesce_rx_v1 | h | Caller must stop/join sole original Go reader first; rejects all subsequent read, keeps cold TX for original two immediate pure ACKs |
| consume_entry_v1 | h, actual original Entry u64, scope*, size | private real auth detached flow/seq validation, same Rust owner move to binding, finite late cap, same Entry attach; failure keeps returned exact ownership for Stop |
| start_entry_v1 | h, same consumed Entry u64 | Calls actual private H3441 virtual start, not a shadow readiness path |
| late_ack_v1 | h, actual original 40B IPv4 packet*, n | At most six actual original frozen TCP window-zero pure ACK timers; no arbitrary DATA/RX; real IP-ID/checksum may change |
| revoke_late_v1 | h | After Go original timer context cancel+done join, native lock fences in-flight actual write, removes finite cap, no M4 FD closure |
| stop_v1 | h | Before transfer close own actual FD and remove handle (0); after transfer only revoke/remove registry (3), actual original M4 owner must Stop/Release. Other errors preserve token/ownership for retry. |

Info reprC 48 bytes: version,size:u32; guest,gateway,mask,server [4]u8; lease_seconds,host_ifindex,host_mtu,consumer_cap:u32; carrier_id:u64. Host ifindex/MTU is real local TAP gateway observation, not guest address or fake physical PMTU; original budget uses conservative actual local cap plus configured and authenticated limits.

Late scope reprC 20 bytes: src,dst [4]u8; src_port,dst_port:u16; seq32,ack32:u32. Same native original authenticated ACTIVE Entry checks exact flow/immutable detached sent/received boundaries before late authority creation. Window 0 is actually emitted by original RepeatDetachedBootstrapACK after closed bootstrap. Distinct from original two immediate RepeatGameColdFinalACK(nil) window65535. Original Go Marshal increments IPID per original emitted packet; late authority never replays a single entire IPv4 packet.

## Go installation and lifecycle

Only in selected temporary original assembly after pinned standard build assembly, invoke `python3 tools/m0_install_virtual_cold_gate.py LEGACY_DIR`; it checks exact frozen source blobs and installs virtual files plus actual `BootstrapStream.Read` empty wait and contiguous Feed progress demand hooks, and actual post-TLS-handshake before protected request opt-in arm. Physical raw builds never run it.

`OpenVirtualColdEndpoint(ctx,ownedFD,name,maxL3,mac,xid)`: consumes FD, real registration and DORA returns metadata. Canceled setup waits actual native completion. If setup fails and Stop fails, returns nonnil endpoint + error (true unresolved owner); caller must keep it and not remove Shell TAP prematurely. `Close` is idempotent after known successful receipt, preserves token on failure.

`NewVirtualColdGate(ep,assoc)` one-time exclusive reader claim; `Run(ctx, handle func(Segment,[]byte)error)` actual complete original L3 parser, original exact flow and existing association callback. Use `BootstrapConn` wrapper for real post-handshake arm, not an altered TLS. `StopReader()` always actually joins Run or prevents its later start; `QuiesceRX()` then seals native read. After real verified client TLS + ColdSnapshot, joint cutoff precedes original assoc.Detach; original two immediate pure ACKs and exact auth native prepare/commit unchanged. After actual authenticated lease/TUN and attach, `AttachAuthenticatedEntry` consumes same binding and issues limited late authority for this exact scope, then `StartAuthenticatedEntry` real original owner loop. Late timers remain original 80/240/560/1120/2240/4480ms and actual original emit via native checked late cap; cancel+join guard, revoke cap, then original M4 Stop/Release. Existing raw socket filter methods explicitly unsupported on virtual; never use virtual as an imitation physical filter/AF_PACKET metadata source.

Registry locks are only cold/control lifetime synchronization (finite poll); original steady RX and DATA TX own their moved authorities in original Rust worker. No per-packet hot Go/FFI/registry lock and no extra outer FD.

## Testing boundaries

Local registry fixtures use real isolated TAP + DHCP/ARP + private ordinary UDP, actual rejected nonexistent Entry, real owner move without synthetic auth and actual FD close. Setup cancel uses real no-DHCP setup. Go dynamic linking must load actual same-engine shared object; original feature-off must have no virtual exports. H3437 and H3443 are independent real cold fixture evidence, not activation of original M4 or complete rootless VPN. Final same-source integrated product tests belong to H3452.
