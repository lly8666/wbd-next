//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"encoding/binary"
	"net/netip"
	"slices"
	"syscall"
	"time"
)

// The nlattr envelope is native-endian; nf_tables integer values, transport
// ports and IPv4 addresses in those envelopes are network-order.
func fcpAttr(kind uint16, data []byte) []byte {
	n := 4 + len(data)
	b := make([]byte, (n+3)&^3)
	binary.NativeEndian.PutUint16(b, uint16(n))
	binary.NativeEndian.PutUint16(b[2:], kind)
	copy(b[4:], data)
	return b
}

func fcpNested(kind uint16, parts ...[]byte) []byte {
	return fcpAttr(kind|1<<15, slices.Concat(parts...))
}

func fcpString(kind uint16, value string) []byte {
	return fcpAttr(kind, append([]byte(value), 0))
}

func fcpU16(kind uint16, value uint16) []byte {
	return fcpAttr(kind, binary.BigEndian.AppendUint16(nil, value))
}

func fcpU32(kind uint16, value uint32) []byte {
	return fcpAttr(kind, binary.BigEndian.AppendUint32(nil, value))
}

func fcpU64(kind uint16, value uint64) []byte {
	return fcpAttr(kind, binary.BigEndian.AppendUint64(nil, value))
}

const (
	fcpNewTable = 0 // NFT_MSG_*
	fcpNewChain = 3
	fcpNewRule  = 6
	fcpNewSet   = 9

	fcpNetwork   = 1 // NFT_PAYLOAD_NETWORK_HEADER
	fcpTransport = 2
	fcpRegister  = 1 // NFT_REG_1; aliases NFT_REG32_00
	fcpNext32    = 9 // NFT_REG32_01; second concat component
	fcpIIFName   = 6 // NFT_META_IIFNAME
	fcpOIFName   = 7
	fcpL4Proto   = 16

	// Set IDs are transaction-local.
)

const (
	fcpKnown = iota + 1
	fcpExternal
	fcpExternalPorts
	fcpInsideAddr
	fcpInsidePort
	fcpActive
)

func fcpExpression(name string, attrs ...[]byte) []byte {
	// NFTA_LIST_ELEM containing NFTA_EXPR_NAME and NFTA_EXPR_DATA.
	return fcpNested(1, fcpString(1, name), fcpNested(2, attrs...))
}

func fcpMeta(key uint32) []byte {
	return fcpExpression("meta", fcpU32(2, key), fcpU32(1, fcpRegister))
}

func fcpEqual(value []byte) []byte {
	return fcpExpression("cmp", fcpU32(1, fcpRegister), fcpU32(2, 0),
		fcpNested(3, fcpAttr(1, value)))
}

func fcpLoad(base, offset, length, reg uint32) []byte {
	return fcpExpression("payload", fcpU32(1, reg), fcpU32(2, base),
		fcpU32(3, offset), fcpU32(4, length))
}

func fcpWrite(base, offset, length uint32) []byte {
	// NFT_PAYLOAD_CSUM_INET; for an address update also repair the UDP
	// pseudoheader (and leave an omitted IPv4 UDP checksum omitted).
	csumOffset := uint32(6)
	if base == fcpNetwork {
		csumOffset = 10
	}
	attrs := [][]byte{fcpU32(5, fcpRegister), fcpU32(2, base), fcpU32(3, offset),
		fcpU32(4, length), fcpU32(6, 1), fcpU32(7, csumOffset)}
	if base == fcpNetwork {
		attrs = append(attrs, fcpU32(8, 1))
	}
	return fcpExpression("payload", attrs...)
}

func fcpInterface(key uint32, name string) [][]byte {
	// Compare the whole zero-terminated IFNAMSIZ buffer, not a prefix.
	var buf [16]byte
	copy(buf[:], name)
	return [][]byte{fcpMeta(key), fcpEqual(buf[:])}
}

func fcpPrefix(p netip.Prefix) [][]byte {
	bits := p.Bits()
	addr := p.Masked().Addr().As4()
	if bits == 0 {
		return nil
	}
	n := uint32(bits / 8)
	if bits%8 != 0 {
		n = 4 // matching nft, mask a full IPv4 register for non-octet prefixes
		mask := binary.BigEndian.AppendUint32(nil, ^uint32(0)<<uint(32-bits))
		return [][]byte{
			fcpLoad(fcpNetwork, 12, n, fcpRegister),
			fcpExpression("bitwise", fcpU32(1, fcpRegister), fcpU32(2, fcpRegister), fcpU32(3, n),
				fcpNested(4, fcpAttr(1, mask)), fcpNested(5, fcpAttr(1, make([]byte, n)))),
			fcpEqual(addr[:]),
		}
	}
	result := [][]byte{fcpLoad(fcpNetwork, 12, n, fcpRegister)}
	return append(result, fcpEqual(addr[:n]))
}

func fcpTuple(addrOffset, portOffset uint32) [][]byte {
	return [][]byte{
		fcpLoad(fcpNetwork, addrOffset, 4, fcpRegister),
		fcpLoad(fcpTransport, portOffset, 2, fcpNext32),
	}
}

func fcpLookup(name string, id uint32, inverse, mapped bool) []byte {
	attrs := [][]byte{fcpU32(2, fcpRegister)}
	if mapped {
		attrs = append(attrs, fcpU32(3, fcpRegister))
	}
	attrs = append(attrs, fcpString(1, name), fcpU32(4, id))
	if inverse {
		attrs = append(attrs, fcpU32(5, 1))
	}
	return fcpExpression("lookup", attrs...)
}

func fcpChain(table, name string, hook uint32, priority int32) fcNFTMessage {
	return fcNFTMessage{cmd: fcpNewChain, flags: syscall.NLM_F_CREATE | syscall.NLM_F_EXCL, attrs: slices.Concat(
		fcpString(1, table), fcpString(3, name), fcpString(7, "filter"), fcpU32(5, 1),
		fcpNested(4, fcpU32(1, hook), fcpU32(2, uint32(priority))),
	)}
}

func fcpSet(table, name string, id, flags, keyType, keyLen, dataType, dataLen uint32) fcNFTMessage {
	attrs := [][]byte{fcpString(1, table), fcpString(2, name), fcpU32(3, flags), fcpU32(4, keyType), fcpU32(5, keyLen)}
	if dataLen != 0 {
		attrs = append(attrs, fcpU32(6, dataType), fcpU32(7, dataLen))
	}
	attrs = append(attrs, fcpU32(10, id))
	if id == fcpActive {
		attrs = append(attrs, fcpNested(9, fcpU32(1, fullConeCapacity)),
			fcpU64(11, uint64(fullConeIdle/time.Millisecond)))
	}
	// nft/libnftnl set-userdata TLV: key byte order, then (for maps)
	// mapping-value byte order and absent merge policy. These are display
	// metadata, not kernel evaluation; bytes match the nft CLI reference.
	keyOrder := uint32(0) // concatenated fields carry their own datatype
	if keyLen == 2 {
		keyOrder = 2 // big endian
	}
	user := binary.NativeEndian.AppendUint32([]byte{0, 4}, keyOrder)
	if dataLen != 0 {
		user = binary.NativeEndian.AppendUint32(append(user, 1, 4), 2)
		user = binary.NativeEndian.AppendUint32(append(user, 6, 4), 0)
	}
	attrs = append(attrs, fcpAttr(13, user))
	return fcNFTMessage{cmd: fcpNewSet, flags: syscall.NLM_F_CREATE | syscall.NLM_F_EXCL, attrs: slices.Concat(attrs...)}
}

func fcpRule(table, chain string, exprs [][]byte) fcNFTMessage {
	return fcNFTMessage{cmd: fcpNewRule, flags: syscall.NLM_F_CREATE | syscall.NLM_F_APPEND, attrs: slices.Concat(
		fcpString(1, table), fcpString(2, chain), fcpNested(4, exprs...))}
}

// fullConeNFTProgram is one atomic nftables transaction; the transport adds
// nfgenmsg and the batch boundary. It mirrors fullConeRules without invoking
// the nft utility. Keep the two distinct forwarding hooks (NF_ACCEPT from
// NFQUEUE resumes at the next hook, not at the rule after queue).
func fullConeNFTProgram(table, tun, underlay string, inside netip.Prefix, outside netip.Addr, queue uint16) []fcNFTMessage {
	const ipType = 7
	const portType = 13
	const tupleType = ipType<<6 | portType
	const setMap = 0x8
	const setTimeout = 0x10
	const setEval = 0x20
	ip := outside.As4()

	outMatch := slices.Concat(fcpInterface(fcpIIFName, tun), fcpInterface(fcpOIFName, underlay),
		fcpPrefix(inside), [][]byte{fcpLoad(fcpNetwork, 9, 1, fcpRegister), fcpEqual([]byte{17})})
	src := fcpTuple(12, 0)
	allocate := slices.Concat(outMatch, src, [][]byte{
		fcpLookup("known", fcpKnown, true, false),
		fcpExpression("queue", fcpU16(1, queue), fcpU16(2, 1)),
	})
	outbound := slices.Concat(outMatch, src, [][]byte{fcpLookup("known", fcpKnown, false, false)}, src, [][]byte{
		fcpExpression("dynset", fcpU32(4, fcpRegister), fcpU32(3, 1), fcpString(1, "active"), fcpU32(2, fcpActive)),
	}, src, [][]byte{
		fcpLookup("external", fcpExternal, false, true), fcpWrite(fcpTransport, 0, 2),
		fcpExpression("immediate", fcpU32(1, fcpRegister), fcpNested(2, fcpAttr(1, ip[:]))),
		fcpWrite(fcpNetwork, 12, 4),
	})
	port := fcpLoad(fcpTransport, 2, 2, fcpRegister)
	inbound := slices.Concat(fcpInterface(fcpIIFName, underlay), [][]byte{
		fcpLoad(fcpNetwork, 16, 4, fcpRegister), fcpEqual(ip[:]), fcpMeta(fcpL4Proto), fcpEqual([]byte{17}),
		port, fcpLookup("external_ports", fcpExternalPorts, false, false),
		port, fcpLookup("inside_addr", fcpInsideAddr, false, true), fcpWrite(fcpNetwork, 16, 4),
		port, fcpLookup("inside_port", fcpInsidePort, false, true), fcpWrite(fcpTransport, 2, 2),
	}, fcpTuple(16, 2), [][]byte{
		fcpLookup("active", fcpActive, true, false),
		fcpExpression("immediate", fcpU32(1, 0), fcpNested(2, fcpNested(2, fcpU32(1, 0)))),
	})
	return []fcNFTMessage{
		{cmd: fcpNewTable, flags: syscall.NLM_F_CREATE | syscall.NLM_F_EXCL, attrs: slices.Concat(fcpString(1, table), fcpU32(2, 0))},
		fcpChain(table, "allocate", 2, 90), fcpChain(table, "outbound", 2, 91), fcpChain(table, "inbound", 0, -310),
		fcpSet(table, "known", fcpKnown, 0, tupleType, 8, 0, 0),
		fcpSet(table, "external", fcpExternal, setMap, tupleType, 8, portType, 2),
		fcpSet(table, "external_ports", fcpExternalPorts, 0, portType, 2, 0, 0),
		fcpSet(table, "inside_addr", fcpInsideAddr, setMap, portType, 2, ipType, 4),
		fcpSet(table, "inside_port", fcpInsidePort, setMap, portType, 2, portType, 2),
		fcpSet(table, "active", fcpActive, setTimeout|setEval, tupleType, 8, 0, 0),
		fcpRule(table, "allocate", allocate), fcpRule(table, "outbound", outbound), fcpRule(table, "inbound", inbound),
	}
}
