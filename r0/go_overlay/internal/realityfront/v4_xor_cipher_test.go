package realityfront

import (
    "bytes"
    "testing"

    "github.com/lly8666/wobuzhidao/internal/tlsrecord"
)

// H3401: cipher=4 ("xor-obfs") is carried in the same authenticated ten-byte
// V3 policy as the AEAD suites, negotiated per session through the protected
// V4 admission request/reply, and exported to Rust via WBCO byte 10.
func TestH3401PolicyXorObfsNameEncodeDecode(t *testing.T) {
    c, err := ParseRecordCipherName("xor-obfs")
    if err != nil || c != CipherXorObfs {
        t.Fatalf("ParseRecordCipherName(xor-obfs)=%d,%v", c, err)
    }
    if c != 4 {
        t.Fatalf("xor-obfs wire value=%d want 4", c)
    }
    p := v4TestPolicy(1, CipherXorObfs)
    if err := p.Validate(); err != nil {
        t.Fatalf("xor policy invalid: %v", err)
    }
    if err := p.SupportedNow(); err != nil {
        t.Fatalf("xor policy not supported now: %v", err)
    }
    raw, err := p.Encode()
    if err != nil || raw[8] != 4 {
        t.Fatalf("encode xor policy raw[8]=%d err=%v", raw[8], err)
    }
    got, err := decodePolicyV3(raw[:])
    if err != nil || got.Cipher != CipherXorObfs {
        t.Fatalf("decode xor policy got=%d err=%v", got.Cipher, err)
    }
    bad := p
    bad.Cipher = 5
    if err := bad.Validate(); err == nil {
        t.Fatal("cipher=5 must stay invalid")
    }
    if _, err := PolicyForClientWithInitialAndCipher(1, "legacy", 4, 4, 20, CipherXorObfs); err == nil {
        t.Fatal("legacy mode must not silently select xor-obfs")
    }
    pol, err := PolicyForClientWithInitialAndCipher(1, "fixed", 4, 4, 20, CipherXorObfs)
    if err != nil || pol.Cipher != CipherXorObfs {
        t.Fatalf("explicit fixed xor policy=%d err=%v", pol.Cipher, err)
    }
}

func TestH3401RealTLSClientServerHandshakeXorObfs(t *testing.T) {
    store, err := NewV4EpochStore(4)
    if err != nil {
        t.Fatal(err)
    }
    tunnel := []byte("0123456789abcdef")
    client, server, ce, se := v4Pair(t, store, "solo", tunnel, 1,
        v4TestPolicy(1, CipherXorObfs), [16]byte{})
    if ce != nil || se != nil {
        t.Fatalf("xor handshake client=%v server=%v", ce, se)
    }
    if client.Negotiated.RecordVersion != 4 || server.Negotiated.RecordVersion != 4 ||
        client.Negotiated.Policy.Cipher != CipherXorObfs ||
        server.Negotiated.Policy.Cipher != CipherXorObfs {
        t.Fatalf("xor not negotiated: client=%+v server=%+v",
            client.Negotiated.Policy, server.Negotiated.Policy)
    }
    if client.Epoch == [16]byte{} || client.Epoch != server.Epoch ||
        client.Negotiated.Keys != server.Negotiated.Keys ||
        client.Negotiated.Keys.C2S == client.Negotiated.Keys.S2C {
        t.Fatal("xor client/server epoch or direction keys mismatch")
    }
    cc, err := client.ColdSnapshot()
    if err != nil {
        t.Fatal(err)
    }
    sc, err := server.ColdSnapshot()
    if err != nil {
        t.Fatal(err)
    }
    if cc.Cipher() != CipherXorObfs || sc.Cipher() != CipherXorObfs {
        t.Fatalf("cold snapshot cipher client=%d server=%d", cc.Cipher(), sc.Cipher())
    }
    cb, err := cc.MarshalColdBundle()
    if err != nil || cb[10] != CipherXorObfs {
        t.Fatalf("client WBCO cipher=%d err=%v", cb[10], err)
    }
    sb, err := sc.MarshalColdBundle()
    if err != nil || sb[10] != CipherXorObfs {
        t.Fatalf("server WBCO cipher=%d err=%v", sb[10], err)
    }
    if !bytes.Equal(cb[96:172], sb[96:172]) || !bytes.Equal(cb[172:248], sb[172:248]) {
        t.Fatal("client/server WBCO direction key material differs")
    }
    if err := store.ReleaseLane("solo", tunnel, 1, client.Epoch); err != nil {
        t.Fatal(err)
    }
}

func TestH3401XorObfsKdfDomainSeparatedFromAead(t *testing.T) {
    var nonce [16]byte
    nonce[0] = 0xc4
    var epoch [16]byte
    epoch[0] = 0xd5
    ext := V4Extension{Features: v4RequiredFeatures, Epoch: epoch}
    var keys [4]tlsrecord.KeyPair
    for _, cipher := range []uint8{CipherChaCha, CipherAES128, CipherAES256, CipherXorObfs} {
        result := AdmissionResult{
            RecordVersion: V4RecordVersion, Policy: v4TestPolicy(1, cipher),
            TunnelID: []byte("0123456789abcdef"), IncarnationNonce: nonce,
            ClientLimit: 1400, ServerLimit: 1400,
        }
        kp, err := v4DeriveRecordKeys(v4FixedProbeExporter{}, result, ext)
        if err != nil {
            t.Fatalf("derive cipher=%d: %v", cipher, err)
        }
        if kp.C2S == kp.S2C {
            t.Fatalf("cipher=%d direction keys equal", cipher)
        }
        keys[cipher-1] = kp
    }
    if keys[3] == keys[0] || keys[3] == keys[1] || keys[3] == keys[2] {
        t.Fatal("xor-obfs KDF output is not domain-separated from AEAD suites")
    }
}
