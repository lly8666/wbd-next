package dnsnative

import (
    "bytes"
    "context"
    "encoding/binary"
    "fmt"
    "io"
    "net"
    "os"
    "os/exec"
    "strconv"
    "strings"
    "testing"
    "time"
)

// Never changes a host namespace: the Actions test invokes it under unshare.
func TestSystemHighPortWithPlatformDNS(t *testing.T) {
    ns:=os.Getenv("WBD_DNS_TEST_OUTSIDE_NS")
    now,e:=os.Readlink("/proc/self/ns/net")
    if ns=="" {t.Skip("requires a disposable Linux network namespace")}
    if e!=nil || now==ns || os.Geteuid()!=0 {t.Fatal("not an isolated root namespace")}
    cmd:=func(a ...string){t.Helper();if out,err:=exec.Command(a[0],a[1:]...).CombinedOutput();err!=nil {t.Fatalf("%v: %v %s",a,err,out)}}
    cmd("ip","link","set","lo","up")
    // Load neither ip6tables nat nor any App DNS fallback.
    calls:=make(chan call,32)
    physical:=mockUpstream(t,func(_ string,p []byte) []byte{return answerWire(p,12)})
    tunnel:=mockUpstream(t,func(_ string,p []byte) []byte{return answerWire(p,24)})
    resolver,e:=New(Config{IPv4Only:true,Policy:PolicyCNSplit,Physical:physical,Tunnel:tunnel,
        Match:func(name string)bool{return strings.HasSuffix(name,".cn")},Dial:dialObserved(calls)})
    if e!=nil{t.Fatal(e)}
    for _,dnsFirst:=range []bool{true,false} {
        t.Run(fmt.Sprint("platform_dns_first_",dnsFirst),func(t *testing.T){
            const port=55391
            var native []io.Closer
            addNative:=func(){
                for _,f:=range []string{"4","6"} {
                    host:="0.0.0.0:53"
                    if f=="6"{host="[::]:53"}
                    tcp,e:=net.Listen("tcp"+f,host);if e!=nil{t.Fatal(e)}
                    native=append(native,tcp)
                    udp,e:=net.ListenPacket("udp"+f,host);if e!=nil{t.Fatal(e)}
                    native=append(native,udp)
                }
            }
            defer func(){for _,r:=range native{_ =r.Close()}}()
            if dnsFirst {addNative()}
            v4,e:=StartSystem(context.Background(),41,resolver,false,0,"lo",port)
            if e!=nil{t.Fatal(e)}
            defer v4.Close()
            v6,e:=StartSystem(context.Background(),41,resolver,true,0x8000000,"lo",port)
            if e!=nil{t.Fatal(e)}
            defer v6.Close()
            if !dnsFirst {addNative()}
            var reverse [][]string
            for _,f:=range []string{"4","6"} {
                opt,tool,ip:="-"+f,"iptables","127.0.0.1"
                if f=="6"{tool,ip="ip6tables","::1"}
                route:=[]string{"ip",opt,"route","add","local","default","dev","lo","src",ip,"table","19847"}
                cmd(route...);r:=append([]string(nil),route...);r[3]="del";reverse=append(reverse,r)
                if f=="6"{
                    a:=[]string{"ip","-6","rule","add","pref","8392","fwmark","0x8000000/0x8000000","lookup","19847"}
                    cmd(a...);a[3]="del";reverse=append(reverse,a)
                }
                for i,p:=range []string{"udp","tcp"} {
                    a:=[]string{"ip",opt,"rule","add","pref",strconv.Itoa(8394+i),"iif","lo","ipproto",p,
                        "dport","53","lookup","19847"}
                    cmd(a...);a[3]="del";reverse=append(reverse,a)
                    a=[]string{tool,"-w","2","-t","mangle","-I","PREROUTING","-i","lo","-p",p,"-m",p,
                        "--dport","53","-j","TPROXY","--on-ip",ip,"--on-port",strconv.Itoa(port),"--tproxy-mark","0x0/0x0"}
                    cmd(a...);a[5]="-D";reverse=append(reverse,a)
                }
            }
            defer func(){for i:=len(reverse)-1;i>=0;i--{cmd(reverse[i]...)}}()
            for _,f:=range []string{"4","6"}{
                endpoint:="192.0.2.53:53"
                if f=="6"{endpoint="[2001:db8::53]:53"}
                for _,p:=range []string{"tcp","udp"} {
                    test:=func(q []byte,want []byte) {
                        t.Helper()
                        c,e:=net.DialTimeout(p+f,endpoint,2*time.Second)
                        if e!=nil{t.Fatal(e)}
                        defer c.Close()
                        _=c.SetDeadline(time.Now().Add(3*time.Second))
                        if p=="tcp" {e=writeFrame(c,q)} else {_,e=c.Write(q)}
                        if e!=nil{t.Fatal(e)}
                        var a []byte
                        if p=="tcp"{a,e=readFrame(c,MaxReply)} else {b:=make([]byte,4096);var n int;n,e=c.Read(b);a=b[:n]}
                        if e!=nil||!bytes.Equal(a,want){t.Fatalf("%s IPv%s exact DNS wire mismatch: %x != %x: %v",p,f,a,want,e)}
                    }
                    for i,dom:=range []string{"wbd-control.cn","wbd-control.test"} {
                        q:=questionWire(fmt.Sprintf("%v-%s-%s.%s",dnsFirst,f,p,dom),byte(i+1));tag,path,uplink:=byte(12),Physical,physical
                        if i==1{tag,path,uplink=24,Tunnel,tunnel}
                        test(q,answerWire(q,tag));expectCall(t,calls,call{path,p,uplink.String()})
                    }
                    q:=questionWire("noleak.wbd.test",23)
                    binary.BigEndian.PutUint16(q[len(q)-4:],28)
                    pq,e:=parseQuery(q);if e!=nil{t.Fatal(e)}
                    test(q,ipv4OnlyAnswer(q,pq))
                    select {case c:=<-calls:t.Fatalf("AAAA unexpectedly used upstream %v",c);default:}
                }
            }
            t.Log("WBD_SYSTEM_DNS_HIGHPORT_V4_V6_UDP_TCP_NO_IPV6_UPSTREAM")
        })
    }
}
