//go:build linux && cgo && wbd_v4_embedded_go && wbd_virtual_lan_m4_experiment

package faketcp
import("context";"os";"strconv";"testing";"time";"errors";"golang.org/x/sys/unix")
func TestH3448ActualGoSameEngine(t *testing.T){
 fd,e:=strconv.Atoi(os.Getenv("H3448_REGISTRY_FD"));if e!=nil{t.Skip("actual fixture FD unavailable")}
 cancelMode:=os.Getenv("H3448_REGISTRY_MODE")=="cancel"
 ctx,cancel:=context.WithCancel(context.Background());defer cancel()
 if cancelMode{time.AfterFunc(100*time.Millisecond,cancel)}
 start:=time.Now();ep,e:=OpenVirtualColdEndpoint(ctx,fd,"h3448tap",1460,[6]byte{2,0x34,0x48,0,0,2},[4]byte{0x34,0x48,0,2})
 if cancelMode{
  if ep!=nil||e==nil||time.Since(start)>2*time.Second{t.Fatalf("actual canceled setup failed %v %v",ep,e)}
  if _,e=unix.FcntlInt(uintptr(fd),unix.F_GETFD,0);e!=unix.EBADF{t.Fatal("FD not closed")}
  t.Log("H3448_GO_CANCEL actual same-DSO setup cancel/join and FD close");return
 }
 if e!=nil{t.Fatal(e)};defer ep.Close()
 i:=ep.Info();if i.Gateway!=[4]byte{192,0,2,1}||i.HostMTU!=1460{t.Fatal(i)}
 if e=SetPublicV4AdvertisedMSS(1420);e!=nil{t.Fatal(e)}
 a,e:=NewClientAssociation(ClientFlow{LocalIP:i.Guest,PeerIP:i.Gateway,LocalPort:41448,PeerPort:443},100,time.Second,func(s Segment)error{_,e:=ep.WriteSegment(s);return e});if e!=nil{t.Fatal(e)};defer a.Close()
 g,e:=NewVirtualColdGate(ep,a);if e!=nil{t.Fatal(e)}
 if _,_,e=ep.ReadSegment();!errors.Is(e,ErrVirtualReaderClaimed){t.Fatal("second reader not rejected")}
 result:=make(chan error,1);go func(){result<-g.Run(ctx,func(Segment,[]byte)error{return nil})}()
 time.Sleep(25*time.Millisecond)
 if e=g.QuiesceRX();e!=nil{t.Fatal(e)}
 if e=<-result;e!=nil{t.Fatal(e)}
 if e=ep.Close();e!=nil{t.Fatal(e)}
 if _,e=unix.FcntlInt(uintptr(fd),unix.F_GETFD,0);e!=unix.EBADF{t.Fatal("FD not closed")}
 t.Logf("H3448_GO_ACTUAL same_DSO=true guest=%v gateway=%v exclusive_reader=true joined=true fd_closed=true",i.Guest,i.Gateway)
}
