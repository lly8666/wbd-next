package rootjournal

import (
	"encoding/json"
	"strings"
	"testing"
)

func TestH3099CountersFromOwnedIPv4Rules(t *testing.T) {
	p := TetherPlan{Version: 3, Slot: 1, Tun: "wbdtun0", Downstream: "ap0",
		Subnet: "192.168.43.0/24", Lease: "10.66.0.2/32", LegacyPriority: true}
	forward := "5 350 ACCEPT all -- ap0 wbdtun0 192.168.43.0/24 0.0.0.0/0 ctstate NEW,RELATED,ESTABLISHED /* wbd-next-root-tether-v2-1 */\n" +
		"0 0 ACCEPT all -- wbdtun0 ap0 0.0.0.0/0 192.168.43.0/24 ctstate RELATED,ESTABLISHED /* wbd-next-root-tether-v2-1 */\n" +
		"100 1000 ACCEPT all -- ap5 wbdtun0 192.168.44.0/24 0.0.0.0/0 /* wbd-next-root-tether-v2-2 */"
	nat := "2 128 SNAT all -- * wbdtun0 192.168.43.0/24 0.0.0.0/0 /* wbd-next-root-tether-v2-1 */ to:10.66.0.2"
	got, e := readTetherForwardObservation(p, forward, nat)
	if e != nil || got != (TetherForwardObservation{5, 0, 2}) {
		t.Fatalf("%#v: %v", got, e)
	}
	if _, e = readTetherForwardObservation(p, forward+"\n"+forward, nat); e == nil {
		t.Fatal("duplicated owned marker accepted")
	}
	if _, e = readTetherForwardObservation(p, forward, strings.Replace(nat, "10.66.0.2", "10.66.0.99", 1)); e == nil {
		t.Fatal("foreign NAT counter accepted")
	}
	raw, e := json.Marshal(p)
	if e != nil || strings.Contains(string(raw), "LegacyPriority") {
		t.Fatal("insertion ordering must not change the persisted journal", string(raw), e)
	}
}
