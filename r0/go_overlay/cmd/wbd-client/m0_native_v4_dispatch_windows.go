//go:build windows
package main

import (
 "errors"
 "flag"
 "crypto/x509"
 "fmt"
 "os"
 "net/netip"
 "strings"
 "time"
 "github.com/lly8666/wobuzhidao/internal/realityfront"
 "golang.org/x/net/idna"
)
// Mainline Windows CLI needs real V4 ownership, not a V3/PowerShell
// fallback. Without the source-locked native V4 build tag this is
// deliberately unavailable and cannot emit an OS Applied status.
type m0NativeV4Options struct {
 ServerIP netip.Addr
 RouteMode string // source-locked cold CN/LAN/All, not Go packet routing
 ChinaIPFile string // independent cold Rust CN table, never OS per-CIDR route fan-out
 ServerHost string // server domain, never TLS SNI
 ServerPort,SourcePort uint16
 ServerName string
 RouteKey []byte
 TrustedServerRoots *x509.CertPool
 TLSVerifyServer bool // opt-in certificate identity validation; default OFF for legacy compatibility
 PrivatePeerTCP bool // default true only at the CLI entry; valid authenticated /32 and full routing required
 PrivatePeerTCPExplicit bool // retain strict CLI behavior for a specific choice
 Username,Password string
 TunnelID [16]byte
 Installation [16]byte
 Lease4 netip.Prefix
 // For AutoLease, Lease4 is 0.0.0.0/32 until the protected TLS reply.
 AutoLease bool
 RequestedLease4 netip.Addr // optional protected address request; not the Wintun address
 RecordCipher uint8 // exact per-client protected V4 AEAD, never a server-global switch
 AdapterAlias,StatePath string
 OuterUplinkGUID string // optional Windows host adapter, cold selection only
 DNSServers4 []netip.Addr
 DedicatedDNSCapture4 []netip.Addr // optional owned /32s for explicitly named dedicated resolvers
 DirectDNS4 netip.Addr // original physical bootstrap and default manual split resolver
 CNSystemDNS bool // opt in to the selected adapter's configured ordinary IPv4 DNS for matching QNAMEs
 CNResolvedDNS4 netip.Addr // populated per cold generation, never saved or used for bootstrap
 DirectFlowHard uint32 // 0=16384 default; cold per-generation Direct-only hard cap, never Tunnel quota
 SplitEnable bool // real destination IPv4 split
 CNDomainDirect bool // CN QNAME uses direct DNS and implies China IPv4 split; never synthesizes addresses
 CNRulesFile string // optional absolute override of built-in CN domain table
 StartupPaddingMode string // canonical off/tls/flows; original Normal/Game per-lane M1
 QoS realityfront.ClientQoS // the original protected selection, kept across physical generations
 Direct4,Bypass4 []netip.Prefix
 TunnelMTU uint32 // derived inner Wintun IPv4 MTU
 ConnectionMTU uint32 // exact original --mtu outer IP/TCP MTU
 ControlStdin bool
 // Existing persisted CLI rotate-min/max: zero/zero disables. The
 // Windows native owner currently renews the whole generation.
 RotateMin,RotateMax time.Duration
 ReconnectMin,ReconnectMax time.Duration // existing validated CLI cold retry bounds
 ReconnectMaxAttempts,ReconnectAttemptsUsed int // 0 limit=infinite; resume only for exact launcher recovery
 reconnectReady func() // one actual native generation READY; no hot candidate consumes this budget
 DisableOuterRepair bool
 Mode m0WindowsV4Mode
 FEC2Mode,FEC2Profile,FEC2AutoPolicy,FEC2AutoStartProfile string
 // Explicit cold original Rust Health policy. Zero means 15/90/0 defaults;
 // the real M2 TX clock returns the effective, not GUI intent.
 HealthIntervalSeconds,HealthDeadSeconds,HealthDormantSeconds uint32
}
// Full-generation Windows renewal uses the same two per-lane incarnations
// as the shared Game server: up to 5s for M4 proof, then 10..20s predecessor
// RX grace plus the 1s retirement tick. This is not a hot per-lane interval.
const m0WindowsFullGenerationMinRotation = 30*time.Second
func m0WindowsValidateRotation(min,max time.Duration)error{
 if min==0&&max==0{return nil}
 if min<m0WindowsFullGenerationMinRotation||max<min||max>24*time.Hour{
  return fmt.Errorf("Windows full-generation rotate-min/max require 30s <= min <= max <= 24h, or both zero (server predecessor RX grace)")
 }
 return nil
}
// Default off has no per-DATA bookkeeping. Legacy boolean maps to tls.
// Explicit conflicting new mode is rejected rather than silently ignored.
// Canonical GUI/CLI mode is transported inside mandatory TLS Admission.
func m0WindowsProtectedStartupPaddingValue(mode string)(uint8,error){
 switch mode {
 case "","off":return 0,nil
 case "tls":return 1,nil
 case "flows":return 2,nil
 default:return 0,errors.New("invalid protected startup-padding mode")
 }
}
func m0CanonicalWindowsStartupPadding(mode string,legacy bool)(string,error){
 if mode==""{
  if legacy{return "tls",nil}
  return "off",nil
 }
 if mode!="off"&&mode!="tls"&&mode!="flows"{
  return "",errors.New("startup-padding must be off, tls or flows")
 }
 if legacy&&mode!="tls"{
  return "",errors.New("tls-startup-padding conflicts with startup-padding")
 }
 return mode,nil
}
var errM0NativeV4PacketBridge=errors.New("Windows original Go native V4 TLS authenticated, but public Rust M3 TCP/Wintun application packet bridge and full OS Applied/Stop remain NOT_RUN; refusing production network activation")

// Application-scoped TLS trust: a locally imported server certificate/CA
// adds no system-wide trust. Verification is opt-in using tls-verify-server.
func m0LoadWindowsV4ServerRoots(path string)(*x509.CertPool,error){
 if path==""{return nil,nil} // Use ordinary Windows system roots.
 raw,err:=os.ReadFile(path)
 if err!=nil{return nil,fmt.Errorf("trusted server PEM: %w",err)}
 if len(raw)==0||len(raw)>1<<20{return nil,fmt.Errorf("trusted server PEM invalid size")}
 roots:=x509.NewCertPool()
 if !roots.AppendCertsFromPEM(raw){return nil,fmt.Errorf("trusted server PEM contains no certificate")}
 return roots,nil
}

// PLAN029: --check-config validates names WITHOUT DNS. The real bootstrap
// happens at each cold Windows generation only.
func m0CanonicalWindowsServerHost(host string)(string,error){
 if host==""||len(host)>253{return "",errors.New("server-ip: IPv4, native IPv6 or dotted domain required")}
 host=strings.TrimSuffix(host,".")
 ascii,err:=idna.Lookup.ToASCII(host)
 if err!=nil||len(ascii)==0||len(ascii)>253{return "",errors.New("server-ip: invalid domain")}
 ascii=strings.ToLower(ascii)
 labels:=strings.Split(ascii,".")
 if len(labels)<2{return "",errors.New("server-ip: dotted domain required")}
 numeric:=true
 for _,label:=range labels{
  if len(label)==0||len(label)>63||label[0]=='-'||label[len(label)-1]=='-'{
   return "",errors.New("server-ip: invalid DNS label")
  }
  for _,r:=range label{
   if !(r>='a'&&r<='z')&&!(r>='0'&&r<='9')&&r!='-'{
    return "",errors.New("server-ip: invalid DNS hostname")
   }
   if r<'0'||r>'9'{numeric=false}
  }
 }
 if numeric{return "",errors.New("server-ip: not an IPv4 address")}
 return ascii,nil
}


// Numeric native IPv6 is unscoped, without brackets: the port and TLS
// server-name are distinct settings. A scope-dependent link-local server
// cannot be selected by a route-only address; link-local gateways are fine.
func m0WindowsServerEndpoint(text string,native bool)(netip.Addr,string,error){
 if ip,e:=netip.ParseAddr(text);e==nil{
  if ip.Is4()||native&&ip.Is6()&&!ip.Is4In6()&&ip.Zone()==""&&ip.IsGlobalUnicast(){
   return ip,"",nil
  }
  return netip.Addr{},"",errors.New("server-ip: use an unscoped native unicast IPv6 address")
 }
 name,err:=m0CanonicalWindowsServerHost(text)
 return netip.Addr{},name,err
}

func m0PrivatePeerTCPFlagSet() bool {
 explicit:=false
 flag.Visit(func(f *flag.Flag){if f.Name=="private-peer-tcp"{explicit=true}})
 return explicit
}
