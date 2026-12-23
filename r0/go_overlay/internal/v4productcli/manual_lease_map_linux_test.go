//go:build linux && cgo && wbd_v4_embedded_go
package v4productcli
import("os";"path/filepath";"strings";"testing";"net/netip"
"github.com/lly8666/wobuzhidao/internal/logicaltunnel"
"github.com/lly8666/wobuzhidao/internal/realityfront")
func TestPLAN028AccountBoundManualLeaseConfig(t *testing.T){
 d:=t.TempDir()
 put:=func(n,s string)string{p:=filepath.Join(d,n);if e:=os.WriteFile(p,[]byte(s),0600);e!=nil{t.Fatal(e)};return p}
 users:=put("users.json",`{"alice":"alice-only","bob":"bob-only"}`)
 mapping:=put("mapping.json",`{"alice":"10.66.0.2/32","bob":"10.66.0.3/32"}`)
 base:=[]string{"--raw-interface","underlay0","--local-ip","10.25.0.1","--local-port","443","--tun-name","tuns0","--tun-ipv4","10.66.0.1/24","--server-name","wbd-v4.example.test","--route-key-hex",strings.Repeat("12",32),"--tls-cert","cert.pem","--tls-key","key.pem","--users-file",users,"--manual-client-leases-file",mapping}
 got,e:=parse("server",base);if e!=nil{t.Fatal(e)}
 if !got.leasePool.IsValid()||got.manualClientLease4.IsValid()||len(got.manualClientLeases4)!=2||got.manualClientLeases4["alice"]!="10.66.0.2/32"||got.manualClientLeases4["bob"]!="10.66.0.3/32"{t.Fatalf("wrong protected account map: %+v",got)}
 cases:=[]struct{name,content string}{
  {"duplicate",`{"alice":"10.66.0.2/32","bob":"10.66.0.2/32"}`},
  {"cross-account",`{"alice":"10.66.0.2/32","mallory":"10.66.0.3/32"}`},
  {"server-own-IP",`{"alice":"10.66.0.1/32","bob":"10.66.0.3/32"}`},
  {"outside-subnet",`{"alice":"10.99.0.2/32","bob":"10.66.0.3/32"}`},
  {"non32",`{"alice":"10.66.0.2/24","bob":"10.66.0.3/32"}`},
 }
 for _,tc:=range cases{t.Run(tc.name,func(t *testing.T){file:=put(tc.name+".json",tc.content);a:=append([]string(nil),base...);a[len(a)-1]=file;if _,e:=parse("server",a);e==nil{t.Fatal("unsafe account map accepted")}})}
 pool:=append(append([]string(nil),base...),"--lease-pool","10.66.0.128/25")
 if got,e:=parse("server",pool);e!=nil||!got.leasePool.IsValid()||!got.mixedModes{t.Fatalf("pool+manual account map must coexist: %+v %v",got,e)}
 partial:=put("partial.json",`{"alice":"10.66.0.2/32"}`)
 cloned:=append([]string(nil),pool...);cloned[len(base)-1]=partial
 if got,e:=parse("server",cloned);e!=nil||len(got.manualClientLeases4)!=1{t.Fatalf("partial static roster invalid: %+v %v",got,e)}
 if _,e:=parse("server",append(append([]string(nil),base...),"--lease-pool","10.66.0.0/25"));e==nil{t.Fatal("pool with fixed/server /32 overlap accepted")}
 if _,e:=parse("client",base);e==nil{t.Fatal("client passed server-owned map")}
}

func TestPLAN028AccountManualProtectedTunnelIdentity(t *testing.T){
 c:=config{manualClientLeases4:map[string]string{"alice":"10.66.0.2/32","bob":"10.66.0.3/32"}}
 fixed:=make([]byte,16);fixed[0]=1
 for _,username:=range []string{"alice","bob"}{
  req:=realityfront.AdmissionRequest{Username:username,TunnelID:fixed}
  if err:=originalV4ManualAccountTunnelAfterAuth(c,req);err!=nil{t.Fatalf("protected user %s: %v",username,err)}
 }
 for _,req:=range []realityfront.AdmissionRequest{
  {Username:"mallory",TunnelID:fixed},
  {Username:"alice",TunnelID:make([]byte,16)},
  {Username:"alice",TunnelID:fixed,AutoLease:true},
  {Username:"alice",TunnelID:[]byte{1}},
 }{
  if err:=originalV4ManualAccountTunnelAfterAuth(c,req);err==nil{t.Fatalf("unverified manual identity accepted %+v",req)}
 }
 c.manualClientLeases4=nil;c.tunnel[0]=2
 if err:=originalV4ManualAccountTunnelAfterAuth(c,realityfront.AdmissionRequest{Username:"alice",TunnelID:fixed});err==nil{t.Fatal("legacy single incorrect tunnel accepted")}
 same:=make([]byte,16);same[0]=2
 if err:=originalV4ManualAccountTunnelAfterAuth(c,realityfront.AdmissionRequest{Username:"alice",TunnelID:same});err!=nil{t.Fatal("legacy single exact tunnel rejected",err)}
}

func TestPLAN028SimpleSharedServerAutoAndManualDefaults(t *testing.T){
 d:=t.TempDir()
 put:=func(name,body string)string{p:=filepath.Join(d,name);if e:=os.WriteFile(p,[]byte(body),0600);e!=nil{t.Fatal(e)};return p}
 users:=put("users.json",`{"alice":"a","bob":"b"}`)
 static:=put("fixed.json",`{"alice":"10.66.0.2/32"}`)
 args:=[]string{"--raw-interface","underlay0","--local-ip","10.25.0.1",
  "--server-name","wbd.test","--route-key-hex",strings.Repeat("12",32),
  "--tls-cert","cert.pem","--tls-key","key.pem","--users-file",users,
  "--manual-client-leases-file",static}
 c,e:=parse("server",args)
 if e!=nil{t.Fatal(e)}
 if c.localPort!=443||!c.mixedModes||c.tunCIDR!="10.66.0.1/24"||
  !c.leasePool.IsValid()||len(c.manualClientLeases4)!=1{t.Fatal("invalid simple shared default")}
 if c.leasePool.Contains(netip.MustParseAddr("10.66.0.1"))||
  c.leasePool.Contains(netip.MustParseAddr("10.66.0.2")){t.Fatal("default pool steals reserved/server IP")}
 manual:=realityfront.AdmissionRequest{Username:"alice",TunnelID:append([]byte{1},make([]byte,15)...)}
 if e:=originalV4SharedLeaseRequestAfterAuth(c,manual,true);e!=nil{t.Fatal(e)}
 manual.Username="bob"
 if e:=originalV4SharedLeaseRequestAfterAuth(c,manual,true);e==nil{t.Fatal("unmapped manual request allowed")}
 var install logicaltunnel.InstallationID
 install[0]=23
 ident:=logicaltunnel.DerivedTunnelID("alice",install)
 auto:=realityfront.AdmissionRequest{Username:"alice",AutoLease:true,TunnelID:ident[:],InstallationID:install[:]}
 if e:=originalV4SharedLeaseRequestAfterAuth(c,auto,true);e!=nil{t.Fatalf("real installed auto client denied: %v",e)}
 auto.Username="bob"
 if e:=originalV4SharedLeaseRequestAfterAuth(c,auto,true);e==nil{t.Fatal("cross-account auto accepted")}
 high:=put("high.json",`{"alice":"10.66.0.200/32"}`)
 args[len(args)-1]=high
 alt,e:=parse("server",args)
 if e!=nil||alt.leasePool.Contains(netip.MustParseAddr("10.66.0.200")){t.Fatalf("high static /32 overlap: %s %v",alt.leasePool,e)}
}

func TestAutomaticPoolAndDeviceReservationTogether(t *testing.T){
 d:=t.TempDir()
 put:=func(n,s string)string{p:=filepath.Join(d,n);if e:=os.WriteFile(p,[]byte(s),0600);e!=nil{t.Fatal(e)};return p}
 users:=put("users.json","{\"alice\":\"fixture-a\",\"bob\":\"fixture-b\"}")
 static:=put("static-auto.json","[{\"username\":\"alice\",\"installation-id\":\"01000000000000000000000000000000\",\"lease4\":\"10.67.0.42/32\"}]")
 args:=[]string{"--raw-interface","underlay0","--local-ip","10.25.0.1","--server-name","private-lan.test","--route-key-hex",strings.Repeat("15",32),"--tls-cert","fixture-cert.pem","--tls-key","fixture-key.pem","--users-file",users,"--tun-ipv4","10.66.0.1/15","--lease-pool","10.66.128.0/17","--auto-client-reservations-file",static}
 c,e:=parse("server",args);if e!=nil{t.Fatal(e)}
 managed:=managedServerConfig{
  Listen:"10.25.0.1:443",RawInterface:"underlay0",ServerName:"private-lan.test",
  RouteKeyFile:put("fixture-route-key.hex",strings.Repeat("15",32)),
  TLSCert:"fixture-cert.pem",TLSKey:"fixture-key.pem",
  Users:[]managedUser{{Username:"alice",Password:"fixture-a"},{Username:"bob",Password:"fixture-b"}},
  TunIPv4:"10.66.0.1/15",LeasePool:"10.66.128.0/17",
  AutomaticClientReservations:[]automaticClientReservationConfig{
   {Username:"alice",InstallationID:"01000000000000000000000000000000",Lease4:"10.67.0.42/32"},
  },
 }
 managedArgv,cleanup,e:=managedArgs(managed);if e!=nil{t.Fatal(e)};defer cleanup()
 cc,e:=parse("server",managedArgv);if e!=nil{t.Fatal(e)}
 if len(c.autoClientReservations)!=1||len(cc.autoClientReservations)!=1||c.leasePool!=cc.leasePool{
  t.Fatal("managed JSON and direct CLI selected different IPv4 reservation policy")
 }
 for key,want:=range c.autoClientReservations{
  if cc.autoClientReservations[key]!=want{t.Fatal("managed JSON did not preserve the exact device reservation")}
 }
 reg,e:=logicaltunnel.NewLeaseRegistry(cc.leasePool,4096);if e!=nil{t.Fatal(e)}
 allocate:=originalV4AutomaticLease(reg,cc.autoClientReservations)
 for _,row:=range []struct{user string; n byte; fixed bool}{
  {"alice",1,true},{"alice",2,false},{"bob",1,false},{"alice",1,true},
 }{
  install:=logicaltunnel.InstallationID{row.n}
  tunnel:=logicaltunnel.DerivedTunnelID(row.user,install)
  request:=realityfront.AdmissionRequest{Username:row.user,AutoLease:true,TunnelID:tunnel[:],InstallationID:install[:]}
  assigned,e:=allocate(request);if e!=nil{t.Fatal(e)}
  lease:=netip.MustParsePrefix(assigned)
  if row.fixed {
   if lease.String()!="10.67.0.42/32"{t.Fatalf("wrong fixed IPv4: %s",lease)}
  }else if !c.leasePool.Contains(lease.Addr()){
   t.Fatalf("unreserved device received %s outside the automatic pool",lease)
  }
 }
 t.Run("h3128-three-clients",func(t *testing.T){replayH3128ThreeClientOffers(t,managed)})
}

func TestExpectedClientLease4CLIAndOSBoundary(t *testing.T){
 d:=t.TempDir()
 args:=[]string{"--raw-interface","test-interface","--local-ip","192.0.2.2","--local-port","41031",
  "--peer-ip","192.0.2.1","--peer-port","443","--server-name","private-lan.test","--route-key-hex",strings.Repeat("15",32),"--username","fixture","--password","config-fixture","--installation-id-file",filepath.Join(d,"fixture-installation")}
 c,err:=parse("client",args)
 if err!=nil||!c.autoIP||c.expectedLease4.IsValid(){t.Fatalf("old automatic config changed: %v",err)}
 fixed:=append(append([]string(nil),args...),"--expected-lease4","10.67.0.42/32")
 c,err=parse("client",fixed)
 if err!=nil{t.Fatal(err)}
 if !c.autoIP||c.expectedLease4.String()!="10.67.0.42"||c.tunCIDR!="169.254.240.1/32"{
  t.Fatal("the fixed setting changed the automatic request or populated the TUN address before authorization")
 }
 // A wrong assignment must return before any access to the OS or TUN.
 if err:=configureAuthenticatedClientIPv4(nil,c.expectedLease4)("10.66.128.12/32");err==nil||!strings.Contains(err.Error(),"check the device reservation"){
  t.Fatalf("different authenticated lease reached operating system setup: %v",err)
 }
 if err:=configureAuthenticatedClientIPv4(nil,c.expectedLease4)("10.67.0.42/24");err==nil||!strings.Contains(err.Error(),"invalid authenticated IPv4 lease"){
  t.Fatalf("existing /32 validation changed: %v",err)
 }
 for _,extra:=range [][]string{{"--auto-ip=false"},{"--auto-ip","--tun-ipv4","10.67.0.42/32"}}{
  argv:=append(append([]string(nil),fixed...),extra...)
  if _,err:=parse("client",argv);err==nil||!strings.Contains(err.Error(),"requires server-authorized auto-ip"){t.Fatalf("expected the authenticated configuration rejection: %v",err)}
 }
}

// Exercise the production configuration and post-auth allocation functions in
// one registry. Synthetic requests enter at the normal authenticated identity
// seam; this fixture never opens a root device, listener or tunnel.
func replayH3128ThreeClientOffers(t *testing.T, server managedServerConfig) {
	server.TunIPv4 = "10.67.0.1/15"
	server.LeasePool = "10.66.0.0/16"
	serverArgs, cleanup, err := managedArgs(server)
	if err != nil {
		t.Fatal(err)
	}
	defer cleanup()
	policy, err := parse("server", serverArgs)
	if err != nil {
		t.Fatal(err)
	}
	leases, err := logicaltunnel.NewLeaseRegistry(policy.leasePool, 4096)
	if err != nil {
		t.Fatal(err)
	}
	checkCredentials := originalV4CredentialCheck(policy)
	allocate := originalV4AutomaticLease(leases, policy.autoClientReservations)
	clients := []struct {
		label, account string
		install        logicaltunnel.InstallationID
		expected       string
		mustReject     bool
	}{
		{"alice-reserved", "alice", logicaltunnel.InstallationID{1}, "10.67.0.42", false},
		{"alice-different-installation", "alice", logicaltunnel.InstallationID{2}, "", false},
		{"bob-same-installation-bytes", "bob", logicaltunnel.InstallationID{1}, "10.67.0.42", true},
	}
	requests := make([]realityfront.AdmissionRequest, len(clients))
	expected := make([]netip.Addr, len(clients))
	assigned := make([]netip.Prefix, len(clients))
	var reservedWithBlankSetting []string
	for i, client := range clients {
		installation := filepath.Join(t.TempDir(), "installation")
		if err := os.WriteFile(installation, []byte(client.install.String()+"\n"), 0600); err != nil {
			t.Fatal(err)
		}
		argv := []string{"--raw-interface", "underlay0", "--local-ip", "192.0.2.2",
			"--local-port", "41031", "--peer-ip", "192.0.2.71", "--peer-port", "443",
			"--server-name", "private-lan.test", "--route-key-hex", strings.Repeat("15", 32),
			"--username", client.account, "--password", policy.users[client.account],
			"--installation-id-file", installation}
		if i == 0 {
			reservedWithBlankSetting = append([]string(nil), argv...)
		}
		if client.expected != "" {
			argv = append(argv, "--expected-lease4", client.expected)
		}
		settings, err := parse("client", argv)
		if err != nil {
			t.Fatalf("%s: %v", client.label, err)
		}
		if !settings.autoIP || settings.installation != client.install ||
			!checkCredentials(settings.username, settings.password) {
			t.Fatalf("%s: wrong ordinary auto-IP identity", client.label)
		}
		expected[i] = settings.expectedLease4
		requests[i] = realityfront.AdmissionRequest{
			Username: settings.username, AutoLease: settings.autoIP,
			TunnelID: settings.tunnel[:], InstallationID: settings.installation[:],
		}
	}
	offer := func(t *testing.T, i int) netip.Prefix {
		t.Helper()
		req := requests[i]
		if err := originalV4SharedLeaseRequestAfterAuth(policy, req, true); err != nil {
			t.Fatalf("fixture admission: %v", err)
		}
		raw, err := allocate(req)
		if err != nil {
			t.Fatal(err)
		}
		lease, err := netip.ParsePrefix(raw)
		if err != nil || !lease.Addr().Is4() || lease.Bits() != 32 {
			t.Fatalf("expected an IPv4 /32, got %q", raw)
		}
		return lease
	}

	t.Run("concurrent-offers", func(t *testing.T) {
		for i, client := range clients {
			i, client := i, client
			t.Run(client.label, func(t *testing.T) {
				t.Parallel()
				lease := offer(t, i)
				assigned[i] = lease
				if i == 0 {
					if lease.String() != "10.67.0.42/32" {
						t.Fatalf("reserved installation got %s", lease)
					}
				} else if !policy.leasePool.Contains(lease.Addr()) {
					t.Fatalf("unreserved installation got %s outside the 10.66 pool", lease)
				}
				if client.mustReject {
					// A conflicting local expectation must not install the
					// authentic dynamic address, and cannot claim Alice's /32.
					if err := configureAuthenticatedClientIPv4(nil, expected[i])(lease.String()); err == nil ||
						!strings.Contains(err.Error(), "check the device reservation") {
						t.Fatalf("client did not reject before OS setup: %v", err)
					}
					if err := checkExpectedClientLeaseBeforeOS(netip.Addr{}, lease.Addr()); err != nil {
						t.Fatalf("clearing the expectation did not permit the dynamic lease: %v", err)
					}
				} else if err := checkExpectedClientLeaseBeforeOS(expected[i], lease.Addr()); err != nil {
					t.Fatal(err)
				}
				t.Logf("offer=%s expected=%q reject_wrong_setting=%t", lease, client.expected, client.mustReject)
			})
		}
	})
	if !assigned[0].IsValid() || !assigned[1].IsValid() || !assigned[2].IsValid() ||
		assigned[0] == assigned[1] || assigned[0] == assigned[2] || assigned[1] == assigned[2] {
		t.Fatalf("expected three distinct leases: %v", assigned)
	}
	for i := len(clients) - 1; i >= 0; i-- {
		if renewed := offer(t, i); renewed != assigned[i] {
			t.Fatalf("%s: reconnect changed lease %s to %s", clients[i].label, assigned[i], renewed)
		}
	}
	t.Log("three distinct IPv4 addresses; reversed reconnect order preserved them")
	t.Run("clear-expectation-and-revoke-server-reservation", func(t *testing.T) {
		settings, err := parse("client", reservedWithBlankSetting)
		if err != nil {
			t.Fatal(err)
		}
		req := realityfront.AdmissionRequest{Username: settings.username, AutoLease: settings.autoIP,
			TunnelID: settings.tunnel[:], InstallationID: settings.installation[:]}
		if !req.AutoLease || settings.expectedLease4.IsValid() ||
			req.Username != requests[0].Username || settings.installation != clients[0].install ||
			string(req.TunnelID) != string(requests[0].TunnelID) {
			t.Fatal("clearing the field changed the automatic connection identity")
		}
		if err := originalV4SharedLeaseRequestAfterAuth(policy, req, true); err != nil {
			t.Fatal(err)
		}
		stillFixed, err := allocate(req)
		if err != nil || stillFixed != assigned[0].String() {
			t.Fatalf("clearing the local field must not revoke the server reservation: %q, %v", stillFixed, err)
		}
		t.Logf("cleared local expectation, server reservation unchanged: %s", stillFixed)

		// Model a fresh allocation service reading the updated configuration,
		// not a reload or disconnect of an actual network session.
		server.AutomaticClientReservations = nil
		args, cleanup, err := managedArgs(server)
		if err != nil {
			t.Fatal(err)
		}
		defer cleanup()
		updated, err := parse("server", args)
		if err != nil {
			t.Fatal(err)
		}
		registry, err := logicaltunnel.NewLeaseRegistry(updated.leasePool, 4096)
		if err != nil {
			t.Fatal(err)
		}
		if err := originalV4SharedLeaseRequestAfterAuth(updated, req, true); err != nil {
			t.Fatal(err)
		}
		assign := originalV4AutomaticLease(registry, updated.autoClientReservations)
		raw, err := assign(req)
		if err != nil {
			t.Fatal(err)
		}
		got, err := netip.ParsePrefix(raw)
		if err != nil || got.Bits() != 32 || !netip.MustParsePrefix("10.66.0.0/16").Contains(got.Addr()) {
			t.Fatalf("reservation removal did not return a 10.66/16 pool /32: %q", raw)
		}
		t.Logf("same installation after server reservation removal: %s", got)
	})
}
