//go:build linux && !android

package rootjournal

import (
	"bufio"
	"net/netip"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
)

const h3104TransparentDNSServer = `import socket,threading
test=b'H3104-qualified-udp-tcp-53'
iface=b'ap0\0'
profiles=[
 (socket.AF_INET,socket.IPPROTO_IP,19,'0.0.0.0','198.18.0.153'),
 (socket.AF_INET6,socket.IPPROTO_IPV6,75,'::','fd42:77::53'),
]
def transparent(family,level,transparent,stype):
 s=socket.socket(family,stype)
 s.setsockopt(level,transparent,1)
 s.setsockopt(socket.SOL_SOCKET,socket.SO_BINDTODEVICE,iface)
 if family==socket.AF_INET6:s.setsockopt(socket.IPPROTO_IPV6,socket.IPV6_V6ONLY,1)
 return s
def run_udp(s,prof):
 family,level,flag,addr,orig=prof
 while True:
  q,peer=s.recvfrom(256)
  if q==test:
   with transparent(family,level,flag,socket.SOCK_DGRAM) as r:
    r.bind((orig,53));r.sendto(q,peer)
def run_tcp(s):
 while True:
  c,peer=s.accept()
  with c:
   c.settimeout(4)
   d=b''
   while len(d)<len(test):
    r=c.recv(len(test)-len(d))
    if not r:break
    d+=r
   if d==test:c.sendall(d)
for prof in profiles:
 family,level,flag,addr,orig=prof
 u=transparent(family,level,flag,socket.SOCK_DGRAM);u.bind((addr,51053))
 s=transparent(family,level,flag,socket.SOCK_STREAM);s.bind((addr,51053));s.listen(4)
 threading.Thread(target=run_udp,args=(u,prof),daemon=True).start()
 threading.Thread(target=run_tcp,args=(s,),daemon=True).start()
print('H3104_PRIVATE_TRANSPARENT_DNS_READY',flush=True)
threading.Event().wait()
`

const h3104TransparentDNSClient = `import socket,sys
orig=sys.argv[1]; test=b'H3104-qualified-udp-tcp-53'
family=socket.AF_INET6 if ':' in orig else socket.AF_INET
with socket.socket(family,socket.SOCK_DGRAM) as u:
 u.settimeout(4);u.connect((orig,53));u.sendall(test);got=u.recv(256);assert got==test,('UDP',orig,got)
with socket.socket(family,socket.SOCK_STREAM) as c:
 c.settimeout(4);c.connect((orig,53));c.sendall(test)
 got=b''
 while len(got)<len(test):
  data=c.recv(len(test)-len(got))
  if not data:break
  got+=data
 assert got==test,('TCP',orig,got)
print('H3104_PRIVATE_TRANSPARENT_DNS_PASS',orig)
`

func TestH3104ActualTransparentDNS53WithSameBit(t *testing.T) {
	z := h3099ReadySetup(t)
	z.addr(z.router, "ap0", "fd42:43::1/64")
	z.addr(z.down, "down0", "fd42:43::2/64")
	z.in(z.down, "ip", "-6", "route", "add", "default", "via", "fd42:43::1")
	z.in(z.router, "sysctl", "-qw", "net.ipv6.conf.all.forwarding=1")
	fw := func(a ...string) (string, error) {
		if len(a) != 0 && a[0] == DNS6Tool {
			return z.runner(z.router, "ip6tables")(a[1:]...)
		}
		return z.runner(z.router, "iptables")(a...)
	}
	relay := exec.Command("ip", "netns", "exec", z.router, "python3", "-u", "-c", h3104TransparentDNSServer)
	relay.Stderr = os.Stderr
	pr, e := relay.StdoutPipe()
	if e != nil {
		t.Fatal(e)
	}
	if e = relay.Start(); e != nil {
		t.Fatal(e)
	}
	t.Cleanup(func() { _ = relay.Process.Kill(); _ = relay.Wait() })
	line, e := bufio.NewReader(pr).ReadString('\n')
	if e != nil || strings.TrimSpace(line) != "H3104_PRIVATE_TRANSPARENT_DNS_READY" {
		t.Fatalf("transparent fixture did not arm: %q %v", line, e)
	}
	h3104InNetns(t, z.router, func() {
		ip := z.runner(z.router, "ip")
		root := filepath.Join(t.TempDir(), "owner")
		sysDNS, e := StartSystemDNS(ip, fw, filepath.Join(root, "route-journal.json"), SystemDNSPlan{
			Tun: "wbdtun0", Lease: netip.MustParseAddr(h3099Lease), Tunnel: netip.MustParseAddr("198.18.0.53"), RelayPort: 51052,
		})
		if e != nil {
			t.Fatal(e)
		}
		defer func() {
			if e := sysDNS.Stop(); e != nil {
				t.Error(e)
			}
		}()
		owner, e := NewTether(ip, fw, filepath.Join(root, tetherJournal),
			TetherPlan{Slot: 1, Tun: "wbdtun0", Downstream: "ap0", Subnet: "192.168.43.0/24",
				Lease: h3099Lease + "/32", DNSPort: 51053, LegacyPriority: true})
		if e != nil {
			t.Fatal(e)
		}
		defer func() {
			if e := owner.Stop(); e != nil {
				t.Error(e)
			}
		}()
		for _, marker := range []string{"iptables", "ip6tables"} {
			z.in(z.router, marker, "-t", "mangle", "-I", "PREROUTING", "-i", "ap0", "-j", "MARK",
				"--set-xmark", "0x4000000/0x4000000")
		}
		for _, addr := range []string{"198.18.0.153", "fd42:77::53"} {
			out, e := z.runner(z.down, "python3")("-c", h3104TransparentDNSClient, addr)
			if e != nil || !strings.Contains(out, "H3104_PRIVATE_TRANSPARENT_DNS_PASS") {
				t.Fatalf("DNS53 did not reach the exact transparent sockets: %q %v\n%s\n%s", out, e,
					z.in(z.router, "iptables", "-t", "mangle", "-vxnL", "PREROUTING"),
					z.in(z.router, "ip6tables", "-t", "mangle", "-vxnL", "PREROUTING"))
			}
			t.Log(strings.TrimSpace(out))
		}
	})
}
