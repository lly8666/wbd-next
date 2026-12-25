//go:build windows && wbd_v4_embedded_go
package main

import (
 "testing"
 "github.com/lly8666/wobuzhidao/internal/faketcp"
)

func TestM0WindowsAuthenticatedMTULimits(t *testing.T){
 cold:=m0RustColdBudgetOutput{EffectiveOuterIPMTU:1460,AdvertisedSynMSS:1420}
 mk:=func(m uint16) faketcp.PeerTCPProfile{return faketcp.PeerTCPProfile{MSS:m,AdvertisedMSS:true}}
 cases:=[]struct{name string;v6 bool;record uint16;profiles []faketcp.PeerTCPProfile;peer,cap uint32;bad bool}{
  {"IPv4 smaller peer",false,1420,[]faketcp.PeerTCPProfile{mk(1360)},1360,1420,false},
  {"IPv4 group minima",false,1300,[]faketcp.PeerTCPProfile{mk(1420),mk(1360),mk(1300),mk(1400)},1300,1300,false},
  {"IPv4 record local cap",false,1460,[]faketcp.PeerTCPProfile{mk(1460)},1460,1420,false},
  {"IPv4 no profile",false,1420,nil,0,0,true},
  {"IPv4 unadvertised",false,1420,[]faketcp.PeerTCPProfile{{MSS:536}},0,0,true},
  {"IPv4 range",false,1420,[]faketcp.PeerTCPProfile{mk(535)},0,0,true},
  {"IPv4 too high",false,1420,[]faketcp.PeerTCPProfile{mk(1461)},0,0,true},
  {"IPv4 missing cap",false,0,[]faketcp.PeerTCPProfile{mk(1360)},0,0,true},
  {"IPv6 same old minimum",true,1360,[]faketcp.PeerTCPProfile{mk(1400),mk(1220)},1220,1360,false},
  {"IPv6 rejects small",true,1360,[]faketcp.PeerTCPProfile{mk(1219)},0,0,true},
 }
 for _,c:=range cases{
  t.Run(c.name,func(t *testing.T){
   p,cap,e:=m0WindowsAuthenticatedMTULimits(c.v6,cold,c.record,c.profiles...)
   if (e!=nil)!=c.bad||p!=c.peer||cap!=c.cap{t.Fatalf("peer=%d cap=%d err=%v",p,cap,e)}
  })
 }
}
