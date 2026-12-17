//go:build linux && cgo && wbd_v4_embedded_go

package v4productcli

import (
 "testing"
 "github.com/lly8666/wobuzhidao/internal/realityfront"
)

// Dynamic outer, device, and protected record/MSS changes must feed the
// SAME Rust-derived TUN budget; 1460 is not a hidden inner constant.
func TestIPv6OuterAutomaticTunBudget(t *testing.T){
 for _,c:=range []struct{outer,device int;mss,cap uint16;mode realityfront.FecV2Mode;game,gameFec bool;wire uint16;inner int}{
  {1460,1500,1400,0,realityfront.FecV2Fixed,false,false,1400,1355},
  {1500,1500,1440,0,realityfront.FecV2Fixed,false,false,1440,1395},
  {1500,1280,1440,0,realityfront.FecV2Fixed,false,false,1220,1175},
  {1500,1500,1300,0,realityfront.FecV2Fixed,false,false,1300,1255},
  {1500,1500,1440,1250,realityfront.FecV2Fixed,false,false,1250,1205},
 }{
  wire,inner,err:=deriveOuterMTUBudget(c.outer,c.device,c.mss,c.cap,c.mode,c.game,true,c.gameFec)
  if err!=nil||wire!=c.wire||inner!=c.inner{t.Fatalf("auto budget %+v got %d/%d: %v",c,wire,inner,err)}
 }
}
