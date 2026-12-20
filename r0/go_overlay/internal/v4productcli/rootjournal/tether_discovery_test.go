package rootjournal

import (
	"reflect"
	"strings"
	"testing"
)

const h3098Example = `Tethering:
  Configuration:
    tetherableUsbRegexs: [rndis[0-9]+, usb[0-9]+]
    tetherableWifiRegexs: [wlan[0-9]+, ap[0-9]+]
    tetherableWifiP2pRegexs: [p2p[-a-z0-9]+, wlan77]
    tetherableBluetoothRegexs: [bnep[0-9]+]
    tetherableNcmRegexs: [ncm[0-9]+]
  Entitlement:
    unavailable: example
  Tether state:
    ap0 - TetheredState - lastError = 0
    wlan0 - AvailableState - lastError = 0
    ap1 - LocalHotspotState - lastError = 0
    wlan77 - TetheredState - lastError = 0
    usb0 - TetheredState - lastError = 0
    ncm0 - TetheredState - lastError = 0
    rndis5 - TetheredState - lastError = 1
    bnep0 - TetheredState - lastError = 0
    unknown0 - TetheredState - lastError = 0
  Hardware offload:
    Offload disabled
  Log:
    wlan9 - TetheredState - lastError = 0
`

func TestH3098RootTetherDiscoveryRequiresBothActiveAndTyped(t *testing.T) {
	got, err := AndroidTetherLinks(h3098Example)
	want := []AndroidTetherLink{{"ap0", 0}, {"ncm0", 4}, {"usb0", 1}}
	if err != nil || !reflect.DeepEqual(got, want) {
		t.Fatalf("got %#v, %v; want %#v", got, err, want)
	}
}
func TestH3098RootTetherDiscoveryRejectsUnsupportedOrEmpty(t *testing.T) {
	for _, s := range []string{"Permission Denial: can't dump.", strings.Replace(h3098Example, "Tether state:", "Last events:", 1),
		strings.Replace(h3098Example, "tetherableUsbRegexs: [rndis[0-9]+, usb[0-9]+]", "tetherableUsbRegexs: rndis*", 1),
		strings.Replace(h3098Example, "    ap0 - TetheredState - lastError = 0", "    ap0 - TetheredState - lastError = 0\n    ap0 - TetheredState - lastError = 0", 1)} {
		if got, err := AndroidTetherLinks(s); err == nil || len(got) != 0 {
			t.Fatalf("unverified input yielded scope %#v, %v", got, err)
		}
	}
	got, err := AndroidTetherLinks(strings.ReplaceAll(h3098Example, "TetheredState", "AvailableState"))
	if err != nil || len(got) != 0 {
		t.Fatalf("empty, authoritative roster should be empty; got %#v, %v", got, err)
	}
}
