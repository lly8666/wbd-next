//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
	"encoding/json"
	"net/netip"
	"slices"
	"strings"
	"testing"
)

func TestPrivatePeerTCPDefaultPolicy(t *testing.T) {
	dedicated := netip.MustParsePrefix("10.67.0.1/15")
	old := netip.MustParsePrefix("10.66.0.1/24")
	server := config{role: "server", leasePool: netip.MustParsePrefix("10.66.0.0/16")}
	client := config{role: "client", autoIP: true, tlsVerifyServer: true}
	for _, tc := range []struct {
		name      string
		cfg       config
		tun       netip.Prefix
		on, given bool
		mode      string
		invalid   bool
	}{
		{"dedicated server default", server, dedicated, true, false, "1", false},
		{"ordinary server untouched", server, old, true, false, "0", false},
		{"explicit server off", server, dedicated, false, true, "0", false},
		{"manual-only server untouched", config{role: "server"}, dedicated, true, false, "0", false},
		{"explicit enable outside dedicated", server, old, true, true, "", true},
		{"verified client default", client, netip.Prefix{}, true, false, "auto", false},
		{"old explicit client enable", client, netip.Prefix{}, true, true, "1", false},
		{"explicit client off", client, netip.Prefix{}, false, true, "0", false},
		{"unverified connection unaffected", config{role: "client", autoIP: true}, netip.Prefix{}, true, false, "0", false},
		{"explicit client enable requires identity", config{role: "client", autoIP: true}, netip.Prefix{}, true, true, "", true},
		{"development VPN unchanged", config{role: "client", autoIP: true, tlsVerifyServer: true,
			systemVPN: systemVPNRequest{socket: "/owned/test", uid: 10000}}, netip.Prefix{}, true, false, "0", false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			cfg := tc.cfg
			var err error
			cfg.privatePeerTCP, cfg.privatePeerTCPRequired, err = privatePeerTCPPolicy(cfg, tc.tun, tc.on, tc.given)
			if (err != nil) != tc.invalid {
				t.Fatalf("policy error: %v", err)
			}
			if err == nil && privatePeerTCPNativeMode(cfg) != tc.mode {
				t.Fatalf("mode=%s want %s", privatePeerTCPNativeMode(cfg), tc.mode)
			}
		})
	}
}

func TestManagedPrivatePeerTCPInheritsOrKeepsExplicitValue(t *testing.T) {
	for payload, flag := range map[string]string{
		`{"raw-interface":"eth-test"}`:                          "",
		`{"raw-interface":"eth-test","private-peer-tcp":true}`:  "--private-peer-tcp=true",
		`{"raw-interface":"eth-test","private-peer-tcp":false}`: "--private-peer-tcp=false",
	} {
		var cfg managedServerConfig
		if err := json.Unmarshal([]byte(payload), &cfg); err != nil {
			t.Fatal(err)
		}
		args, clean, err := managedArgs(cfg)
		if err != nil {
			t.Fatal(err)
		}
		clean()
		n := 0
		for _, item := range args {
			if strings.HasPrefix(item, "--private-peer-tcp") {
				n++
			}
		}
		if (flag == "" && n != 0) || (flag != "" && (n != 1 || !slices.Contains(args, flag))) {
			t.Fatalf("managed choice unexpectedly changed: %s %v", payload, args)
		}
	}
}

func TestH3152DefaultDedicatedLANPool(t *testing.T) {
	for _, tc := range []struct{
		gateway, want string
		statics map[string]string
	}{
		{"10.66.0.1/15","10.66.128.0/17",nil},
		{"10.67.0.1/15","10.66.0.0/16",nil},
		{"10.66.0.1/15","10.66.192.0/18",map[string]string{"one":"10.66.128.7/32"}},
		{"10.66.0.1/24","10.66.0.128/25",nil},
	}{
		got,err:=defaultV4ServerLeasePool(netip.MustParsePrefix(tc.gateway),tc.statics)
		if err!=nil||got.String()!=tc.want{t.Fatalf("gateway %s: got %s, %v; want %s",tc.gateway,got,err,tc.want)}
	}
}
func TestH3152PrivateForwardOwnedRule(t *testing.T) {
	tag:="wbd-next-peer-forward-0123456789abcdef"
	r:=serverRuleReceipt{Kind:"private-peer-forward",Device:"wbdpeer0",Tag:tag}
	tool,table,args,err:=r.command()
	want:=[]string{"FORWARD","-i","wbdpeer0","-o","wbdpeer0","-s","10.66.0.0/15","-d","10.66.0.0/15","-m","comment","--comment",tag,"-j","ACCEPT"}
	if err!=nil||tool!="iptables"||table!="filter"||!slices.Equal(args,want){t.Fatalf("unexpected owned LAN rule %v: %v",args,err)}
	bad:=r;bad.Tag="unowned"
	if _,_,_,err=bad.command();err==nil{t.Fatal("unowned receipt accepted")}
}
