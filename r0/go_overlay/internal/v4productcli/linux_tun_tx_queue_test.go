//go:build linux && cgo && wbd_v4_embedded_go
package v4productcli

import ("testing";"fmt";"strings")

import "github.com/lly8666/wobuzhidao/internal/realityfront"

func TestOwnedTunTxQueueReadbackExactAndRollback(t *testing.T){
    good:=[]byte(`[{"ifname":"wbdwl4","ifindex":3,"mtu":1400,"txqlen":2048,"link_type":"none","flags":["UP","POINTOPOINT","NOARP"]}]`)
    if err:=validateOwnedTunTxQueueReadback(good,"wbdwl4",2048);err!=nil{t.Fatal(err)}
    for _,entry:=range []struct{name string;n int;source []byte}{
        {"foreign",2048,good},{"wbdwl4",500,good},{"wbdwl4",2048,[]byte("[]")},
        {"wbdwl4",2048,[]byte("{")},
        {"wbdwl4",2048,[]byte(`[{"ifname":"wbdwl4","ifindex":3,"mtu":1400,"txqlen":2048,"link_type":"none","flags":["UP"]}]`)},
    }{if err:=validateOwnedTunTxQueueReadback(entry.source,entry.name,entry.n);err==nil{t.Fatalf("accepted non-owned queue %v",entry)}}
    base:=[]string{"--raw-interface","lo","--local-ip","127.0.0.2",
        "--peer-ip","127.0.0.1","--local-port","41031","--peer-port","443",
        "--tun-name","wbdwl4","--tun-ipv4","10.66.0.2/24",
        "--server-name","wbd-v4.example.test",
        "--route-key-hex","0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "--username","test","--password","test",
        "--tunnel-id","0102030405060708090a0b0c0d0e0f10"}
    for _,mode:=range []string{"normal","fec-fixed","fec-auto","game2","game4"}{
        args:=append(append([]string{},base...),"--mode",mode)
        c,err:=parse("client",args)
        if err!=nil||c.tunTxQLenPackets!=2048{t.Fatalf("%s default: %v %+v",mode,err,c)}
        rb,err:=parse("client",append(append([]string{},args...),"--tun-txqlen-packets","500"))
        if err!=nil||rb.tunTxQLenPackets!=500{t.Fatalf("%s rollback: %v",mode,err)}
        for _,bad:=range []int{0,1024,4096,8192,-1}{
            _,err:=parse("client",append(append([]string{},args...),"--tun-txqlen-packets",fmt.Sprint(bad)))
            if err==nil{t.Fatalf("%s accepted invalid %d",mode,bad)}
        }
    }
}

func TestNativeLinuxClientQoSFlags(t *testing.T){
    base:=[]string{"--raw-interface","wan0","--local-ip","192.0.2.2",
        "--local-port","41031","--server-name","wbd.example.test",
        "--route-key-hex",strings.Repeat("ab",32),"--username","test","--password","test"}
    client:=append(append([]string{},base...),"--peer-ip","192.0.2.1","--peer-port","443","--auto-ip")
    c,err:=parse("client",client)
    if err!=nil||c.qos!=(realityfront.ClientQoS{})||c.qosEgressFq{t.Fatalf("QoS defaults: %+v %v",c.qos,err)}
    c,err=parse("client",append(client,"--client-priority","high","--packet-scheduler","small-strict"))
    if err!=nil||c.qos!=(realityfront.ClientQoS{Priority:2,Scheduler:1}){t.Fatalf("QoS selectors: %+v %v",c.qos,err)}
    for _,flags:=range [][]string{{"--client-priority","urgent"},{"--packet-scheduler","fifo"},{"--qos-egress-fq"}}{
        if _,err=parse("client",append(append([]string{},client...),flags...));err==nil{t.Fatalf("accepted client %v",flags)}
    }
    server:=append(base,"--tls-cert","certificate","--tls-key","key")
    if c,err=parse("server",append(server,"--qos-egress-fq"));err!=nil||!c.qosEgressFq{t.Fatalf("opt-in server fq: %v",err)}
    if _,err=parse("server",append(append([]string{},server...),"--client-priority","normal"));err==nil{
        t.Fatal("server accepted a client-authenticated priority option")
    }
}

func TestNativeLinuxQoSEgressFqOwnExactRoot(t *testing.T){
    for _,replaceExternally:=range []bool{false,true}{
        var handle string
        var deleted bool
        tc:=func(args ...string)([]byte,error){
            switch{
            case len(args)==8&&strings.Join(args[:6]," ")=="qdisc add dev wan0 root handle"&&args[7]=="fq":
                handle=args[6]
                return nil,nil
            case strings.Join(args," ")=="-j qdisc show dev wan0":
                return []byte(fmt.Sprintf(`[{"kind":"fq","handle":%q,"root":true}]`,handle)),nil
            case len(args)==7&&strings.Join(args[:6]," ")=="qdisc del dev wan0 root handle"&&args[6]==handle:
                deleted=true
                return nil,nil
            default:return nil,fmt.Errorf("unexpected tc: %v",args)
            }
        }
        cleanup,err:=installOwnedQoSEgressFq("wan0",tc)
        if err!=nil||handle==""{t.Fatalf("named root add: %v",err)}
        if replaceExternally{handle="ffff:"}
        if err=cleanup();err!=nil||deleted==replaceExternally{t.Fatalf("owned root deleted=%t, foreign=%t, err=%v",deleted,replaceExternally,err)}
    }
}
