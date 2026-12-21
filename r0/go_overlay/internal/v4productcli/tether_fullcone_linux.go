//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"bytes"
	"crypto/rand"
	"encoding/binary"
	"encoding/hex"
	"errors"
	"fmt"
	"io"
	"log"
	"net/netip"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"syscall"

	"github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
	"golang.org/x/sys/unix"
)

const tetherConeFile = "tether-cone-v1"
const tetherConeReg2 uint32 = 2
const tetherConeReg2Port uint32 = 13
const tetherConeReg3 uint32 = 3

var tetherConeTableName = regexp.MustCompile("^wbd_afc_[0-9a-f]{16}$")
var tetherConeIf = regexp.MustCompile("^[A-Za-z0-9_.-]{1,15}$")

type tetherConeSpec struct {
	ID, Down, Tun, Backend string
	Inside                 netip.Prefix
	Lease                  netip.Addr
}

func (s tetherConeSpec) valid() bool {
	return (s.Backend == "nft" || s.Backend == "xt") && tetherConeTableName.MatchString(s.ID) && tetherConeIf.MatchString(s.Down) &&
		tetherConeIf.MatchString(s.Tun) && s.Down != s.Tun && s.Inside.IsValid() &&
		s.Inside.Addr().Is4() && s.Inside.Addr().IsPrivate() && s.Inside == s.Inside.Masked() &&
		s.Inside.Bits() >= 8 && s.Inside.Bits() <= 30 && s.Lease.Is4() && s.Lease.IsGlobalUnicast() &&
		!s.Inside.Contains(s.Lease)
}
func (s tetherConeSpec) seed() []byte {
	b, _ := hex.DecodeString(strings.TrimPrefix(s.ID, "wbd_afc_"))
	return b
}
func (s tetherConeSpec) mark() uint32 {
	return binary.BigEndian.Uint32(s.seed()[4:]) | 0x80000000
}
func (s tetherConeSpec) queue() uint16 {
	return uint16(32768) + (binary.BigEndian.Uint16(s.seed()[:2]) % 32767)
}
func (s tetherConeSpec) record() string {
	return fmt.Sprintf("%s %s %s %s %s %s\n", s.ID, s.Down, s.Tun, s.Inside, s.Lease, s.Backend)
}
func readTetherCone(path string) (tetherConeSpec, error) {
	var s tetherConeSpec
	f, err := os.OpenFile(path, os.O_RDONLY|syscall.O_NOFOLLOW, 0)
	if err != nil {
		return s, err
	}
	defer f.Close()
	st, err := f.Stat()
	if err != nil {
		return s, err
	}
	owner, ok := st.Sys().(*syscall.Stat_t)
	if !ok || owner.Uid != uint32(os.Geteuid()) || !st.Mode().IsRegular() || st.Mode().Perm() != 0600 || st.Size() > 256 {
		return s, errors.New("invalid tether cone journal")
	}
	b, err := io.ReadAll(io.LimitReader(f, 257))
	if err != nil {
		return s, err
	}
	w := strings.Fields(string(b))
	if len(w) != 6 {
		return s, errors.New("invalid tether cone journal fields")
	}
	s.ID, s.Down, s.Tun, s.Backend = w[0], w[1], w[2], w[5]
	s.Inside, _ = netip.ParsePrefix(w[3])
	s.Lease, _ = netip.ParseAddr(w[4])
	if !s.valid() || string(b) != s.record() {
		return s, errors.New("invalid tether cone journal contents")
	}
	return s, nil
}
func syncConeDir(path string) error {
	f, err := os.Open(filepath.Dir(path))
	if err != nil {
		return err
	}
	return errors.Join(f.Sync(), f.Close())
}
func writeTetherCone(path string, s tetherConeSpec) error {
	f, err := os.OpenFile(path, os.O_WRONLY|os.O_CREATE|os.O_EXCL|syscall.O_NOFOLLOW, 0600)
	if err != nil {
		return err
	}
	record := s.record()
	n, err := io.WriteString(f, record)
	if err == nil && n != len(record) {
		err = io.ErrShortWrite
	}
	if err == nil {
		err = f.Sync()
	}
	err = errors.Join(err, f.Close())
	if err == nil {
		err = syncConeDir(path)
	}
	return err
}
func tetherConeTableHandle(s tetherConeSpec) (uint64, error) {
	rows, err := fcNFTQuery(fcNFTMessage{cmd: fcmGetTable, attrs: fcpString(fcaTableName, s.ID)})
	if err != nil {
		return 0, err
	}
	if len(rows) != 1 {
		return 0, errors.New("unexpected tether cone table readback")
	}
	attrs, err := fullConeNFTAttrs(rows[0])
	if err != nil {
		return 0, err
	}
	h := fullConeNFTAttr(attrs, fcaTableHandle)
	if !fullConeNFTName(attrs, fcaTableName, s.ID) || len(h) != 8 || !bytes.Equal(fullConeNFTAttr(attrs, 6), []byte(s.record())) {
		return 0, errors.New("tether cone table does not belong to journal")
	}
	return binary.BigEndian.Uint64(h), nil
}
func tetherConePortMatch() [][]byte {
	// Preserve managed DNS (queries and replies) in both directions.
	return [][]byte{fcpMeta(fcpL4Proto), fcpEqual([]byte{17}),
		fcpLoad(fcpTransport, 0, 2, fcpRegister), tetherConeCompare(fcpRegister, 1, []byte{0, 53}),
		fcpLoad(fcpTransport, 2, 2, fcpRegister), tetherConeCompare(fcpRegister, 1, []byte{0, 53})}
}
func tetherConeCompare(reg, op uint32, value []byte) []byte {
	return fcpExpression("cmp", fcpU32(1, reg), fcpU32(2, op), fcpNested(3, fcpAttr(1, value)))
}
func tetherConeLoadCT(reg, key uint32, direction ...byte) []byte {
	a := [][]byte{fcpU32(1, reg), fcpU32(2, key)}
	if len(direction) != 0 {
		a = append(a, fcpAttr(3, direction))
	}
	return fcpExpression("ct", a...)
}
func tetherConeImmediate(reg uint32, value []byte) []byte {
	return fcpExpression("immediate", fcpU32(1, reg), fcpNested(2, fcpAttr(1, value)))
}
func tetherConeLoadMark(mark uint32) []byte {
	return fcpEqual(binary.NativeEndian.AppendUint32(nil, mark))
}
func tetherConeSetMark(mark uint32) [][]byte {
	return [][]byte{tetherConeImmediate(tetherConeReg3, binary.NativeEndian.AppendUint32(nil, mark)), fcpExpression("ct", fcpU32(2, 3), fcpU32(4, tetherConeReg3))}
}
func tetherConeAddress(addrOffset uint32, lease netip.Addr) [][]byte {
	ip := lease.As4()
	return [][]byte{fcpLoad(fcpNetwork, addrOffset, 4, fcpRegister), fcpEqual(ip[:])}
}
func tetherConeLookup(name string, id, from, to uint32, missing bool) []byte {
	a := [][]byte{fcpString(1, name), fcpU32(2, from), fcpU32(4, id)}
	if to != 0 {
		a = append(a, fcpU32(3, to))
	}
	if missing {
		a = append(a, fcpU32(5, 1))
	}
	return fcpExpression("lookup", a...)
}
func tetherConeNAT(kind, addr, port uint32) []byte {
	return fcpExpression("nat", fcpU32(1, kind), fcpU32(2, unix.NFPROTO_IPV4), fcpU32(3, addr), fcpU32(5, port))
}
func tetherConeNatChain(table, name string, hook uint32, priority int32) fcNFTMessage {
	return fcNFTMessage{cmd: fcpNewChain, flags: syscall.NLM_F_CREATE | syscall.NLM_F_EXCL, attrs: slices.Concat(
		fcpString(1, table), fcpString(3, name), fcpString(7, "nat"), fcpU32(5, 1),
		fcpNested(4, fcpU32(1, hook), fcpU32(2, uint32(priority))))}
}

// Enrollment is on the selected tether->TUN forwarding leg only (after
// the ordinary firewall). Established data is ordinary kernel NAT; no
// per-packet queue and no magic Android routing mark.
func tetherConeNFTProgram(s tetherConeSpec) []fcNFTMessage {
	const tupleType = 7<<6 | 13
	ip := s.Lease.As4()
	unmarked := [][]byte{tetherConeLoadCT(fcpRegister, 3), tetherConeLoadMark(0)}
	marked := [][]byte{tetherConeLoadCT(fcpRegister, 3), tetherConeLoadMark(s.mark())}
	out := slices.Concat(fcpInterface(fcpIIFName, s.Down), fcpInterface(fcpOIFName, s.Tun))
	in := fcpInterface(fcpIIFName, s.Tun)
	src := fcpTuple(12, 0)
	outScoped := slices.Concat(out, fcpPrefix(s.Inside), tetherConePortMatch(), unmarked)
	allocate := slices.Concat(outScoped, src, [][]byte{
		fcpLookup("known", fcpKnown, true, false), fcpExpression("queue", fcpU16(1, s.queue()), fcpU16(2, 1))})
	sourceNAT := slices.Concat(outScoped, src, [][]byte{
		fcpLookup("external", fcpExternal, false, true), tetherConeImmediate(tetherConeReg2, ip[:]),
	}, tetherConeSetMark(s.mark()), [][]byte{tetherConeNAT(0, tetherConeReg2, fcpRegister)})
	// Refresh only AFTER the actual SNAT, from the original conntrack
	// source tuple rather than the translated packet source.
	refresh := slices.Concat(out, tetherConeAddress(12, s.Lease), marked, [][]byte{
		tetherConeLoadCT(fcpRegister, 1), fcpEqual([]byte{0}),
		tetherConeLoadCT(fcpRegister, 19, 0), tetherConeLoadCT(fcpNext32, 11, 0),
		fcpExpression("dynset", fcpU32(4, fcpRegister), fcpU32(3, 1), fcpString(1, "active"), fcpU32(2, fcpActive))})
	destNAT := slices.Concat(in, tetherConeAddress(16, s.Lease), tetherConePortMatch(), unmarked, [][]byte{
		fcpLoad(fcpTransport, 2, 2, fcpRegister),
		tetherConeLookup("inside_addr", fcpInsideAddr, fcpRegister, tetherConeReg2, false),
		tetherConeLookup("inside_port", fcpInsidePort, fcpRegister, tetherConeReg2Port, false),
		tetherConeLookup("active", fcpActive, tetherConeReg2, 0, false),
	}, tetherConeSetMark(s.mark()), [][]byte{tetherConeNAT(1, tetherConeReg2, tetherConeReg2Port)})
	// Existing conntrack cannot prolong an inbound mapping after the
	// device has stopped sending. The normal firewall still runs later.
	expired := slices.Concat(in, fcpInterface(fcpOIFName, s.Down), marked, fcpTuple(16, 2), [][]byte{
		fcpLookup("active", fcpActive, true, false),
		fcpExpression("immediate", fcpU32(1, 0), fcpNested(2, fcpNested(2, fcpU32(1, 0))))})
	return []fcNFTMessage{
		{cmd: fcpNewTable, flags: syscall.NLM_F_CREATE | syscall.NLM_F_EXCL, attrs: slices.Concat(fcpString(1, s.ID), fcpU32(2, 0), fcpAttr(6, []byte(s.record())))},
		fcpChain(s.ID, "allocate", 2, 90), tetherConeNatChain(s.ID, "snat", 4, 90),
		fcpChain(s.ID, "refresh", 4, 110), tetherConeNatChain(s.ID, "dnat", 0, -110), fcpChain(s.ID, "expiry", 2, -5),
		fcpSet(s.ID, "known", fcpKnown, 0, tupleType, 8, 0, 0),
		fcpSet(s.ID, "external", fcpExternal, 0x8, tupleType, 8, 13, 2),
		fcpSet(s.ID, "external_ports", fcpExternalPorts, 0, 13, 2, 0, 0),
		fcpSet(s.ID, "inside_addr", fcpInsideAddr, 0x8, 13, 2, 7, 4),
		fcpSet(s.ID, "inside_port", fcpInsidePort, 0x8, 13, 2, 13, 2),
		fcpSet(s.ID, "active", fcpActive, 0x10|0x20, tupleType, 8, 0, 0),
		fcpRule(s.ID, "allocate", allocate), fcpRule(s.ID, "snat", sourceNAT), fcpRule(s.ID, "refresh", refresh),
		fcpRule(s.ID, "dnat", destNAT), fcpRule(s.ID, "expiry", expired),
	}
}

func tetherConeForward(s tetherConeSpec, op string, fw rootjournal.Runner) error {
	mark := fmt.Sprintf("0x%08x/0xffffffff", s.mark())
	check := []string{"-w", "2", "-t", "filter", "-C", "FORWARD", "-i", s.Tun, "-o", s.Down, "-d", s.Inside.String(),
		"-p", "udp", "-m", "conntrack", "--ctstate", "DNAT", "-m", "connmark", "--mark", mark,
		"-m", "comment", "--comment", s.ID, "-j", "ACCEPT"}
	// The regular share return rule does not accept a new remote peer.
	// This exact connmark is installed only by our owned DNAT expression.
	exists := func() bool { _, e := fw(check...); return e == nil }
	if op == "-I" && exists() {
		return errors.New("tether cone forward rule already owned")
	}
	if op == "-D" && !exists() {
		output, e := fw("-w", "2", "-t", "filter", "-S", "FORWARD")
		if e != nil {
			return e
		}
		if strings.Contains(output, s.ID) {
			return errors.New("tether cone forward identity changed")
		}
		return nil
	}
	args := append([]string(nil), check...)
	args[4] = op
	if op == "-I" {
		args = append(args[:6], append([]string{"1"}, args[6:]...)...)
	}
	if _, err := fw(args...); err != nil {
		return err
	}
	if exists() != (op == "-I") {
		return errors.New("tether cone forward readback failed")
	}
	return nil
}

func removeOwnedTetherCone(s tetherConeSpec, fw rootjournal.Runner) error {
	if s.Backend == "xt" {
		return s.xtClean(fw)
	}
	handle, err := tetherConeTableHandle(s)
	if err != nil && !errors.Is(err, unix.ENOENT) {
		return err
	}
	if err == nil {
		if err = fullConeNFTDeleteOwnedTable(s.ID, handle); err != nil {
			return err
		}
	}
	return errors.Join(tetherConeForward(s, "-D", fw), rootjournal.RetireTetherConeUDP(s.mark(), s.Inside, s.Lease, netip.AddrPort{}, 0),
		// The on-disk witness is removed separately only on success.
		nil)
}
func recoverOwnedTetherCone(path string, fw rootjournal.Runner) error {
	s, err := readTetherCone(path)
	if errors.Is(err, os.ErrNotExist) {
		return nil
	}
	if err != nil {
		return err
	}
	if err = removeOwnedTetherCone(s, fw); err != nil {
		return err
	}
	return errors.Join(os.Remove(path), syncConeDir(path))
}

func installOwnedTetherCone(down, tun string, inside netip.Prefix, lease netip.Addr, path string, fw rootjournal.Runner) (*ownedServerFullCone, error) {
	var seed [8]byte
	if _, err := rand.Read(seed[:]); err != nil {
		return nil, err
	}
	s := tetherConeSpec{"wbd_afc_" + hex.EncodeToString(seed[:]), down, tun, "nft", inside, lease}
	if !s.valid() {
		return nil, errors.New("invalid tether cone scope")
	}
	if err := recoverOwnedTetherCone(path, fw); err != nil {
		return nil, err
	}
	if err := rootjournal.CheckTetherConeMark(s.mark()); err != nil {
		return nil, err
	}
	// The old GKI ABI often lacks nftables, but still has legacy kernel
	// DNAT/SNAT and NFQUEUE. Never select legacy after uncertain cleanup.
	_, probe := tetherConeTableHandle(s)
	if probe == nil {
		return nil, errors.New("sharing cone random table name in use")
	}
	if !errors.Is(probe, unix.ENOENT) {
		return installTetherConeXT(s, path, fw)
	}
	if err := writeTetherCone(path, s); err != nil {
		return nil, err
	}
	var handle uint64
	armed := false
	rollback := func() error {
		if !armed {
			if err := tetherConeForward(s, "-D", fw); err != nil {
				return err
			}
			return errors.Join(os.Remove(path), syncConeDir(path))
		}
		return recoverOwnedTetherCone(path, fw)
	}
	ops := fullConeTableOps{
		backend: "nft-netlink",
		install: func() error {
			if err := tetherConeForward(s, "-I", fw); err != nil {
				return err
			}
			err := fcNFTBatch(tetherConeNFTProgram(s))
			if err != nil {
				armed = !fullConeNFTNoCommit(err)
				return err
			}
			armed = true
			handle, err = tetherConeTableHandle(s)
			if err != nil || handle == 0 {
				return errors.Join(err, errors.New("no owned cone table handle"))
			}
			return fullConeNFTCheckActiveSet(s.ID)
		},
		mapping: func(src netip.AddrPort, port uint16, add bool) error {
			err := fullConeNFTChangeMapping(s.ID, src, port, add)
			if add {
				return err
			}
			if err != nil && !errors.Is(err, unix.ENOENT) {
				return err
			}
			return rootjournal.RetireTetherConeUDP(s.mark(), s.Inside, s.Lease, src, port)
		},
		active: func() (map[netip.AddrPort]bool, error) { return fullConeNFTActive(s.ID) },
		remove: rollback,
	}
	o, err := installOwnedServerFullCone(config{rawInterface: tun, role: "tether"}, inside, lease, s.ID, s.queue(), ops)
	if err != nil {
		if cleanup := rollback(); cleanup != nil {
			return nil, errors.Join(err, cleanup)
		}
		return installTetherConeXT(s, path, fw)
	}
	log.Print("V4_PUBLIC_ANDROID_TETHER_CONE_READY backend=nft-netlink first_mapping_only=1")
	return o, nil
}

func installTetherConeXT(s tetherConeSpec, path string, fw rootjournal.Runner) (*ownedServerFullCone, error) {
	s.Backend = "xt"
	if err := writeTetherCone(path, s); err != nil {
		return nil, err
	}
	o, err := installOwnedServerFullCone(config{rawInterface: s.Tun, role: "tether"}, s.Inside, s.Lease, s.ID, s.queue(), tetherConeXTOps(s, path, fw))
	if err != nil {
		return nil, errors.Join(err, recoverOwnedTetherCone(path, fw))
	}
	log.Print("V4_PUBLIC_ANDROID_TETHER_CONE_READY backend=iptables-kernel-nat first_mapping_only=1")
	return o, nil
}
