//go:build linux

package rootjournal

import (
    "encoding/binary"
    "encoding/hex"
    "errors"
    "log"

    "golang.org/x/sys/unix"
)

// The Android resolver checks family usability via a UDP connect without
// sending a packet. OUTPUT alone cannot influence that lookup. Leave lo
// (local table at pref 0) and port 53 reachable for local DNS interception.
// The mandatory OUTPUT guard still rejects every nonlocal app IPv6 send.
func appFamilyRules(nonce string, scope []dnsUIDRange) (uint32, [][]byte, error) {
    id, err := hex.DecodeString(nonce)
    if err != nil || len(id) != 16 || len(scope)==0 || len(scope)>AllMaxRules {
        return 0,nil,errors.New("invalid app family scope")
    }
    base := uint32(8400 + 3*(binary.BigEndian.Uint16(id)%190))
    var rules [][]byte
    add := func(pref uint32, action byte, a dnsRule) {
        a[dnsAttrIif] = []byte("lo\x00")
        a[dnsAttrOrigin] = []byte{197}
        a[dnsAttrPriority] = dnsU32(pref)
        b := dnsRuleBody(action,0,a)
        b[0] = unix.AF_INET6
        rules = append(rules,b)
    }
    add(base+2,dnsRuleNop,dnsRule{})
    for _, proto := range []byte{unix.IPPROTO_TCP, unix.IPPROTO_UDP} {
        add(base,dnsRuleGoto,dnsRule{
            dnsAttrGoto:dnsU32(base+2), dnsAttrIPProto:{proto},
            dnsAttrDPort:binary.NativeEndian.AppendUint16(binary.NativeEndian.AppendUint16(nil,53),53),
        })
    }
    const unreachable = 7 // FR_ACT_UNREACHABLE
    for _, u := range scope {
        if u.first <= 0 || u.last < u.first {
            return 0,nil,errors.New("invalid app family UID")
        }
        add(base+1,unreachable,dnsRule{dnsAttrUID: binary.NativeEndian.AppendUint32(dnsU32(uint32(u.first)),uint32(u.last))})
    }
    return base,rules,nil
}

func appFamilyChange(nonce string, scope []dnsUIDRange, action dnsRuleAction) error {
    base,rules,err := appFamilyRules(nonce,scope)
    if err != nil { return err }
    n,err := openDNSNetlink()
    if err != nil { return err }
    defer unix.Close(n.fd)
    expected := map[string]bool{}
    for _, b := range rules { expected[string(b)] = true }
    read := func() (dnsRuleState,error) {
        state := dnsRuleState{found: map[string]bool{}}
        header := dnsRuleBody(0,0,nil)
        header[0] = unix.AF_INET6
        err := n.request(unix.RTM_GETRULE,unix.NLM_F_DUMP,header,func(data []byte) error {
            a,e := parseDNSRule(data)
            if e!=nil { return e }
            p:=a[dnsAttrPriority]
            if data[0]!=unix.AF_INET6 || len(p)!=4 || binary.NativeEndian.Uint32(p)-base>2 { return nil }
            // Reuse the managed rule canonicalizer for implicit port masks
            // and dump defaults. Our rules have no address attributes.
            h:=append([]byte(nil),data[:12]...)
            h[0]=unix.AF_INET
            k,e:=managedRuleKey(h,a)
            if e!=nil || k=="" { state.foreign=true; return nil }
            key:=string([]byte{unix.AF_INET6})+k[1:]
            if !expected[key] { state.foreign=true; return nil }
            if state.found[key] { state.duplicate=true }
            state.found[key]=true
            return nil
        })
        return state,err
    }
    s,err:=read()
    if err!=nil { return err }
    if s.duplicate || (action!=dnsRemove && (s.foreign || len(s.found)>0)) {
        return errors.New("app family priority occupied")
    }
    if action==dnsRequireEmpty { return nil }
    if action==dnsApply {
        for _,rule:=range rules {
            if err=n.request(unix.RTM_NEWRULE,unix.NLM_F_ACK|unix.NLM_F_CREATE|unix.NLM_F_EXCL,rule,nil); err!=nil { return err }
        }
        s,err=read()
        if err!=nil || s.foreign || s.duplicate || len(s.found)!=len(rules) {
            return errors.Join(errors.New("app family readback mismatch"),err)
        }
        return nil
    }
    // Remove only an exact receipt match, also after a partial write.
    for i:=len(rules)-1;i>=0;i-- {
        if s.found[string(rules[i])] {
            if err=n.request(unix.RTM_DELRULE,unix.NLM_F_ACK,rules[i],nil); err!=nil { return err }
        }
    }
    s,err=read()
    if err!=nil || len(s.found)!=0 { return errors.Join(errors.New("app family cleanup mismatch"),err) }
    return nil
}

func appFamilyPreflight(nonce string, scope []dnsUIDRange) bool {
    if appFamilyChange(nonce,scope,dnsRequireEmpty)!=nil {
        log.Print("V4_PUBLIC_ANDROID_APP_FAMILY_FALLBACK")
        return false
    }
    return true
}

func enableAppFamily(nonce string, scope []dnsUIDRange) error {
    if err:=appFamilyChange(nonce,scope,dnsApply); err!=nil {
        if undo:=appFamilyChange(nonce,scope,dnsRemove); undo!=nil { return errors.Join(err,undo) }
        log.Print("V4_PUBLIC_ANDROID_APP_FAMILY_FALLBACK")
        return nil
    }
    log.Print("V4_PUBLIC_ANDROID_APP_FAMILY_READY")
    return nil
}
