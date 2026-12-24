//go:build linux && cgo && wbd_v4_embedded_go
package v4productcli
import(
 "context"
 "encoding/json"
 "net/netip"
 "os"
 "path/filepath"
 "strings"
 "testing"
 "time"

 "github.com/lly8666/wobuzhidao/internal/realityfront"
)
func TestPLAN030ConfigReusesServerParser(t *testing.T){
 dir:=t.TempDir()
 c:=defaultManagedConfig()
 c.ServerName="wbd.example.test"
 c.RouteKeyFile=filepath.Join(dir,"route.hex")
 c.TLSCert=filepath.Join(dir,"cert.pem")
 c.TLSKey=filepath.Join(dir,"key.pem")
 c.RawInterface="lo"
 c.Users=[]managedUser{{"one","password"}}
 if e:=managedMaterial(c);e!=nil{t.Fatal(e)}
 path:=filepath.Join(dir,"server.json")
 if e:=saveManagedConfig(path,c);e!=nil{t.Fatal(e)}
 before,e:=os.ReadFile(c.RouteKeyFile);if e!=nil{t.Fatal(e)}
 if e=saveManagedConfig(path,c);e!=nil{t.Fatal(e)}
 after,e:=os.ReadFile(c.RouteKeyFile);if e!=nil||string(before)!=string(after){t.Fatal("route key reset",e)}
 args,clean,e:=managedArgs(c);if e!=nil{t.Fatal(e)};defer clean()
 if strings.Contains(strings.Join(args," "),"password"){t.Fatal("password in argv")}
 cfg,e:=parse("server",args);if e!=nil{t.Fatal(e)}
 if !cfg.mixedModes||!cfg.serverAuto||cfg.localIP.IsValid()||cfg.outerMTU!=1460||cfg.users["one"]!="password"||!cfg.leasePool.IsValid(){t.Fatal("original parser semantics or default auto listen lost")}
 stored,configured,e:=loadManagedConfig(path)
 if e!=nil||stored.Listen!=""||strings.Contains(string(configured),"\"listen\""){t.Fatal("omitted listen was silently made explicit",e)}
 c.Listen="0.0.0.0:99999";if e=saveManagedConfig(path,c);e==nil{t.Fatal("invalid port accepted")}
 stored,unchanged,e:=loadManagedConfig(path);if e!=nil||stored.Listen!=""||string(unchanged)!=string(configured){t.Fatal("invalid config replaced valid file",e)}
}
func TestPLAN030FullConeServerConfig(t *testing.T){
 dir:=t.TempDir()
 path:=filepath.Join(dir,"server.json")
 control:=filepath.Join(dir,"clients.sock")
 c:=defaultManagedConfig()
 c.Listen="[2001:db8::5]:443" // Outer listener family is independent from IPv4 egress.
 c.ServerName="wbd.example.test"
 c.RawInterface="lo" // Config check only. No NAT, forward or interface mutation.
 c.RouteKeyFile=filepath.Join(dir,"route.hex")
 c.TLSCert=filepath.Join(dir,"cert.pem")
 c.TLSKey=filepath.Join(dir,"key.pem")
 c.Users=[]managedUser{{"one","password"}}

 on,off:=true,false
 cases:=[]struct{name string; stored *bool}{
  {"old-default",nil},{"explicit-off",&off},{"explicit-on",&on},{"return-to-default",nil},
 }
 for _,tc:=range cases{t.Run(tc.name,func(t *testing.T){
  c.FullCone=tc.stored
  if e:=saveManagedConfig(path,c);e!=nil{t.Fatal(e)}
  stored,data,e:=loadManagedConfig(path)
  if e!=nil{t.Fatal(e)}
  if original:=tc.stored;original==nil{
   if stored.FullCone!=nil||strings.Contains(string(data),"\"full-cone\""){t.Fatal("inherited default was made explicit")}
  }else if stored.FullCone==nil||*stored.FullCone!=*original||!strings.Contains(string(data),"\"full-cone\""){
   t.Fatalf("explicit JSON option did not survive Save and reload: want %t",*original)
  }
  for _,cli:=range []string{"","--full-cone","--full-cone=true","--full-cone=false"}{
   input:=[]string{"--config",path,"--socket",control}
   if cli!=""{input=append(input,cli)}
   opts,e:=parseManagedServeOptions(input)
   if e!=nil||opts.configPath!=path||opts.socket!=control||(opts.fullCone!=nil)!=(cli!=""){
    t.Fatalf("invalid serve options for %q: %v",cli,e)
   }
   effective,source,e:=opts.loadConfig()
   if e!=nil||string(source)!=string(data){t.Fatalf("could not load original disk config for %q: %v",cli,e)}
   args,clean,e:=managedArgs(effective);if e!=nil{t.Fatal(e)}
   cfg,e:=parse("server",args)
   clean()
   want:=stored.FullCone==nil||*stored.FullCone
   if cli!=""{want=cli!="--full-cone=false"}
   explicit:=stored.FullCone!=nil||cli!=""
   if e!=nil||cfg.fullCone!=want||cfg.fullConeExplicit!=explicit||
      cfg.serverAuto||cfg.localIP!=netip.MustParseAddr("2001:db8::5"){
    t.Fatalf("%q: Full Cone NAT (want %t explicit=%t) must be independent of outer IPv6 bind: %v",cli,want,explicit,e)
   }
  }
  disk,e:=os.ReadFile(path)
  if e!=nil||string(disk)!=string(data){t.Fatalf("serve override rewrote saved settings: %v",e)}
 })}
 c.FullCone=nil
 args,clean,e:=managedArgs(c);if e!=nil{t.Fatal(e)};defer clean()
 if _,e=parse("server",append(args,"--tun-name",c.RawInterface));e==nil||!strings.Contains(e.Error(),"distinct from tun-name"){
  t.Fatalf("Full Cone NAT accepted the TUN as its egress: %v",e)
 }
 if _,e=parse("server",append(args,"--raw-interface="));e==nil||!strings.Contains(e.Error(),"full-cone requires"){
  t.Fatalf("Full Cone NAT accepted an empty egress interface: %v",e)
 }
 for _,invalid:=range [][]string{{"--full-cone=invalid"},{"--full-cone","false"}}{
  if _,e:=parseManagedServeOptions(invalid);e==nil{t.Fatalf("invalid serve override accepted: %v",invalid)}
  if _,e:=parse("server",append(args,invalid...));e==nil{t.Fatalf("invalid server option accepted: %v",invalid)}
 }
 // An explicitly false flag is still a server-only option.
 for _,arg:=range []string{"--full-cone","--full-cone=true","--full-cone=false"}{
  if _,e:=parse("client",[]string{arg});e==nil||!strings.Contains(e.Error(),"flag provided but not defined: -full-cone"){
   t.Fatalf("client recognizes %s: %v",arg,e)
  }
 }
 if e:=os.WriteFile(path,[]byte("{\"full-cone\":\"true\"}"),0600);e!=nil{t.Fatal(e)}
 if _,_,e:=loadManagedConfig(path);e==nil{t.Fatal("malformed Full Cone NAT JSON accepted")}
}
func TestPLAN030IPv6ManagedListenMigrationAndExactReadback(t *testing.T){
 path:=filepath.Join(t.TempDir(),"server.json")
 for _,tc:=range []struct{key,host,port string}{
  {"","","443"},
  {`"listen":"0.0.0.0:443"`,"0.0.0.0","443"},
  {`"listen":":7443"`,"0.0.0.0","7443"},
  {`"listen":"[::]:7443"`,"::","7443"},
  {`"listen":"[2001:db8::5]:443"`,"2001:db8::5","443"},
 }{
  if e:=os.WriteFile(path,[]byte("{"+tc.key+"}"),0600);e!=nil{t.Fatal(e)}
  c,_,e:=loadManagedConfig(path);if e!=nil{t.Fatal(e)}
  host,port,e:=managedListen(c.Listen)
  if e!=nil||host!=tc.host||port!=tc.port{t.Fatalf("saved %s -> %s:%s %v",tc.key,host,port,e)}
 }
 c:=config{serverAuto:true,localPort:443,management:&serverManagement{revision:"rev"}}
 noListeners:=managedSnapshot(c,"",nil)
 if noListeners.State!="waiting"||noListeners.Listen!=""||len(noListeners.ListenEndpoints)!=0{t.Fatal(noListeners)}
 addrs:=[]netip.Addr{netip.MustParseAddr("2001:db8::2"),netip.MustParseAddr("192.0.2.2")}
 s:=managedSnapshot(c,"",nil,addrs...)
 if s.State!="ready"||s.Listen!="192.0.2.2:443"||strings.Join(s.ListenEndpoints,",")!="192.0.2.2:443,[2001:db8::2]:443"{t.Fatal(s)}
}
func TestPLAN030OnDemandSnapshotSocket(t *testing.T){
 ctx,cancel:=context.WithCancel(context.Background())
 m:=&serverManagement{path:filepath.Join(t.TempDir(),"clients.sock"),revision:"revision"}
 if e:=m.listen(ctx);e!=nil{t.Fatal(e)}
 defer func(){cancel();m.close()}()
 select{case <-m.requests:t.Fatal("snapshot without reader");case <-time.After(20*time.Millisecond):}
 result:=make(chan managementSnapshot,1)
 go func(){s,e:=readManagedSnapshot(m.path);if e!=nil{result<-managementSnapshot{State:e.Error()};return};result<-s}()
 select{
 case reply:=<-m.requests:reply<-managementSnapshot{State:"ready",ConfigRevision:"revision",Clients:[]managedClient{}}
 case <-time.After(time.Second):t.Fatal("request missing")
 }
 select{
 case s:=<-result:
  if s.State!="ready"||s.ConfigRevision!="revision"{t.Fatal(s)}
  b,_:=json.Marshal(s);if !strings.Contains(string(b),"\"clients\":[]"){t.Fatal(string(b))}
 case <-time.After(time.Second):t.Fatal("response missing")
 }
}

func TestPLAN030WatchCountersAndNegotiatedBudget(t *testing.T){
 a,b:=uint64(20),uint64(30)
 if v:=managedCounterRate(&a,&b,2);v==nil||*v!=5{t.Fatal(v)}
 if managedCounterRate(&b,&a,2)!=nil||managedCounterRate(nil,&a,2)!=nil{t.Fatal("counter reset not unknown")}
 r:=managedClient{Lanes:4,FEC:"fixed",ClientRecordLimit:1360,ServerRecordLimit:1420}
 r.applyNegotiatedBudget()
 if r.NegotiatedInnerCap==nil||*r.NegotiatedInnerCap!=1298{t.Fatalf("expected canonical Game FEC budget: %+v",r)}
 if r.ClientOuterSetting!=nil||r.ClientOSInnerMTU!=nil{t.Fatal("guessed remote MTU")}
 normal:=managedClient{Lanes:1}
 normal.applyIdentity(realityfront.ManagementSessionIdentity{NormalFECOff:true,ClientRecordLimit:1420,ServerRecordLimit:1420})
 normal.applyNegotiatedBudget()
 if normal.FEC!="off"||normal.NegotiatedInnerCap==nil||*normal.NegotiatedInnerCap!=1389{t.Fatalf("authenticated Normal/off budget missing: %+v",normal)}
 if normal.ClientOSInnerMTU!=nil{t.Fatal("guessed remote OS MTU")}
}

func TestPLAN030ManualAccountLeaseUsesOriginalParser(t *testing.T){
 dir:=t.TempDir();c:=defaultManagedConfig()
 c.ServerName="wbd.example.test";c.RawInterface="lo"
 if e:=json.Unmarshal([]byte(`{"tun-ipv4":"10.66.0.1/24","lease-pool":"10.66.0.128/25"}`),&c);e!=nil{t.Fatal(e)}
 c.RouteKeyFile=filepath.Join(dir,"route.hex");c.TLSCert=filepath.Join(dir,"cert.pem");c.TLSKey=filepath.Join(dir,"key.pem")
 c.Users=[]managedUser{{"one","password"}}
 c.ManualClientLeases=map[string]string{"one":"10.66.0.2/32"}
 c.PeerPersona="windows11"
 if e:=managedMaterial(c);e!=nil{t.Fatal(e)}
 args,clean,e:=managedArgs(c);if e!=nil{t.Fatal(e)};defer clean()
 cfg,e:=parse("server",args);if e!=nil{t.Fatal(e)}
 if cfg.manualClientLeases4["one"]!="10.66.0.2/32"||!cfg.mixedModes||cfg.tunCIDR!="10.66.0.1/15"||cfg.leasePool.String()!="10.66.128.0/17"||!cfg.privatePeerTCP{t.Fatal("managed automatic private LAN / account lease policy mismatch")}
}
