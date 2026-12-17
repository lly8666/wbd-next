//go:build windows
package main
import "testing"
func TestPlan029ServerDomainValidationIsNotTLSNameOrNetworkIO(t *testing.T){
 for _,input:=range []string{"node.example.com","NODE.Example.COM.","xn--bcher-kva.example"}{
  got,e:=m0CanonicalWindowsServerHost(input)
  if e!=nil||got==""{t.Fatalf("valid name %s: %v",input,e)}
 }
 for _,input:=range []string{"::1","", "127.0.0.999","single-label","a..b","-bad.example","a/b.example"}{
  if _,e:=m0CanonicalWindowsServerHost(input);e==nil{t.Fatalf("bad domain allowed: %q",input)}
 }
}

func TestIPv6WindowsServerEndpointIsNumericWithoutDNS(t *testing.T){
 for _,literal:=range []string{"192.0.2.19","fd42:1::19","2001:db8:ffff:abcd:1234::1"}{
  ip,name,err:=m0WindowsServerEndpoint(literal,true)
  if err!=nil||ip.String()!=literal||name!=""{t.Fatalf("numeric %s: %s %s %v",literal,ip,name,err)}
 }
 for _,bad:=range []string{"::","::1","::ffff:192.0.2.1","fe80::1","fd42::1%eth0","ff02::1","[fd42::1]:443"}{
  if _,_,err:=m0WindowsServerEndpoint(bad,true);err==nil{t.Errorf("accepted %s",bad)}
 }
 if _,_,err:=m0WindowsServerEndpoint("fd42::1",false);err==nil{t.Fatal("activated retired non-native IPv6 path")}
 ip,name,err:=m0WindowsServerEndpoint("NODE.Example.COM.",true)
 if err!=nil||ip.IsValid()||name!="node.example.com"{t.Fatalf("domain changed: %v %s %v",ip,name,err)}
}
