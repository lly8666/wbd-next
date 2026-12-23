package realityfront
import (
	"net/netip"
	"testing"

	"github.com/lly8666/wobuzhidao/internal/logicaltunnel"
)
func TestPLAN028ServerAccountBoundManualLeaseOnlyAfterAuth(t *testing.T){
 by:=map[string]string{"alice":"10.66.0.2/32","bob":"10.66.0.3/32"}
 for _,tc:=range []struct{user string;auto bool;want string}{
  {"alice",false,"10.66.0.2/32"},{"bob",false,"10.66.0.3/32"},{"alice",true,"10.66.0.2/32"},{"bob",true,"10.66.0.3/32"},{"mallory",false,""},{"mallory",true,""},
 }{
  got,err:=v4ServerSelectedManualLease4("",by,tc.user,tc.auto)
  if tc.want==""{if err==nil{t.Fatalf("unauthorized manual lease: %+v = %q",tc,got)}}else if err!=nil||got!=tc.want{t.Fatalf("bound account %+v got=%q err=%v",tc,got,err)}
 }
 if _,err:=v4ServerSelectedManualLease4("10.66.0.9/32",by,"alice",false);err==nil{t.Fatal("global manual & per-account conflict")}
 if _,err:=v4ServerSelectedManualLease4("10.66.0.9/32",by,"alice",true);err==nil{t.Fatal("auto must not escape global+roster conflict")}
 if _,err:=v4ServerSelectedManualLease4("10.66.0.9/32",nil,"alice",true);err==nil{t.Fatal("legacy singleton manual auto forbidden")}
 if _,err:=v4ServerSelectedManualLease4("",nil,"alice",false);err!=nil{t.Fatal(err)}
 if got,err:=v4ServerSelectedManualLease4("10.66.0.9/32",nil,"alice",false);err!=nil||got!="10.66.0.9/32"{t.Fatalf("legacy explicit lease changed: %q %v",got,err)}
}

func TestPLAN028BoundStaticManualAndPoolAutoSelection(t *testing.T){
 static:=map[string]string{"alice":"10.66.0.2/32"}
 for _,c:=range []struct{who string;auto,pool bool;want string;deny bool}{
  {"alice",false,true,"10.66.0.2/32",false},
  {"alice",true,true,"",false},
  {"bob",true,true,"",false},
  {"bob",false,true,"",true},
  {"alice",true,false,"10.66.0.2/32",false},
  {"bob",true,false,"",true},
 }{
  got,e:=v4ServerSelectedAdmissionLease4("",static,c.who,c.auto,c.pool)
  if (e!=nil)!=c.deny||(!c.deny&&got!=c.want){t.Fatalf("lease selector %+v got %q error %v",c,got,e)}
 }
 if _,e:=v4ServerSelectedAdmissionLease4("10.66.0.9/32",static,"alice",true,true);e==nil{t.Fatal("singleton/pool mode mixing accepted")}
}

// Model the existing Windows manual/automatic request selection with the
// server's actual policy. This never opens any transport or real device.
func TestH3128ManualAccountLeaseThenAutomaticPool(t *testing.T) {
	const username = "fixture-alice"
	static := map[string]string{username: "10.67.0.42/32"}
	pool := netip.MustParsePrefix("10.66.0.0/16")
	registry, err := logicaltunnel.NewLeaseRegistry(pool, 8)
	if err != nil {
		t.Fatal(err)
	}
	install := logicaltunnel.InstallationID{1}
	tunnel := logicaltunnel.DerivedTunnelID(username, install)
	req := AdmissionRequest{Username: username, InstallationID: install[:], TunnelID: tunnel[:]}
	manual, err := v4ServerSelectedAdmissionLease4("", static, username, req.AutoLease, true)
	if err != nil || manual != "10.67.0.42/32" {
		t.Fatalf("manual account address: %q, %v", manual, err)
	}
	req.AutoLease = true
	if fixed, err := v4ServerSelectedAdmissionLease4("", static, username, req.AutoLease, true); fixed != "" || err != nil {
		t.Fatalf("automatic request must go to the pool rather than the account's manual grant: %q, %v", fixed, err)
	}
	raw, err := V4AllocateAutomaticLease(registry, req)
	if err != nil {
		t.Fatal(err)
	}
	prefix, err := netip.ParsePrefix(raw)
	if err != nil || prefix.Bits() != 32 || !pool.Contains(prefix.Addr()) {
		t.Fatalf("expected a 10.66/16 lease without an auto reservation, got %q", raw)
	}
	t.Logf("manual %s -> automatic %s on same account and installation", manual, prefix)
}
