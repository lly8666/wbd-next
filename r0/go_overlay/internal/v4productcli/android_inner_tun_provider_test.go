//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
 "context"
 "errors"
 "net/netip"
 "os"
 "testing"
)

type innerFakePlatform struct {
 file *os.File
 opens,closes int
 after func()
}
func(s *innerFakePlatform)Establish(_ context.Context,lease netip.Prefix,mtu int)(*os.File,error){
 s.opens++
 if lease.String()!="10.66.93.1/32"||mtu!=1234{return nil,errors.New("unexpected test-only budget")}
 f,e:=os.CreateTemp("","wbd-inner-tun-test");s.file=f
 if e==nil{_ = os.Remove(f.Name())}
 if s.after!=nil{s.after()}
 return f,e
}
func(s *innerFakePlatform)Readback(context.Context,string)(netip.Prefix,int,error){return netip.MustParsePrefix("10.66.93.1/32"),1234,nil}
func(s *innerFakePlatform)Close()error{
 s.closes++
 if s.file!=nil{if _,err:=s.file.Stat();err==nil{return errors.New("Go descriptor not closed before Java owner")}}
 return nil
}
func innerFixture(s *innerFakePlatform)*AndroidInnerTunProvider{
 return &AndroidInnerTunProvider{platform:s,budget:func(_ netip.Prefix,m,c,d uint16)(int,error){
  if m!=1400||c!=1300||d!=1280{return 0,errors.New("wrong callback parameters")}
  return 1234,nil // fixture only, original product computes actual budget in production constructor.
 },inspect:func(context.Context,*os.File,netip.Prefix,int)(string,error){return "tun-fixture",nil}}
}
func TestAndroidInnerTunProviderOwnership(t *testing.T){
 s:=&innerFakePlatform{};p:=innerFixture(s)
 f,name,err:=p.AcquireAuthenticatedTun(context.Background(),"10.66.93.1/32",1400,1300,1280)
 if err!=nil||name!="tun-fixture"||f!=s.file||s.opens!=1||s.closes!=0{t.Fatalf("%v %q %v",f,name,err)}
 if _,_,err=p.AcquireAuthenticatedTun(context.Background(),"10.66.93.1/32",1400,1300,1280);err==nil{t.Fatal("double acquire")}
 if err=p.Close();err!=nil{t.Fatal(err)}
 if _,err=f.Stat();err==nil{t.Fatal("Go file survived stop")}
 if s.closes!=1{t.Fatal(s.closes)}
}
func TestAndroidInnerTunProviderCancelAndReadbackFailure(t *testing.T){
 for _,mode:=range []string{"before","after","readback","bad-lease","budget"}{
  t.Run(mode,func(t *testing.T){
   s:=&innerFakePlatform{};p:=innerFixture(s)
   ctx,cancel:=context.WithCancel(context.Background());defer cancel()
   lease:="10.66.93.1/32"
   switch mode{
   case "before":cancel()
   case "after":s.after=cancel
   case "readback":p.inspect=func(context.Context,*os.File,netip.Prefix,int)(string,error){return "",errors.New("readback mismatch")}
   case "bad-lease":lease="10.66.93.1/24"
   case "budget":p.budget=func(netip.Prefix,uint16,uint16,uint16)(int,error){return 0,errors.New("budget rejected")}
   }
   f,name,err:=p.AcquireAuthenticatedTun(ctx,lease,1400,1300,1280)
   if err==nil||f!=nil||name!=""{t.Fatal("accepted invalid acquisition")}
   if s.closes!=1{t.Fatal(s.closes)}
   if mode=="after"||mode=="readback"{if s.opens!=1{t.Fatal(s.opens)}}else if s.opens!=0{t.Fatal(s.opens)}
   if s.file!=nil{if _,e:=s.file.Stat();e==nil{t.Fatal("leak")}}
  })
 }
}
func TestAndroidInnerTunExactPlatformReadback(t *testing.T){
 s:=&innerFakePlatform{}
 f,e:=s.Establish(context.Background(),netip.MustParsePrefix("10.66.93.1/32"),1234);if e!=nil{t.Fatal(e)};defer f.Close()
 kernelName:=func(*os.File)(string,error){return "tun0",nil}
 for _,test:=range []struct{lease string;mtu int;ok bool}{{"10.66.93.1/32",1234,true},{"10.66.93.2/32",1234,false},{"10.66.93.1/32",1235,false}}{
  name,err:=verifyAndroidInnerTunReadback(context.Background(),s,f,netip.MustParsePrefix(test.lease),test.mtu,kernelName)
  if (err==nil)!=test.ok||(test.ok&&name!="tun0"){t.Fatalf("%v %s",err,name)}
 }
}
