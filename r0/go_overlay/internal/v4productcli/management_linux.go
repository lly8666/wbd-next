//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
 "bufio"
 "crypto/rand"
 "crypto/sha256"
 "crypto/tls"
 "crypto/x509"
 "encoding/hex"
 "encoding/json"
 "errors"
 "flag"
 "fmt"
 "io"
 "net"
 "net/netip"
 "os"
 "os/exec"
 "path/filepath"
 "runtime"
 "math"
 "strconv"
 "strings"
 "time"
)

const managedConfigPath="/etc/wbd-next/server.json"
const managedState="/var/lib/wbd-next"
const managedOpt="/opt/wbd-next"
const managedSocket="/run/wbd-next/clients.sock"
const managedUnit="/etc/systemd/system/wbd-next.service"

const managedJournalNamespace="wbd-next"
const managedJournalUnitDropIn="/etc/systemd/system/wbd-next.service.d/10-journal-namespace.conf"
const managedJournalLimitsDropIn="/etc/systemd/journald@wbd-next.conf.d/10-wbd-next.conf"
const managedJournalService="systemd-journald@wbd-next.service"
const managedJournalUnitContent="[Service]\nLogNamespace=wbd-next\n"
const managedJournalLimitsContent="[Journal]\nStorage=persistent\nSystemMaxUse=32M\nSystemMaxFileSize=4M\nRuntimeMaxUse=8M\nRuntimeMaxFileSize=1M\n"

func installManagedJournal()error{
 if e:=writeManagedFile(managedJournalLimitsDropIn,[]byte(managedJournalLimitsContent),0644);e!=nil{return e}
 return writeManagedFile(managedJournalUnitDropIn,[]byte(managedJournalUnitContent),0644)
}

// Only the dedicated WBD namespace is removed. The default journal and
// unrelated systemd drop-ins are not touched. Stop WBD before this function.
func uninstallManagedJournal()error{
 owned:=false
 for _,p:=range []string{managedJournalUnitDropIn,managedJournalLimitsDropIn}{
  if _,e:=os.Stat(p);e==nil{owned=true}else if !os.IsNotExist(e){return e}
 }
 if !owned{return nil}
 if e:=systemctl("stop",managedJournalService,"systemd-journald@wbd-next.socket","systemd-journald-varlink@wbd-next.socket");e!=nil{return e}
 b,e:=os.ReadFile("/etc/machine-id");if e!=nil{return e}
 id:=strings.TrimSpace(string(b))
 if raw,e:=hex.DecodeString(id);e!=nil||len(raw)!=16{return fmt.Errorf("invalid machine-id for WBD journal directory")}
 for _,p:=range []string{"/var/log/journal/"+id+"."+managedJournalNamespace,
  "/run/log/journal/"+id+"."+managedJournalNamespace,"/run/systemd/journal."+managedJournalNamespace}{
  if e:=os.RemoveAll(p);e!=nil{return e}
 }
 for _,p:=range []string{managedJournalUnitDropIn,managedJournalLimitsDropIn}{
  if e:=os.Remove(p);e!=nil&&!os.IsNotExist(e){return e}
  _=os.Remove(filepath.Dir(p)) // Keep any administrator's other drop-ins.
 }
 return nil
}


type managedUser struct{Username string `json:"username"`;Password string `json:"password"`}
type managedServerConfig struct{
 Listen string `json:"listen,omitempty"`
 ServerName string `json:"server-name"`
 RouteKeyFile string `json:"route-key-hex-file"`
 TLSCert string `json:"tls-cert,omitempty"`
 TLSKey string `json:"tls-key,omitempty"`
 Users []managedUser `json:"users"`
 RawInterface string `json:"raw-interface,omitempty"`
 TunName string `json:"tun-name,omitempty"`
 OuterMTU int `json:"outer-mtu,omitempty"`
 QoSEgressFq bool `json:"qos-egress-fq,omitempty"`
 FullCone *bool `json:"full-cone,omitempty"` // nil inherits the server default
 PrivatePeerTCP *bool `json:"private-peer-tcp,omitempty"` // nil follows the dedicated LAN default
 ManualClientLeases map[string]string `json:"manual-client-leases,omitempty"`
 AutomaticClientReservations []automaticClientReservationConfig `json:"auto-client-reservations,omitempty"`
 PeerPersona string `json:"peer-persona,omitempty"`
 Decoy string `json:"decoy,omitempty"`
 PublicAddress string `json:"public-address,omitempty"`
}
func defaultManagedConfig()managedServerConfig{
 return managedServerConfig{ServerName:"www.cisco.com",RouteKeyFile:managedState+"/route-key.hex",TLSCert:managedState+"/server.crt",TLSKey:managedState+"/server.key"}
}
func loadManagedConfig(path string)(managedServerConfig,[]byte,error){
 c:=defaultManagedConfig();b,e:=os.ReadFile(path);if e!=nil{return c,nil,e}
 e=json.Unmarshal(b,&c);return c,b,e
}
func writeManagedFile(path string,b []byte,mode os.FileMode)error{
 if e:=os.MkdirAll(filepath.Dir(path),0755);e!=nil{return e}
 f,e:=os.CreateTemp(filepath.Dir(path),".wbd-next-");if e!=nil{return e};defer os.Remove(f.Name())
 if e=f.Chmod(mode);e==nil{_,e=f.Write(b)};e=errors.Join(e,f.Close());if e!=nil{return e}
 return os.Rename(f.Name(),path)
}
func commandOutput(name string,args ...string)([]byte,error){
 b,e:=exec.Command(name,args...).CombinedOutput();if e!=nil{return b,fmt.Errorf("%s: %w: %s",name,e,strings.TrimSpace(string(b)))};return b,nil
}
func managedMaterial(c managedServerConfig)error{
 for _,p:=range []string{c.RouteKeyFile,c.TLSCert,c.TLSKey}{if e:=os.MkdirAll(filepath.Dir(p),0700);e!=nil{return e}}
 if _,e:=os.Stat(c.RouteKeyFile);os.IsNotExist(e){if e=initServerRouteKeyFile(c.RouteKeyFile);e!=nil{return e}}else if e!=nil{return e}
 _,ce:=os.Stat(c.TLSCert);_,ke:=os.Stat(c.TLSKey)
 if os.IsNotExist(ce)&&os.IsNotExist(ke){
  _,e:=commandOutput("openssl","req","-x509","-newkey","rsa:2048","-nodes","-days","36525","-subj","/CN="+c.ServerName,"-addext","subjectAltName=DNS:"+c.ServerName,"-keyout",c.TLSKey,"-out",c.TLSCert)
  if e!=nil{return e};return os.Chmod(c.TLSKey,0600)
 }
 return errors.Join(ce,ke)
}
func defaultUnderlay(host string)(string,error){
 family:="-4"
 ip,e:=netip.ParseAddr(host)
 if host!=""&&e!=nil{return "",fmt.Errorf("监听地址必须是本机 IPv4 或 [IPv6]:端口")}
 if nativeOuterIPv6(ip){family="-6"}
 // An exact bind may live on a non-default NIC. Locate it directly;
 // wildcard aliases choose a default device, then one assigned address.
 if ip.IsValid()&&!ip.IsUnspecified(){
  links,err:=net.Interfaces()
  if err!=nil{return "",err}
  selected:=""
  for _,link:=range links{
   addrs,err:=link.Addrs()
   if err!=nil{return "",err}
   if _,err=chooseUnderlayAddress(addrs,ip);err!=nil{continue}
   if selected!=""{return "",fmt.Errorf("多个网卡配置了该监听地址，请指定 raw-interface")}
   selected=link.Name
  }
  if selected==""{return "",fmt.Errorf("本机未配置监听地址 %s",ip)}
  return selected,nil
 }
 iface,err:=defaultUnderlayRoute(family)
 if err==nil||host!=""{return iface,err}
 // Default auto binds both families on ONE NIC. Keep the old IPv4
 // default device when present; on a v6-only host choose its default.
 iface,v6Err:=defaultUnderlayRoute("-6")
 if v6Err==nil{return iface,nil}
 return "",errors.Join(err,v6Err)
}
func defaultUnderlayRoute(family string)(string,error){
 b,e:=commandOutput("ip","-j",family,"route","show","default");if e!=nil{return "",e}
 var routes []struct{Dev string `json:"dev"`}
 if e=json.Unmarshal(b,&routes);e!=nil{return "",e}
 if len(routes)==0||routes[0].Dev==""{return "",fmt.Errorf("没有 %s 默认路由，请配置 raw-interface",family)}
 return routes[0].Dev,nil
}
func managedListen(listen string)(host,port string,err error){
 if listen==""{return "","443",nil} // missing setting uses auto, not an IPv4 wildcard
 host,port,err=net.SplitHostPort(listen)
 if host==""{host="0.0.0.0"} // retain old explicit :port interpretation
 return
}
// Convert the JSON management surface into the EXISTING server parser.
// Roster lives only in a private temporary file, never in process argv.
func managedArgs(c managedServerConfig)([]string,func(),error){
 noop:=func(){}
 host,port,e:=managedListen(c.Listen);if e!=nil{return nil,noop,e}
 if c.QoSEgressFq&&c.RawInterface==""{return nil,noop,fmt.Errorf("qos-egress-fq 需要显式指定专用 raw-interface")}
 iface:=c.RawInterface;if iface==""{iface,e=defaultUnderlay(host);if e!=nil{return nil,noop,e}}
 users:=make(map[string]string,len(c.Users))
 for _,u:=range c.Users{if _,ok:=users[u.Username];ok{return nil,noop,fmt.Errorf("重复账号: %s",u.Username)};users[u.Username]=u.Password}
 roster,e:=json.Marshal(users);if e!=nil{return nil,noop,e}
 tmp,e:=os.MkdirTemp("","wbd-next-roster-");if e!=nil{return nil,noop,e}
 clean:=func(){_ = os.RemoveAll(tmp)}
 path:=filepath.Join(tmp,"users.json")
 if e=os.WriteFile(path,roster,0600);e!=nil{clean();return nil,noop,e}
 args:=[]string{"--mode","shared","--raw-interface",iface,"--local-port",port,"--server-name",c.ServerName,"--route-key-hex-file",c.RouteKeyFile,"--tls-cert",c.TLSCert,"--tls-key",c.TLSKey,"--users-file",path}
 if host!=""{args=append(args,"--local-ip",host)}
 if c.TunName!=""{args=append(args,"--tun-name",c.TunName)}
 if c.OuterMTU!=0{args=append(args,"--outer-mtu",strconv.Itoa(c.OuterMTU))}
 if c.QoSEgressFq{args=append(args,"--qos-egress-fq")}
 if c.FullCone!=nil{args=append(args,"--full-cone="+strconv.FormatBool(*c.FullCone))}
 if c.PrivatePeerTCP!=nil{args=append(args,"--private-peer-tcp="+strconv.FormatBool(*c.PrivatePeerTCP))}
 if len(c.ManualClientLeases)>0{
  b,e:=json.Marshal(c.ManualClientLeases);if e!=nil{clean();return nil,noop,e}
  p:=filepath.Join(tmp,"manual-leases.json");if e=os.WriteFile(p,b,0600);e!=nil{clean();return nil,noop,e}
  args=append(args,"--manual-client-leases-file",p)
 }
 if len(c.AutomaticClientReservations)>0{
  b,e:=json.Marshal(c.AutomaticClientReservations);if e!=nil{clean();return nil,noop,e}
  p:=filepath.Join(tmp,"auto-client-reservations.json");if e=os.WriteFile(p,b,0600);e!=nil{clean();return nil,noop,e}
  args=append(args,"--auto-client-reservations-file",p)
 }
 if c.PeerPersona!=""{args=append(args,"--peer-persona",c.PeerPersona)}
 if c.Decoy!=""{args=append(args,"--decoy",c.Decoy)}
 return args,clean,nil
}
func checkManagedConfig(c managedServerConfig)error{
 args,clean,e:=managedArgs(c);if e!=nil{return e};defer clean()
 cfg,e:=parse("server",args);if e!=nil{return e}
 if _,e=net.InterfaceByName(cfg.rawInterface);e!=nil{return e}
 return verifyManagedCertificate(c)
}
func verifyManagedCertificate(c managedServerConfig)error{
 pair,e:=tls.LoadX509KeyPair(c.TLSCert,c.TLSKey);if e!=nil{return e}
 cert,e:=x509.ParseCertificate(pair.Certificate[0]);if e!=nil{return e}
 if e=cert.VerifyHostname(c.ServerName);e!=nil{return fmt.Errorf("TLS证书不匹配借站域名 %s: %w",c.ServerName,e)}
 return nil
}
func saveManagedConfig(path string,c managedServerConfig)error{
 // A site change must not leave verified clients with the previous SNI
 // certificate. Keep the original pair until the new config is saved.
 // Only locally generated managed pairs may be replaced automatically.
 if filepath.Dir(c.TLSCert)==managedState&&filepath.Dir(c.TLSKey)==managedState{
  if pair,e:=tls.LoadX509KeyPair(c.TLSCert,c.TLSKey);e==nil{
   if cert,x:=x509.ParseCertificate(pair.Certificate[0]);x==nil&&cert.VerifyHostname(c.ServerName)!=nil{
    sum:=sha256.Sum256([]byte(c.ServerName));stem:=filepath.Join(managedState,"site-"+hex.EncodeToString(sum[:8]))
    c.TLSCert=stem+".crt";c.TLSKey=stem+".key"
   }
  }
 }
 if e:=managedMaterial(c);e!=nil{return e}
 if e:=checkManagedConfig(c);e!=nil{return e}
 b,e:=json.MarshalIndent(c,"","  ");if e!=nil{return e}
 return writeManagedFile(path,append(b,'\n'),0600)
}
type managedServeOptions struct{
 configPath,socket string
 fullCone *bool // temporary CLI override only
}
func parseManagedServeOptions(args []string)(managedServeOptions,error){
 var o managedServeOptions
 flags:=flag.NewFlagSet("wbd-next serve",flag.ContinueOnError)
 flags.StringVar(&o.configPath,"config",managedConfigPath,"服务端 JSON 配置路径")
 flags.StringVar(&o.socket,"socket",managedSocket,"本地管理 socket 路径")
 fullCone:=flags.Bool("full-cone",true,"仅本次运行覆盖配置；用 --full-cone=false 关闭 IPv4 UDP Full Cone NAT")
 if e:=flags.Parse(args);e!=nil{return o,e}
 if flags.NArg()!=0{return o,fmt.Errorf("serve 不接受位置参数；关闭 Full Cone NAT 请用 --full-cone=false")}
 flags.Visit(func(f *flag.Flag){if f.Name=="full-cone"{o.fullCone=fullCone}})
 return o,nil
}
func(o managedServeOptions)loadConfig()(managedServerConfig,[]byte,error){
 c,b,e:=loadManagedConfig(o.configPath)
 if e==nil&&o.fullCone!=nil{c.FullCone=o.fullCone}
 return c,b,e
}
func serveManaged(o managedServeOptions)error{
 c,b,e:=o.loadConfig();if e!=nil{return e}
 if e=verifyManagedCertificate(c);e!=nil{return e}
 args,clean,e:=managedArgs(c);if e!=nil{return e};defer clean()
 hash:=sha256.Sum256(b) // Revision of on-disk configuration, not transient CLI overrides.
 manager:=&serverManagement{path:o.socket,revision:hex.EncodeToString(hash[:])}
 // The installed service (or its usual foreground command) shares one
 // receipt. Custom private sockets keep their existing standalone scope.
 if o.socket==managedSocket{
  network,err:=openServiceNetwork(managedNetworkPath);if err!=nil{return err}
  defer network.lock.Close()
  if err=network.reap();err!=nil{return err}
  manager.network=network
 }
 if err:=runManagedProduct("server",args,manager);err!=nil{return err}
 if manager.network!=nil{return manager.network.clear()}
 return nil
}
func managedRSTTool(ip netip.Addr)string{
 if nativeOuterIPv6(ip){return "ip6tables"}
 return "iptables"
}
// Only an exact local address+device+port suppresses this kernel's RST.
// Auto owns the rule beside each selected raw socket, including CLI starts;
// the explicit unmanaged CLI retains the preexisting firewall convention.
func managedRSTRule(device string,addr netip.Addr,port uint16,tag string)[]string{
 return []string{"OUTPUT","-o",device,"-s",addr.String(),"-p","tcp","--sport",strconv.Itoa(int(port)),"--tcp-flags","RST","RST","-m","comment","--comment",tag,"-j","DROP"}
}
func prepareManagedRST(c config,addr netip.Addr)(func()error,error){
 if !usableOuterAddr(addr){return nil,fmt.Errorf("RST rule requires a concrete original listener address")}
 tag:="wbd-next-managed"
 if c.serverAuto{tag="wbd-next-auto-"+strconv.Itoa(os.Getpid())}
 n:=c.serviceNet()
 if n!=nil{
  var id [8]byte
  if _,err:=rand.Read(id[:]);err!=nil{return nil,err}
  tag="wbd-next-managed-"+hex.EncodeToString(id[:])
 }
 receipt:=serverRuleReceipt{Kind:"rst",Tag:tag,Device:c.rawInterface,Source:addr.String(),Port:c.localPort}
 if err:=n.rule(receipt,true);err!=nil{return nil,err}
 rule:=managedRSTRule(c.rawInterface,addr,c.localPort,tag)
 rst:=func(op string)error{
  _,err:=commandOutput(managedRSTTool(addr),append([]string{"-w","3",op},rule...)...)
  return err
 }
 if err:=rst("-I");err!=nil{
  // Normally iptables failed before changing anything. Reconcile the
  // exact pending rule if a managed child died before returning.
  if n!=nil{
   cleanup:=removeServiceIPRule(serviceNetworkExec,managedRSTTool(addr),"filter",rule)
   if cleanup==nil{cleanup=n.rule(receipt,false)}
   err=errors.Join(err,cleanup)
  }
  return nil,err
 }
 return func()error{
  if err:=rst("-D");err!=nil{return err}
  return n.rule(receipt,false)
 },nil
}
func prepareManagedIPv4Forwarding(owner ...*serviceNetwork)(func()error,error){
 // Forwarding/NAT continue to serve only inner IPv4, regardless of the
 // number or family of outer raw endpoints.
 original,e:=os.ReadFile(serviceForward);if e!=nil{return nil,e}
 if strings.TrimSpace(string(original))=="1"{return func()error{return nil},nil}
 if len(owner)!=0{
  if e=owner[0].update(func(p *serviceNetworkReceipt){p.Forward0=true});e!=nil{return nil,e}
 }
 if e=os.WriteFile(serviceForward,[]byte("1\n"),0644);e!=nil{return nil,e}
 return func()error{
  current,err:=os.ReadFile("/proc/sys/net/ipv4/ip_forward");if err!=nil{return err}
  if strings.TrimSpace(string(current))!="1"{return nil}
  return os.WriteFile("/proc/sys/net/ipv4/ip_forward",original,0644)
 },nil
}
func prepareManagedNetwork(c config)(func()error,error){
 if c.serverAuto{return prepareManagedIPv4Forwarding(c.serviceNet())}
 drop,err:=prepareManagedRST(c,c.localIP);if err!=nil{return nil,err}
 forwarding,err:=prepareManagedIPv4Forwarding(c.serviceNet());if err!=nil{return nil,errors.Join(err,drop())}
 return func()error{return errors.Join(drop(),forwarding())},nil
}
const managedHelp=`WBD Next 服务端管理
  wbd-next                   中文菜单（终端）
  wbd-next install [--config PATH]  安装并开机启动（当前完整包）
  wbd-next config [--file PATH]  修改配置 / 导入配置，保存后重启生效
  wbd-next config check [--config PATH]
  wbd-next config export USER [--output PATH]  导出连接资料
  wbd-next status [--json]
  wbd-next clients [--json] [--watch]
  wbd-next start | stop | restart | logs
  wbd-next enable | disable   开启/关闭开机启动，不改变当前服务
  wbd-next uninstall [--yes]
  wbd-next serve --config PATH [--full-cone=false]  前台服务；参数仅覆盖本次运行
`
func terminalInput()bool{s,e:=os.Stdin.Stat();return e==nil&&s.Mode()&os.ModeCharDevice!=0}
func prompt(r *bufio.Reader,label,def string)(string,error){
 fmt.Printf("%s [%s]: ",label,def);v,e:=r.ReadString('\n');if e!=nil{return "",e};v=strings.TrimSpace(v);if v==""{v=def};return v,nil
}
func passwordPrompt(r *bufio.Reader)(string,error){
 fmt.Print("密码（不回显）: ")
 off:=exec.Command("stty","-echo");off.Stdin=os.Stdin;if e:=off.Run();e!=nil{return "",e}
 defer func(){on:=exec.Command("stty","echo");on.Stdin=os.Stdin;_ = on.Run();fmt.Println()}()
 v,e:=r.ReadString('\n');return strings.TrimRight(v,"\r\n"),e
}
func editManagedConfig(r *bufio.Reader)error{
 c,_,e:=loadManagedConfig(managedConfigPath);if os.IsNotExist(e){c=defaultManagedConfig()}else if e!=nil{return e}
 if c.Listen,e=prompt(r,"监听（auto 自动双栈，或 IPv4:端口/[IPv6]:端口）",c.Listen);e!=nil{return e}
 if c.Listen=="auto"{c.Listen=""}
 if c.ServerName,e=prompt(r,"借站域名",c.ServerName);e!=nil{return e}
 if c.PublicAddress,e=prompt(r,"客户端连接地址（公网IP或域名）",c.PublicAddress);e!=nil{return e}
 if c.RawInterface,e=prompt(r,"网卡（留空自动）",c.RawInterface);e!=nil{return e}
 coneState:="默认开启"
 if c.FullCone!=nil{
  coneState="明确关闭"
  if *c.FullCone{coneState="明确开启"}
 }
 cone,e:=prompt(r,"Full Cone NAT（IPv4 UDP；当前"+coneState+"；on 开 / off 关 / default 默认 / keep 保持）","keep")
 if e!=nil{return e}
 switch cone{
 case "on","off":v:=cone=="on";c.FullCone=&v
 case "default":c.FullCone=nil
 case "keep":
 default:return fmt.Errorf("Full Cone NAT 请选择 on、off、default 或 keep")
 }
 fmt.Print("现有账号: ");for _,u:=range c.Users{fmt.Printf("%s ",u.Username)};fmt.Println()
 action,e:=prompt(r,"账号操作 add/replace/delete/keep","keep");if e!=nil{return e}
 if action!="keep"||len(c.Users)==0{
  name,e:=prompt(r,"账号","user1");if e!=nil{return e}
  if action=="delete"{
   for i,u:=range c.Users{if u.Username==name{c.Users=append(c.Users[:i],c.Users[i+1:]...);delete(c.ManualClientLeases,name);break}}
   kept:=c.AutomaticClientReservations[:0]
   for _,r:=range c.AutomaticClientReservations{if r.Username!=name{kept=append(kept,r)}}
   c.AutomaticClientReservations=kept
  }else{
   pass,e:=passwordPrompt(r);if e!=nil{return e}
   found:=false;for i,u:=range c.Users{if u.Username==name{c.Users[i].Password=pass;found=true}}
   if !found{c.Users=append(c.Users,managedUser{name,pass})}
  }
 }
 if e=saveManagedConfig(managedConfigPath,c);e!=nil{return e}
 fmt.Println("配置已保存；重启服务生效。客户端连接资料如有变化请重新导出。")
 if answer,e:=prompt(r,"开机启动 enable/disable/keep","keep");e==nil&&(answer=="enable"||answer=="disable"){if _,x:=os.Stat(managedUnit);x==nil{return systemctl(answer,"wbd-next.service")}}
 return nil
}
func argValue(args []string,key,def string)string{for i:=0;i+1<len(args);i++{if args[i]==key{return args[i+1]}};return def}
func hasArg(args []string,key string)bool{for _,v:=range args{if v==key{return true}};return false}
func systemctl(args ...string)error{b,e:=commandOutput("systemctl",args...);if e==nil&&len(b)>0{fmt.Print(string(b))};return e}
func getUnitState()string{
 b,_:=exec.Command("systemctl","is-active","wbd-next.service").Output();return strings.TrimSpace(string(b))
}
func managedVersion()string{
 for _,p:=range []string{managedOpt+"/manifest.json",filepath.Join(filepath.Dir(os.Args[0]),"manifest.json")}{
  b,e:=os.ReadFile(p);if e!=nil{continue};var v struct{Source string `json:"source_sha"`};if json.Unmarshal(b,&v)==nil&&v.Source!=""{return v.Source}
 };return "unknown"
}
func showManagedStatus(asJSON bool)error{
 unit:=getUnitState();c,b,e:=loadManagedConfig(managedConfigPath)
 enabled,_:=exec.Command("systemctl","is-enabled","wbd-next.service").Output()
 v:=map[string]any{"service":unit,"installed":!os.IsNotExist(e),"autostart":strings.TrimSpace(string(enabled)),"source_sha":managedVersion(),"dormant_devices":nil}
 listen:=c.Listen
 if listen==""{listen="自动（端口 443）"}
 if e==nil{sum:=sha256.Sum256(b);v["listen"]=c.Listen;v["server_name"]=c.ServerName;v["disk_revision"]=hex.EncodeToString(sum[:])}
 if s,e:=readManagedSnapshot(managedSocket);e==nil{
  v["running_revision"]=s.ConfigRevision;v["online_devices"]=len(s.Clients);v["native_ready"]=s.State=="ready"
  v["listen_endpoints"]=s.ListenEndpoints
  if len(s.ListenEndpoints)>0{listen=strings.Join(s.ListenEndpoints,", ")}else if s.State=="waiting"{listen="等待可用地址"}
 }else{v["native_ready"]=false}
 if asJSON{return json.NewEncoder(os.Stdout).Encode(v)}
 label:=map[string]string{"active":"运行中","inactive":"已停止","failed":"启动失败","activating":"启动中"}[unit];if label==""{label="未安装"}
 fmt.Printf("WBD Next 服务端：%s；监听 %s；借站域名 %s；自启 %s\n",label,listen,c.ServerName,strings.TrimSpace(string(enabled)))
 fmt.Printf("版本/SOURCE：%s\n",v["source_sha"])
 if n,ok:=v["online_devices"];ok{fmt.Printf("在线设备：%v；休眠设备：未知（当前owner未提供休眠租约快照）\n",n)}
 if v["disk_revision"]!=nil&&v["running_revision"]!=nil&&v["disk_revision"]!=v["running_revision"]{fmt.Println("磁盘配置已变化，需重启服务。")}
 return nil
}
func formatCounter(p *uint64)string{if p==nil{return "未知"};return fmt.Sprint(*p)}
func formatMTU(p *uint32)string{if p==nil{return "未知"};return fmt.Sprint(*p)}
func showManagedClients(args []string)error{
 var previous managementSnapshot
 var previousAt time.Time
 for{
  s,e:=readManagedSnapshot(argValue(args,"--socket",managedSocket));if e!=nil{return fmt.Errorf("读取运行中的服务失败: %w",e)}
  now:=time.Now()
  if !previousAt.IsZero(){
   delta:=now.Sub(previousAt).Seconds()
   if delta>0{for i:=range s.Clients{r:=&s.Clients[i];for _,p:=range previous.Clients{
    if p.Account!=r.Account||p.Device!=r.Device||p.Session!=r.Session{continue}
    r.RxRecordsPerSecond=managedCounterRate(p.RxRecords,r.RxRecords,delta)
    r.TxRecordsPerSecond=managedCounterRate(p.TxRecords,r.TxRecords,delta)
    r.GameCopiedPerSecond=managedCounterRate(p.GameCopied,r.GameCopied,delta)
    r.GameDeliveredPerSecond=managedCounterRate(p.GameDelivered,r.GameDelivered,delta)
   }}}
  }
  if hasArg(args,"--json"){if e=json.NewEncoder(os.Stdout).Encode(s);e!=nil{return e}}else{
   fmt.Printf("在线设备 %d；服务端外层上限 %d；TUN OS MTU %d\n",len(s.Clients),s.ServerOuterLimit,s.TunOSMTU)
   for _,r:=range s.Clients{
    fmt.Printf("%s/%s 会话=%s  %s  %s  %s %d lane  %s  FEC=%s/%d  %ds  %s\n",r.Account,r.Device,r.Session,r.TunnelIP,r.RemoteIP,r.Mode,r.Lanes,r.Cipher,r.FEC,r.FECProfile,r.ConnectedSeconds,r.State)
    fmt.Printf("  MTU: 客户端外层设置=%s  C2S/S2C有效外层=%s/%s  自动内层上限=%s（协商预算，非客户端OS读回）\n",formatMTU(r.ClientOuterSetting),formatMTU(r.C2SEffectiveOuter),formatMTU(r.S2CEffectiveOuter),formatMTU(r.NegotiatedInnerCap))
    fmt.Printf("  原生记录 RX/TX=%s/%s  Game复制/首达=%s/%s；真实业务字节/速率、最近业务、RTT/丢包：无可用带年龄样本\n",formatCounter(r.RxRecords),formatCounter(r.TxRecords),formatCounter(r.GameCopied),formatCounter(r.GameDelivered))
   }
  }
  if !hasArg(args,"--watch"){return nil};previous=s;previousAt=now;time.Sleep(2*time.Second)
 }
}
func managedCounterRate(old,new *uint64,seconds float64)*float64{
 if old==nil||new==nil||*new<*old||seconds<=0{return nil};v:=math.Round(float64(*new-*old)/seconds*10)/10;return &v
}
func exportManagedClient(args []string)error{
 if len(args)<1{return fmt.Errorf("指定账号")}
 c,_,e:=loadManagedConfig(managedConfigPath);if e!=nil{return e}
 if c.PublicAddress==""{return fmt.Errorf("请配置 public-address")}
 var u managedUser;for _,v:=range c.Users{if v.Username==args[0]{u=v;break}}
 if u.Username==""{return fmt.Errorf("账号不存在")}
 _,port,e:=managedListen(c.Listen);if e!=nil{return e}
 key,e:=readPrivateArgFile(c.RouteKeyFile);if e!=nil{return e}
 pem,e:=os.ReadFile(c.TLSCert);if e!=nil{return e}
 data:=map[string]any{"address":c.PublicAddress,"port":port,"server-name":c.ServerName,"route-key-hex":key,"username":u.Username,"password":u.Password,"tls-verify-server":true,"tls-ca-pem-content":string(pem)}
 b,e:=json.MarshalIndent(data,"","  ");if e!=nil{return e}
 path:=argValue(args,"--output",u.Username+"-wbd-connection.json")
 if e=writeManagedFile(path,append(b,'\n'),0600);e!=nil{return e};fmt.Println("连接资料已导出:",path);return nil
}
const unitContent=`[Unit]
Description=WBD Next native server
After=network-online.target
Wants=network-online.target

[Service]
Type=notify
ExecStart=/usr/local/bin/wbd-next serve --config /etc/wbd-next/server.json
ExecStopPost=/usr/local/bin/wbd-next recover-owned-network
Restart=on-failure
RestartSec=3
TimeoutStartSec=30
TimeoutStopSec=30
RuntimeDirectory=wbd-next
RuntimeDirectoryPreserve=yes

[Install]
WantedBy=multi-user.target
`
func copyManagedFile(src,dst string,mode os.FileMode)error{
 b,e:=os.ReadFile(src);if e!=nil{return e};return writeManagedFile(dst,b,mode)
}
func installManaged(r *bufio.Reader,args []string)error{
 exe,e:=os.Executable();if e!=nil{return e};dir:=filepath.Dir(exe)
 if dir!=managedOpt{
  if _,e=commandOutput("sh","-c","cd \"$1\" && sha256sum -c SHA256SUMS","wbd-next",dir);e!=nil{return e}
  b,e:=os.ReadFile(filepath.Join(dir,"manifest.json"));if e!=nil{return e}
  var manifest struct{Source string `json:"source_sha"`;Architecture string `json:"architecture"`}
  if e=json.Unmarshal(b,&manifest);e!=nil{return e}
  want:=map[string]string{"amd64":"x86_64","arm64":"aarch64"}[runtime.GOARCH]
  if want==""||manifest.Architecture!=want||len(manifest.Source)!=40{return fmt.Errorf("安装包架构或SOURCE不匹配")}
  if e=os.MkdirAll(managedOpt,0755);e!=nil{return e}
  for _,f:=range []string{"wbd-v4-server","libwbd_engine.so","manifest.json","SHA256SUMS","wbd-next","README.txt"}{mode:=os.FileMode(0644);if f=="wbd-v4-server"||f=="wbd-next"{mode=0755};if e=copyManagedFile(filepath.Join(dir,f),filepath.Join(managedOpt,f),mode);e!=nil{return e}}
 }
 if _,e=os.Stat(managedConfigPath);os.IsNotExist(e){
  if path:=argValue(args,"--config","");path!=""{c,_,x:=loadManagedConfig(path);if x!=nil{return x};if x=saveManagedConfig(managedConfigPath,c);x!=nil{return x}}else if terminalInput(){if e=editManagedConfig(r);e!=nil{return e}}else{return fmt.Errorf("首次安装需要 --config PATH 或终端配置")}
 }else if e!=nil{return e}
 c,_,e:=loadManagedConfig(managedConfigPath);if e!=nil{return e};if e=checkManagedConfig(c);e!=nil{return e}
 if e=writeManagedFile(managedUnit,[]byte(unitContent),0644);e!=nil{return e}
 if e=installManagedJournal();e!=nil{return e}
 if e=copyManagedFile(managedOpt+"/wbd-next","/usr/local/bin/wbd-next",0755);e!=nil{return e}
 if e=systemctl("daemon-reload");e!=nil{return e}
 // A reinstall of an already active namespace must load its owned limits.
 if e=systemctl("try-restart",managedJournalService);e!=nil{return e}
 // Installing updated executable/configuration must activate it, even if
 // an older instance was already running.
 if e=systemctl("enable","wbd-next.service");e!=nil{return e}
 if e=systemctl("restart","wbd-next.service");e!=nil{return e}
 return showManagedStatus(false)
}
func uninstallManaged(r *bufio.Reader,args []string)error{
 if !hasArg(args,"--yes"){v,e:=prompt(r,"完整卸载并删除本程序配置/证书？输入 yes","no");if e!=nil{return e};if v!="yes"{return nil}}
 if e:=systemctl("disable","--now","wbd-next.service");e!=nil{return e}
 if getUnitState()=="active"{return fmt.Errorf("服务尚未停止")}
 if e:=recoverServiceNetwork();e!=nil{return e}
 if e:=uninstallManagedJournal();e!=nil{return e}
 // Stop above waits for the original Rust owners and Go NAT/TUN cleanup.
 for _,p:=range []string{managedUnit,"/usr/local/bin/wbd-next"}{if e:=os.Remove(p);e!=nil&&!os.IsNotExist(e){return e}}
 if e:=systemctl("daemon-reload");e!=nil{return e}
 for _,p:=range []string{managedOpt,"/etc/wbd-next","/run/wbd-next","/var/log/wbd-next",managedState}{if e:=os.RemoveAll(p);e!=nil{return e}}
 fmt.Println("已卸载 WBD Next");return nil
}
func manageCommand(r *bufio.Reader,args []string)error{
 switch args[0]{
 case "help","--help","-h":fmt.Print(managedHelp);return nil
 case "serve":
  opts,e:=parseManagedServeOptions(args[1:]);if errors.Is(e,flag.ErrHelp){return nil};if e!=nil{return e}
  return serveManaged(opts)
 case "install":return installManaged(r,args[1:])
 case "recover-owned-network":
  if len(args)!=1||os.Geteuid()!=0{return fmt.Errorf("仅允许按已安装服务的记录恢复网络")}
  return recoverServiceNetwork()
 case "config":
  if len(args)>1&&args[1]=="check"{c,_,e:=loadManagedConfig(argValue(args,"--config",managedConfigPath));if e!=nil{return e};if e=checkManagedConfig(c);e!=nil{return e};fmt.Println("配置有效");return nil}
  if len(args)>1&&args[1]=="export"{return exportManagedClient(args[2:])}
  if path:=argValue(args,"--file","");path!=""{c,_,e:=loadManagedConfig(path);if e!=nil{return e};return saveManagedConfig(managedConfigPath,c)}
  if !terminalInput(){return fmt.Errorf("config 需要终端或 --file PATH")};return editManagedConfig(r)
 case "status":return showManagedStatus(hasArg(args,"--json"))
 case "clients":return showManagedClients(args[1:])
 case "start","stop","restart":return systemctl(args[0],"wbd-next.service")
 case "enable","disable":return systemctl(args[0],"wbd-next.service")
 case "logs":cmd:=exec.Command("journalctl","--namespace=+"+managedJournalNamespace,"-u","wbd-next.service","-n","80","--no-pager");cmd.Stdout=os.Stdout;cmd.Stderr=os.Stderr;return cmd.Run()
 case "uninstall":return uninstallManaged(r,args[1:])
 default:return fmt.Errorf("未知命令: %s",args[0])
 }
}
func ManageServer(args []string)error{
 r:=bufio.NewReader(os.Stdin)
 if len(args)>0{return manageCommand(r,args)}
 if !terminalInput(){fmt.Print(managedHelp);return nil}
 commands:=map[string]string{"1":"install","2":"config","3":"clients","4":"start","5":"stop","6":"restart","7":"status","8":"uninstall"}
 for{
  _=showManagedStatus(false)
  fmt.Println("1 安装并开机启动   2 修改配置\n3 查看客户端信息   4 启动服务\n5 停止服务         6 重启服务\n7 状态与最近日志   8 完整卸载\n0 退出")
  v,e:=prompt(r,"请选择","0");if errors.Is(e,io.EOF){return nil};if e!=nil{return e};if v=="0"{return nil}
  if cmd,ok:=commands[v];ok{if e=manageCommand(r,[]string{cmd});e!=nil{fmt.Println(e)};if v=="7"{_ = manageCommand(r,[]string{"logs"})}}
 }
}
