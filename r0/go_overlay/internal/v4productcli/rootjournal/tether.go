package rootjournal

import (
 "encoding/json"
 "errors"
 "fmt"
 "io"
 "net/netip"
 "os"
 "path/filepath"
 "sort"
 "strconv"
 "strings"
 "syscall"
)

const tetherTable="19844"
const tetherMarker="wbd-next-root-tether-v1"
const tetherJournal="tether-journal.json"

type TetherPlan struct {
 Version int
 Slot int `json:",omitempty"`
 // Insertion order only; recovery still owns/deletes the same exact tuples.
 LegacyPriority bool `json:"-"`
 PlatformLayout,PlatformEarlyRPDB bool `json:"-"`
 Tun,Downstream,Subnet,Lease string
 DNSAddress string
 DNSPort int
 ScopedDNSInput bool `json:",omitempty"`
 DirectCIDRs []string `json:",omitempty"`
}
func(p TetherPlan) valid()bool{
 s,e:=netip.ParsePrefix(p.Subnet)
 l,f:=netip.ParsePrefix(p.Lease)
 if p.Slot != 0 {
  if (p.Version<2||p.Version>5) || p.Slot<1 || p.Slot>4 || p.DNSAddress!="" || p.DNSPort!=0&&(p.DNSPort<49152||p.DNSPort>65535) {return false}
 } else if p.Version!=1||p.LegacyPriority {return false}
 if p.ScopedDNSInput&&(p.Slot==0||p.DNSPort==0){return false}
 if p.Slot==0&&(p.DNSPort!=0||p.DNSAddress!=""){
  a,err:=netip.ParseAddr(p.DNSAddress)
  if err!=nil||p.DNSPort<1||p.DNSPort>65535||!a.Is4()||!s.Contains(a)||a==s.Addr(){return false}
 }
 return validDirectCIDRs(p.DirectCIDRs,"")&&nameOK(p.Tun)&&nameOK(p.Downstream)&&p.Tun!=p.Downstream&&
 e==nil&&f==nil&&s.Addr().Is4()&&s.Addr().IsPrivate()&&s==s.Masked()&&s.Bits()>=8&&s.Bits()<=30&&
 l.Addr().Is4()&&l.Bits()==32&&!l.Addr().IsUnspecified()&&!l.Addr().IsMulticast()&&!s.Contains(l.Addr())
}
type tetherCommand struct{ kind string; args []string }
func(p TetherPlan) table()string{if p.Slot==0{return tetherTable};return strconv.Itoa(19850+p.Slot)}
func(p TetherPlan) marker()string{if p.Slot==0{return tetherMarker};return "wbd-next-root-tether-v2-"+strconv.Itoa(p.Slot)}
func(p TetherPlan) pref(i int)string{
 if p.Slot==0{return strconv.Itoa(9580+i)}
 if p.Version==4&&i<2{return strconv.Itoa(20500+p.Slot*4+i)}
 return strconv.Itoa(9530+p.Slot*4+i)
}
func(p TetherPlan) platform()bool{return p.Slot!=0&&p.Version>=4}
func(p TetherPlan) forwardChain()string{return "wbd_share_fw"+strconv.Itoa(p.Slot)}
func(p TetherPlan) natChain()string{return "wbd_share_nat"+strconv.Itoa(p.Slot)}
func(p TetherPlan) ip6Rules() []tetherCommand {
 if p.Slot==0{return nil}
 return []tetherCommand{
  {"rule6",[]string{"pref",p.pref(2),"iif",p.Downstream,"to","2000::/3","type","unreachable"}},
  {"rule6",[]string{"pref",p.pref(3),"iif",p.Downstream,"to","fc00::/7","type","unreachable"}},
 }
}
func(p TetherPlan) commands()[]tetherCommand{
 lease:=strings.TrimSuffix(p.Lease,"/32")
 marker,table:=p.marker(),p.table()
 out:=[]tetherCommand{
  {"route",[]string{"default","dev",p.Tun,"table",table}},
  {"route",[]string{p.Subnet,"dev",p.Downstream,"table",table}},
  {"filter",[]string{"FORWARD","-i",p.Downstream,"-o",p.Tun,"-s",p.Subnet,"-m","conntrack","--ctstate","NEW,ESTABLISHED,RELATED","-m","comment","--comment",marker,"-j","ACCEPT"}},
  {"filter",[]string{"FORWARD","-i",p.Tun,"-o",p.Downstream,"-d",p.Subnet,"-m","conntrack","--ctstate","ESTABLISHED,RELATED","-m","comment","--comment",marker,"-j","ACCEPT"}},
  {"nat",[]string{"POSTROUTING","-s",p.Subnet,"-o",p.Tun,"-m","comment","--comment",marker,"-j","SNAT","--to-source",lease}},
  {"rule",[]string{"pref",p.pref(1),"to",p.Subnet,"iif",p.Tun,"lookup",table}},
  {"rule",[]string{"pref",p.pref(0),"from",p.Subnet,"iif",p.Downstream,"lookup",table}},
 }
 if p.platform(){
  out[2].args[0],out[3].args[0],out[4].args[0]=p.forwardChain(),p.forwardChain(),p.natChain()
  out=append(out,
   tetherCommand{"filter",[]string{"FORWARD","-i",p.Downstream,"-o",p.Tun,"-s",p.Subnet,"-m","comment","--comment",marker,"-j",p.forwardChain()}},
   tetherCommand{"filter",[]string{"FORWARD","-i",p.Tun,"-o",p.Downstream,"-d",p.Subnet,"-m","comment","--comment",marker,"-j",p.forwardChain()}},
   tetherCommand{"nat",[]string{"POSTROUTING","-s",p.Subnet,"-o",p.Tun,"-m","comment","--comment",marker,"-j",p.natChain()}},
  )
 }
 // Reuse the same explicit App bypass list for the shared IPv4
 // downstream, matching the IPv6 carrier's FIB throw semantics.
 // Android's later RPDB/tethering rules retain physical routing.
 subnet:=netip.MustParsePrefix(p.Subnet)
 for _,cidr:=range p.DirectCIDRs{
  direct:=netip.MustParsePrefix(cidr)
  if subnet.Contains(direct.Addr())&&direct.Bits()>=subnet.Bits(){continue}
  out=append(out,tetherCommand{"route",[]string{"throw",cidr,"table",table}})
 }
 if p.Slot!=0{
  out=append(out,p.ip6Rules()...)
  if p.Version>=3 {
   // Only forwarded IPv6 is refused. Locally intercepted DNS, router
   // advertisements, neighbour discovery and the outer carrier stay local.
   for _,dir:=range []string{"-i","-o"} {
    out=append(out,tetherCommand{"filter6",[]string{"FORWARD",dir,p.Downstream,
      "-m","comment","--comment",marker,"-j","REJECT","--reject-with","icmp6-adm-prohibited"}})
   }
  }
  if p.DNSPort!=0{
   for _,proto:=range []string{"tcp","udp"}{
    out=append(out,tetherCommand{"proxy4",SystemDNSProxyRow(false,p.Downstream,p.Subnet,marker,proto,uint16(p.DNSPort),true)})
    out=append(out,tetherCommand{"proxy6",SystemDNSProxyRow(true,p.Downstream,"",marker,proto,uint16(p.DNSPort),true)})
   }
  }
 }else if p.DNSPort!=0{
  port:=strconv.Itoa(p.DNSPort)
  for _,proto:=range []string{"udp","tcp"}{
   // Explicit destination rather than REDIRECT's interface-first address
   // heuristic. Conntrack performs the original DNS destination inverse.
   out=append(out,tetherCommand{"filter",[]string{"INPUT","-i",p.Downstream,"-s",p.Subnet,
    "-d",p.DNSAddress+"/32","-p",proto,"-m",proto,"--dport",port,
    "-m","conntrack","--ctstate","DNAT","-m","comment","--comment",marker,"-j","ACCEPT"}})
   out=append(out,tetherCommand{"nat",[]string{"PREROUTING","-i",p.Downstream,"-s",p.Subnet,
    "-p",proto,"-m",proto,"--dport","53","-m","comment","--comment",marker,
    "-j","DNAT","--to-destination",p.DNSAddress+":"+port}})
  }
 }
 return out
}
type TetherFirewallBatch func(table string, commands [][]string) error
type TetherOwner struct{ip,fw Runner;batch DirectBatch;fwBatch TetherFirewallBatch;path string;lock *os.File;plan TetherPlan}
func tetherFWKey(words []string)string{
 if len(words)<1||len(words)%2!=1{return ""}
 parts:=[]string{}
 for i:=1;i<len(words);i+=2{
  v:=strings.Trim(words[i+1],"\"")
  if words[i]=="-d"||words[i]=="-s"{if ip,e:=netip.ParseAddr(v);e==nil&&ip.Is4(){v+="/32"}}
  if words[i]=="--ctstate"{a:=strings.Split(v,",");sort.Strings(a);v=strings.Join(a,",")}
  parts=append(parts,words[i]+" "+v)
 }
 sort.Strings(parts)
 return words[0]+" "+strings.Join(parts,"|")
}
// Read only our reserved FIB and marked firewall entries. Refuse unrelated
// occupants; never flush Android's tether chains or any shared route table.
func(s *TetherOwner) state(p TetherPlan)([]bool,error){
 cmds:=p.commands();seen:=make([]bool,len(cmds));table,marker:=p.table(),p.marker()
 routeIndexes:=make(map[string]int)
 for i,c:=range cmds{
  if c.kind!="route"{continue}
  a:=append([]string(nil),c.args...)
  if len(a)==4&&a[0]=="throw"{a[1]=tetherIP(a[1])}
  routeIndexes[strings.Join(a," ")]=i
 }
 routes,e:=s.ip("-4","route","show","table","all");if e!=nil{return nil,e}
 for _,line:=range strings.Split(routes,"\n"){
  w:=strings.Fields(line);owned:=false
  for i:=0;i+1<len(w);i++{if w[i]=="table"&&w[i+1]==table{owned=true}}
  if !owned{continue}
  match:=-1
  n:=5
  if len(w)>0&&w[0]=="throw"{n=4}
  if len(w)>=n{
   a:=append([]string(nil),w[:n]...)
   if n==4{a[1]=tetherIP(a[1])}
   if i,ok:=routeIndexes[strings.Join(a," ")];ok{
    good:=true
    for k:=n;k<len(w);k+=2{
     if k+1>=len(w)||!((w[k]=="scope"&&w[k+1]=="link")||(w[k]=="proto"&&w[k+1]=="boot")){good=false;break}
    }
    if good{match=i}
   }
  }
  if match<0||seen[match]{return nil,fmt.Errorf("foreign tether route")}
  seen[match]=true
 }
 rules,e:=s.ip("-4","rule","show");if e!=nil{return nil,e}
 for _,line:=range strings.Split(rules,"\n"){
  w:=strings.Fields(line);if len(w)==0{continue}
  owned:=w[0]==p.pref(0)+":"||w[0]==p.pref(1)+":"
  for i:=0;i+1<len(w);i++{if (w[i]=="lookup"||w[i]=="table")&&w[i+1]==table{owned=true}}
  if !owned{continue}
  match:=-1
  for i:=5;i<7;i++{
   a:=cmds[i].args
   expected:=append([]string{a[1]+":"},a[2:]...)
   if i==5{expected=append([]string{a[1]+":","from","all"},a[2:]...)}
   clean:=strings.ReplaceAll(strings.Join(w," ")," [detached]","")
   if clean==strings.Join(expected," "){match=i}
  }
  if match<0||seen[match]{return nil,fmt.Errorf("foreign tether policy rule")}
  seen[match]=true
 }
 if p.Slot!=0{
  rules6,e:=s.ip("-6","rule","show");if e!=nil{return nil,e}
  for _,line:=range strings.Split(rules6,"\n"){
   w:=strings.Fields(line);if len(w)==0||w[0]!=p.pref(2)+":"&&w[0]!=p.pref(3)+":"{continue}
   fields:=strings.Fields(strings.ReplaceAll(line," [detached]",""))
   match:=-1
   for i,c:=range cmds{
    if c.kind!="rule6"||fields[0]!=c.args[1]+":"{continue}
    a:=make(map[string]string)
    for j:=1;j<len(fields);j++{
     if fields[j]=="unreachable"{a["action"]="unreachable";continue}
     if j+1>=len(fields)||a[fields[j]]!=""{a["bad"]="bad";break}
     a[fields[j]]=fields[j+1];j++
    }
    if len(a)==4&&a["action"]=="unreachable"&&a["from"]=="all"&&a["iif"]==p.Downstream&&a["to"]==c.args[5]{match=i}
   }
   if match<0||seen[match]{return nil,fmt.Errorf("foreign tether IPv6 rule")}
   seen[match]=true
  }
 }
 type chainSpec struct{kind,table,chain string;v6 bool}
 chains:=[]chainSpec{{"filter","filter","FORWARD",false},{"nat","nat","POSTROUTING",false},
     {"filter","filter","INPUT",false},{"nat","nat","PREROUTING",false}}
 if p.platform(){
  for _,pair:=range []chainSpec{{"filter","filter",p.forwardChain(),false},{"nat","nat",p.natChain(),false}}{
   present,e:=s.platformChainPresent(pair.table,pair.chain)
   if e!=nil{return nil,e}
   if present{chains=append(chains,pair)}
  }
 }
  if p.Version>=3 {chains=append(chains,chainSpec{"filter6","filter","FORWARD",true})}
 if p.Slot!=0&&p.DNSPort!=0 {chains=append(chains,chainSpec{"proxy4","mangle","PREROUTING",false},
     chainSpec{"proxy6","mangle","PREROUTING",true})}
 for _,pair:=range chains{
  kind,chain:=pair.kind,pair.chain
  args:=[]string{}
  if pair.v6{args=append(args,DNS6Tool)}
  out,e:=s.fw(append(args,"-w","2","-t",pair.table,"-S",chain)...);if e!=nil{return nil,e}
  for _,line:=range strings.Split(out,"\n"){
   if !strings.Contains(line,marker){
    if p.platform()&&(pair.chain==p.forwardChain()||pair.chain==p.natChain())&&strings.HasPrefix(strings.TrimSpace(line),"-A "){
     return nil,fmt.Errorf("foreign rule within owned Android sharing chain")
    }
    continue
   }
   w:=strings.Fields(line);if len(w)<2||w[0]!="-A"{return nil,fmt.Errorf("invalid tether firewall readback")}
   key:=tetherFWKey(w[1:]);match:=-1
   for i,c:=range cmds{if c.kind==kind&&c.args[0]==chain&&key==tetherFWKey(c.args){match=i}}
   if match<0||seen[match]{return nil,fmt.Errorf("foreign tether firewall entry")}
   seen[match]=true
  }
 }
 return seen,nil
}
func(s *TetherOwner) platformChainPresent(table,chain string)(bool,error){
 text,e:=s.fw("-w","2","-t",table,"-S")
 if e!=nil{return false,e}
 for _,l:=range strings.Split(text,"\n"){
  if strings.Join(strings.Fields(l)," ")=="-N "+chain{return true,nil}
 }
 return false,nil
}
func(s *TetherOwner) installPlatformTable(p TetherPlan,kind string)error{
 if s.fwBatch==nil{return fmt.Errorf("Android sharing requires a firewall batch")}
 chain:=p.forwardChain();if kind=="nat"{chain=p.natChain()}
 rows:=[][]string{{"-N",chain}}
 for _,c:=range p.commands(){
  if c.kind!=kind{continue}
  if c.args[0]==chain{rows=append(rows,append([]string{"-A"},c.args...))
  }else{rows=append(rows,append([]string{"-I",c.args[0],"1"},c.args[1:]...))}
 }
 return s.fwBatch(kind,rows)
}
func(s *TetherOwner) change(c tetherCommand,add bool)error{
 if c.kind=="rule"||c.kind=="route"||c.kind=="rule6"{
  op,fam,k:="del","-4",c.kind
  if add{op="add"}
  if c.kind=="rule6"{fam="-6";k="rule"}
  _,e:=s.ip(append([]string{fam,k,op},c.args...)...);return e
 }
 table:=c.kind
 a:=[]string{}
 if c.kind=="proxy4"||c.kind=="proxy6"{table="mangle"}
 if c.kind=="filter6" {table="filter"}
 if c.kind=="proxy6"||c.kind=="filter6"{a=append(a,DNS6Tool)}
 a=append(a,"-w","2","-t",table)
 if !add{_,e:=s.fw(append(append(a,"-D"),c.args...)...);return e}
 if table=="mangle"||c.kind=="filter6"{_,e:=s.fw(append(append(a,"-I"),c.args...)...);return e}
 // Explicit legacy selection: restore the old branch's precedence for
 // only the two downstream/TUN IPv4 pairs and their exact leased SNAT.
 // Ordinary automatic sharing still honors the standard Android order.
 if s.plan.LegacyPriority&&((c.kind=="filter"&&c.args[0]=="FORWARD")||(c.kind=="nat"&&c.args[0]=="POSTROUTING")){
  x:=append(a,"-I",c.args[0],"1")
  _,e:=s.fw(append(x,c.args[1:]...)...)
  return e
 }
 if c.kind=="filter"&&c.args[0]=="FORWARD" {
  // Leave Android's firewall/bandwidth chains in place; our verified
  // scoped pair goes immediately before the tether-only terminal DROP.
  out,e:=s.fw("-w","2","-t","filter","-S","FORWARD")
  if e!=nil{return e}
  i:=0
  for _,l:=range strings.Split(out,"\n"){
   w:=strings.Fields(l)
   if len(w)<4||w[0]!="-A"||w[1]!="FORWARD"{continue};i++
   if len(w)==4&&w[2]=="-j"&&w[3]=="tetherctrl_FORWARD"{
    args:=append(a,"-I","FORWARD",strconv.Itoa(i))
    _,e=s.fw(append(args,c.args[1:]...)...);return e
   }
  }
 }
 _,e:=s.fw(append(append(a,"-A"),c.args...)...);return e
}
// Install the complete cold FIB in a single ip -batch before publishing
// forwarding rules. Stop removes the forwarding rules before the FIB.
func(s *TetherOwner) changeRoutes(cmds []tetherCommand,seen []bool,add bool)error{
 rows:=make([][]string,0)
 action:="del";if add{action="add"}
 for i,c:=range cmds{
  if c.kind!="route"||(seen!=nil&&!seen[i]){continue}
  rows=append(rows,append([]string{"-4","route",action},c.args...))
 }
 if len(rows)==0{return nil}
 if s.batch!=nil{return s.batch(rows)}
 for _,row:=range rows{if _,e:=s.ip(row...);e!=nil{return e}}
 return nil
}
func readTether(path string)(TetherPlan,bool,error){
 var p TetherPlan
 f,e:=openNoFollow(path,syscall.O_RDONLY,0);if errors.Is(e,syscall.ENOENT){return p,false,nil}
 if e!=nil{return p,false,e};defer f.Close()
 st,e:=f.Stat();if e!=nil{return p,false,e}
 owner,ok:=st.Sys().(*syscall.Stat_t)
 if !ok||owner.Uid!=uint32(os.Geteuid())||!st.Mode().IsRegular()||st.Mode().Perm()!=0600||st.Size()>maxRouteJournalBytes{return p,false,fmt.Errorf("invalid tether journal")}
 d:=json.NewDecoder(io.LimitReader(f,maxRouteJournalBytes+1));d.DisallowUnknownFields()
 if d.Decode(&p)!=nil||!p.valid()||d.Decode(&struct{}{})!=io.EOF{return p,false,fmt.Errorf("invalid tether record")}
 return p,true,nil
}
func writeTether(path string,p TetherPlan)error{
 b,e:=json.Marshal(p);if e!=nil{return e}
 f,e:=openNoFollow(path,syscall.O_WRONLY|syscall.O_CREAT|syscall.O_EXCL,0600);if e!=nil{return e}
 n,e:=f.Write(b);if e==nil&&n!=len(b){e=io.ErrShortWrite};if e==nil{e=f.Sync()}
 if e=errors.Join(e,f.Close());e!=nil{return e};return parentSync(path)
}
func(s *TetherOwner) remove(p TetherPlan)error{
 seen,e:=s.state(p);if e!=nil{return e}
 cmds:=p.commands()
 for _,kind:=range []string{"rule","rule6","proxy4","proxy6","nat","filter","filter6"}{
  for i:=len(cmds)-1;i>=0;i--{if seen[i]&&cmds[i].kind==kind{if e=s.change(cmds[i],false);e!=nil{return e}}}
 }
 if p.platform(){
  for _,q:=range [][2]string{{"filter",p.forwardChain()},{"nat",p.natChain()}}{
   has,e:=s.platformChainPresent(q[0],q[1]);if e!=nil{return e}
   if has{
    o,e:=s.fw("-w","2","-t",q[0],"-S",q[1]);if e!=nil{return e}
    for _,l:=range strings.Split(o,"\n"){if strings.HasPrefix(strings.TrimSpace(l),"-A "){return fmt.Errorf("Android sharing chain is not empty")}}
    if _,e=s.fw("-w","2","-t",q[0],"-X",q[1]);e!=nil{return e}
    if remains,e:=s.platformChainPresent(q[0],q[1]);e!=nil||remains{return errors.Join(e,fmt.Errorf("Android sharing chain removal not verified"))}
   }
  }
 }
 if e=changeTetherScopedDNSInput(p,false);e!=nil{return e}
 if e=s.changeRoutes(cmds,seen,false);e!=nil{return e}
 seen,e=s.state(p);if e!=nil{return e}
 for _,v:=range seen{if v{return fmt.Errorf("tether Stop readback incomplete")}}
 if e=os.Remove(s.path);e!=nil{return e};return parentSync(s.path)
}
func RecoverTether(ip,fw Runner,path string,batches ...DirectBatch)error{
 l,e:=tetherOwnerLock(path,tetherJournal,"tether-owner.lock");if e!=nil{return e};defer l.Close()
 p,found,e:=readTether(path);if e!=nil||!found{return e}
 return (&TetherOwner{ip:ip,fw:fw,path:path,batch:optionalDirectBatch(batches)}).remove(p)
}
func NewTether(ip,fw Runner,path string,p TetherPlan,batches ...DirectBatch)(*TetherOwner,error){
 return newTether(ip,fw,nil,path,p,optionalDirectBatch(batches))
}
func NewAndroidTetherPlatform(ip,fw Runner,batch TetherFirewallBatch,path string,p TetherPlan,routes DirectBatch)(*TetherOwner,error){
 p.PlatformLayout=true
 if p.Slot==0||batch==nil{return nil,fmt.Errorf("invalid Android sharing chain plan")}
 return newTether(ip,fw,batch,path,p,routes)
}
func newTether(ip,fw Runner,fwBatch TetherFirewallBatch,path string,p TetherPlan,batch DirectBatch)(*TetherOwner,error){
 p.Version=1
 if p.Slot!=0{
  p.Version=3
  if p.PlatformLayout {
   p.Version=4
   if p.PlatformEarlyRPDB{p.Version=5}
  }
 }
 if ip==nil||fw==nil||!p.valid(){return nil,fmt.Errorf("invalid tether scope")}
 l,e:=tetherOwnerLock(path,tetherJournal,"tether-owner.lock");if e!=nil{return nil,e}
 s:=&TetherOwner{ip:ip,fw:fw,path:path,lock:l,plan:p,batch:batch,fwBatch:fwBatch}
 fail:=func(e error)(*TetherOwner,error){l.Close();return nil,e}
 old,found,e:=readTether(path);if e!=nil{return fail(e)}
 if found{if e=s.remove(old);e!=nil{return fail(e)}}
 seen,e:=s.state(p);if e!=nil{return fail(e)}
 for _,v:=range seen{if v{return fail(fmt.Errorf("tether kernel state without journal"))}}
 if found,e:=tetherScopedDNSInputState(p);e!=nil||len(found)!=0{return fail(errors.Join(e,fmt.Errorf("tether DNS input without journal")))}
 if p.platform(){
  for _,q:=range [][2]string{{"filter",p.forwardChain()},{"nat",p.natChain()}}{
   if has,e:=s.platformChainPresent(q[0],q[1]);e!=nil||has{return fail(errors.Join(e,fmt.Errorf("Android sharing chain exists without ownership")))}
  }
 }
 if e=writeTether(path,p);e!=nil{return fail(e)}
 cmds:=p.commands()
 if e=s.changeRoutes(cmds,nil,true);e!=nil{return fail(errors.Join(e,s.remove(p)))}
 if e=changeTetherScopedDNSInput(p,true);e!=nil{return fail(errors.Join(e,s.remove(p)))}
 for _,kind:=range []string{"filter6","filter","nat","proxy4","proxy6","rule6","rule"}{
  if p.platform()&&(kind=="filter"||kind=="nat"){
   if e=s.installPlatformTable(p,kind);e!=nil{return fail(errors.Join(e,s.remove(p)))}
   continue
  }
  for _,c:=range cmds{if c.kind==kind{if e=s.change(c,true);e!=nil{return fail(errors.Join(e,s.remove(p)))}}}
 }
 seen,e=s.state(p);if e!=nil{return fail(errors.Join(e,s.remove(p)))}
 for _,v:=range seen{if !v{return fail(errors.Join(fmt.Errorf("tether readback incomplete"),s.remove(p)))}}
 return s,nil
}
func(s *TetherOwner) Stop()error{
 if s.lock==nil{return nil}
 e:=s.remove(s.plan);e=errors.Join(e,s.lock.Close());s.lock=nil;return e
}


func tetherIP(s string)string{
 if p,e:=netip.ParsePrefix(s);e==nil{return p.String()}
 if a,e:=netip.ParseAddr(s);e==nil{return netip.PrefixFrom(a,a.BitLen()).String()}
 return s
}

func tetherOwnerLock(path,journalName,lockName string)(*os.File,error){
 if filepath.Base(path)!=journalName{return nil,fmt.Errorf("invalid scoped journal path")}
 if e:=ownedDirectory(filepath.Join(filepath.Dir(path),"route-journal.json"));e!=nil{return nil,e}
 f,e:=openNoFollow(filepath.Join(filepath.Dir(path),lockName),
  syscall.O_RDWR|syscall.O_CREAT,0600)
 if e!=nil{return nil,e}
 st,e:=f.Stat()
 if e!=nil{f.Close();return nil,e}
 owner,ok:=st.Sys().(*syscall.Stat_t)
 if !ok||owner.Uid!=uint32(os.Geteuid())||!st.Mode().IsRegular()||st.Mode().Perm()!=0600{
  f.Close();return nil,fmt.Errorf("foreign tether owner lock")
 }
 if e=syscall.Flock(int(f.Fd()),syscall.LOCK_EX|syscall.LOCK_NB);e!=nil{f.Close();return nil,e}
 return f,nil
}
