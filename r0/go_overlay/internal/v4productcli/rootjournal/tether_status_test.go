package rootjournal

import (
	"reflect"
	"strings"
	"testing"
)

// AOSP Android 9/10 ConnectivityService delegates only the tethering
// section for the tethering argument; without it other network state would
// be exposed. The labels below follow android-9.0.0_r30 Tethering.dump.
const h3108EmbeddedTether = `Tethering:
  Configuration:
    tetherableUsbRegexs: [rndis[0-9]+]
    tetherableWifiRegexs: [ap[0-9]+]
    tetherableBluetoothRegexs: [bnep[0-9]+]
  Tether state:
    ap0 - TetheredState - lastError = 0
    rndis0 - TetheredState - lastError = 0
    bnep0 - TetheredState - lastError = 0
    ap1 - LocalHotspotState - lastError = 0
    Upstream wanted: true
    Current upstream interface(s): [wlan0]
  Hardware offload:
    Offload HALs not started
`

func TestH3108AndroidTetherSources(t *testing.T) {
	var reader AndroidTetherStatusReader
	var calls []string
	mode := "legacy"
	embedded := h3108EmbeddedTether
	run := func(args ...string) (string, error) {
		calls = append(calls, strings.Join(args, " "))
		if (args[2] == "tethering" && mode == "module") ||
			(args[2] == "connectivity" && mode == "legacy") {
			return embedded, nil
		}
		return "Can't find service", nil // dumpsys can return zero for a missing service.
	}
	assert := func(in []string, want []AndroidTetherLink) {
		t.Helper()
		calls = nil
		out, err := reader.Read(run)
		got, parse := AndroidTetherLinks(out)
		if err != nil || parse != nil || !reflect.DeepEqual(calls, in) || !reflect.DeepEqual(got, want) {
			t.Fatalf("calls=%v links=%v err=%v/%v", calls, got, err, parse)
		}
		if TetherHardwareObservation(ReadTetherHALView(out), -1) != TetherHardwareInactive {
			t.Fatal("unread legacy HAL cannot grant takeover")
		}
	}
	const module = "-t 2 tethering --short"
	const old = "-t 2 connectivity tethering --short"
	both := []AndroidTetherLink{{"ap0", 0}, {"rndis0", 1}}
	assert([]string{module, old}, both)
	embedded = strings.Replace(embedded, "ap0 - TetheredState", "ap0 - AvailableState", 1)
	assert([]string{old}, []AndroidTetherLink{{"rndis0", 1}})
	mode = "module"
	embedded = h3108EmbeddedTether
	assert([]string{old, module}, both)
	assert([]string{module}, both)
	mode = "nothing"
	calls = nil
	out, err := reader.Read(run)
	if err == nil || out != "" || !reflect.DeepEqual(calls, []string{module, old}) {
		t.Fatalf("missing service must not reuse stale roster: %q, %v, %v", out, err, calls)
	}
}
