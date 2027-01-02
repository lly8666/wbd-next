package realityfront
import("crypto/hmac";"crypto/sha256";"encoding/hex")
// Local fixture receipt only; it never sends or discloses raw exporter keys.
// The verification script compares this nonce-bound proof and drops it from artifacts.
func h3443Proof(s V4ColdSessionSnapshot,nonce string)string{
 k:=s.DirectionKeys();var secret []byte
 secret=append(secret,k.C2S.AEADKey[:]...);secret=append(secret,k.C2S.IV[:]...);secret=append(secret,k.C2S.HPKey[:]...)
 secret=append(secret,k.S2C.AEADKey[:]...);secret=append(secret,k.S2C.IV[:]...);secret=append(secret,k.S2C.HPKey[:]...)
 h:=hmac.New(sha256.New,secret);h.Write([]byte("private-H3443-cold-fixture/"+nonce));ep:=s.Epoch();h.Write(ep[:])
 return hex.EncodeToString(h.Sum(nil))
}
