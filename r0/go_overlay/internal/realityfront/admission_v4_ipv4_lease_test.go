package realityfront

import (
	"bytes"
	"net/netip"
	"testing"
)

func TestV4LeaseAddressIntentConfigurationRoundTrip(t *testing.T) {
	policy:=AdmissionPolicy{Schema:PolicySchemaV3,Transport:TransportNormal,DesiredLanes:1,
		FECMode:FECFixed,FixedParity:4,Cipher:1}
	req:=AdmissionRequest{AutoLease:true,DesiredLanes:1,InstallationID:[]byte("0123456789abcdef"),
		RecordVersion:V4RecordVersion,Policy:policy,LaneID:1,TunnelID:[]byte("fedcba9876543210"),
		ClientLimit:1400,Username:"fixture",Password:"fixture-password"}
	ext:=V4Extension{Features:v4RequiredFeatures}
	for _,address:=range []netip.Addr{{},netip.MustParseAddr("10.67.0.42")} {
		req.RequestedLease4=address
		wire,err:=v4RequestWire(req,ext)
		if err!=nil{t.Fatal(err)}
		r:=bytes.NewReader(wire)
		got,meta,err:=v4ReadRequest(r)
		if err!=nil || got.RequestedLease4!=address || got.LeaseEpoch!=[16]byte{} ||
			meta!=ext || got.Username!=req.Username || !got.AutoLease || r.Len()!=0 {
			t.Fatalf("IPv4 configuration did not round-trip: requested=%v, got=%v, err=%v",address,got.RequestedLease4,err)
		}
	}
}
