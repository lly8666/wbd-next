package faketcp
import ("fmt";"sync/atomic")
// One current public V4 MSS, installed from Rust using the real physical
// egress and configured outer IP limit BEFORE the first SYN/SYN-ACK.
// There is NO silent DefaultMSS=1360 fallback and NO protocol version flag.
// The original owner stops the old generation before updating; individual
// associations capture a frozen MSS for retransmitted handshakes.
var publicV4MSS atomic.Uint32
func SetPublicV4AdvertisedMSS(mss uint16)error{
 if mss<536||mss>1460{return fmt.Errorf("V4 MSS %d outside 536..1460",mss)}
 publicV4MSS.Store(uint32(mss));return nil
}
func PublicV4AdvertisedMSS()uint16{
 n:=publicV4MSS.Load()
 if n==0{panic("Rust local V4 SYN MSS not installed before handshake")}
 return uint16(n)
}

// The IPv6 listener/client installs its actual family-specific Rust budget
// before the first SYN; a dual-stack listener must not overwrite IPv4 MSS.
var publicIPv6MSS atomic.Uint32
func SetPublicIPv6AdvertisedMSS(mss uint16)error{
 if mss<1220||mss>1440{return fmt.Errorf("IPv6 MSS %d outside 1220..1440",mss)}
 publicIPv6MSS.Store(uint32(mss));return nil
}
func publicOuterAdvertisedMSS(ipv6 bool)uint16{
 if !ipv6{return PublicV4AdvertisedMSS()}
 n:=publicIPv6MSS.Load()
 if n==0{panic("Rust local IPv6 SYN MSS not installed before handshake")}
 return uint16(n)
}
