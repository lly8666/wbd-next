//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import ("testing";"path/filepath")

func TestPublicOuterDataRepairDefaultsOnAcrossAllModes(t *testing.T) {
    base:=[]string{
        "--raw-interface","lo","--local-ip","127.0.0.2",
        "--peer-ip","127.0.0.1","--local-port","41031","--peer-port","443",
        "--tun-name","wbntun0","--auto-ip","--installation-id-file",filepath.Join(t.TempDir(),"installation"),
        "--server-name","wbd-v4.example.test",
        "--route-key-hex","0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
        "--username","test","--password","test",
    }
    for _,test:=range []struct{ mode, gameFec string }{
        {"normal","off"},{"fec-fixed","off"},{"fec-auto","off"},
        {"game2","off"},{"game2","fixed6"},{"game4","off"},{"game4","fixed6"},
    } {
        t.Run(test.mode+"_"+test.gameFec,func(t *testing.T){
            args:=append(append([]string{},base...),"--mode",test.mode)
            if test.gameFec!="off"{args=append(args,"--game-fec",test.gameFec)}
            cfg,err:=parse("client",args)
            if err!=nil{t.Fatalf("parse default: %v",err)}
            if cfg.disableOuterRepair{t.Fatal("outer DATA repair must default ON")}
            if !cfg.dualRustTCP||cfg.tunFqMaxrateMbps!=0||cfg.outerMTU!=1460{t.Fatal("H2586 native profile and original MTU must be default")}
            old,e:=parse("client",append(append([]string{},args...),"--dual-rust-tcp=false"))
            if e!=nil||old.dualRustTCP!=(cfg.gameLanes!=0){t.Fatal("only explicit non-Game comparison may select old TCP")}
            disabled,err:=parse("client",append(append([]string{},args...),"--outer-repair","off"))
            if err!=nil{t.Fatalf("parse manual OFF rollback: %v",err)}
            if !disabled.disableOuterRepair{t.Fatal("explicit outer-repair off must stay off")}
        })
    }
}
