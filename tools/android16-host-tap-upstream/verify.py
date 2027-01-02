"""Read only exact owned UDP datagrams from the two isolated wire captures."""
import json,pathlib,struct,socket,sys
out=pathlib.Path(sys.argv[1]);r=json.loads((out/"fixture.json").read_text());j=r.get("probe",{})
nonce=(out/"nonce.txt").read_text().strip();target="10.248.79.2";client="10.248.79.3";port=34320
def packets(name):
    path=out/(name+".pcap")
    if not path.is_file():return []
    raw=path.read_bytes()
    if len(raw)<24:return []
    magic=raw[:4];end="<" if magic in (b"\xd4\xc3\xb2\xa1",b"\x4d\x3c\xb2\xa1") else ">" if magic in (b"\xa1\xb2\xc3\xd4",b"\xa1\xb2\x3c\x4d") else None
    assert end and struct.unpack_from(end+"I",raw,20)[0]==1,"Ethernet pcap required"
    divisor=1e9 if magic in (b"\x4d\x3c\xb2\xa1",b"\xa1\xb2\x3c\x4d") else 1e6
    allowed={f"h3434/{nonce}/{i}".encode():("request",i) for i in range(3)}
    allowed.update({f"reply/h3434/{nonce}/{i}".encode():("reply",i) for i in range(3)})
    allowed[f"control/{nonce}".encode()]=("control_request",-1);allowed[f"reply/control/{nonce}".encode()]=("control_reply",-1)
    pos=24;result=[]
    while pos+16<=len(raw):
        sec,frac,n,wirelen=struct.unpack_from(end+"IIII",raw,pos);pos+=16;b=raw[pos:pos+n];pos+=n
        if len(b)<42 or b[12:14]!=b"\x08\x00" or b[14]>>4!=4 or b[23]!=17:continue
        h=(b[14]&15)*4;u=14+h
        if h<20 or len(b)<u+8:continue
        sport,dport,ulen=struct.unpack_from("!HHH",b,u)
        if ulen<8 or len(b)<u+ulen:continue
        src,dst=socket.inet_ntoa(b[26:30]),socket.inet_ntoa(b[30:34])
        if not ((src==target and sport==port) or (dst==target and dport==port)):continue
        body=b[u+8:u+ulen]
        if body not in allowed:continue
        role,k=allowed[body]
        result.append({"role":role,"id":k,"src":src,"dst":dst,"sport":sport,"dport":dport,"ttl":b[22],"timestamp":sec+frac/divisor,"eth_src":b[6:12].hex(),"eth_dst":b[0:6].hex(),"wire_length":wirelen})
    return result
try:r["host_tap_packets"]=packets("host-wifi-tap");r["peer_wan0_packets"]=packets("peer-wan0")
except Exception as exc:r["capture_parse_error"]=str(exc);r["host_tap_packets"]=[];r["peer_wan0_packets"]=[]
peer_path=out/"peer.jsonl";r["peer_receipts"]=[json.loads(l) for l in peer_path.read_text().splitlines() if l.startswith("{")] if peer_path.exists() else []
host=r["host_tap_packets"];pp=r["peer_wan0_packets"];receipts=r["peer_receipts"]
def matching(seq,role,k,src,dst,ttl):
    return [x for x in seq if x["role"]==role and x["id"]==k and x["src"]==src and x["dst"]==dst and x["ttl"]==ttl]
r["nonce_paths"]=[]
for k in range(3):
    hr=matching(host,"request",k,client,target,63);pr=matching(pp,"request",k,client,target,63)
    hs=matching(host,"reply",k,target,client,64);ps=matching(pp,"reply",k,target,client,64)
    pe=[e for e in receipts if e.get("payload")==f"h3434/{nonce}/{k}" and e.get("peer",[None])[0]==client and e.get("received_ttl")==63]
    paths=bool(hr and pr and hs and ps and pe and any(x["sport"]==y["sport"]==z["peer"][1] for x in hr for y in pr for z in pe))
    r["nonce_paths"].append({"id":k,"host_tap_request_ttl63":bool(hr),"peer_request_ttl63":bool(pr),"peer_receipt_ttl63":bool(pe),"host_tap_reply_ttl64":bool(hs),"peer_reply_ttl64":bool(ps),"complete":paths})
after=(out/"after-links.txt").read_text() if (out/"after-links.txt").is_file() else ""
r["acceptance"]={
 "stock_play_uid2000":j.get("sdk")==36 and j.get("uid")==2000 and j.get("type")=="user" and j.get("CapEff")=="0000000000000000" and j.get("CapPrm")=="0000000000000000" and "google/sdk_gphone" in j.get("fingerprint",""),
 "owned_host_dhcp":client in r.get("wifi_lease","") and client in j.get("tethering_upstream_link_properties",""),
 "actual_wlan0_selected":j.get("tethering_upstream_iface")=="wlan0",
 "virtual_tap_dora_and_arp":j.get("dhcp_roundtrip")=="PASS_DORA_MATCHED_ACK" and bool(j.get("gateway_mac")),
 "three_real_peer_udp_echoes":j.get("udp_reply_ids")==[0,1,2] and all(x["complete"] for x in r["nonce_paths"]),
 "nat_and_hop_ttl":j.get("udp_tx_ttl")==64 and j.get("udp_reply_ttls")==[63,63,63] and j.get("lease_address")!=client and all(x["complete"] for x in r["nonce_paths"]),
 "ordered_guest_cleanup":j.get("stop_confirmed_no_tethered_iface") is True and j.get("tap_present_after_stop_before_close") is True and j.get("fd_close")=="OK" and j.get("tap_removed") is True and j.get("tap_name","missing") not in after,
 "host_fixture_cleanup":r.get("host_links_removed") is True and r.get("host_namespaces_removed") is True}
r["verdict"]="PASS_STOCK_PLAY_WIFI_HOST_TAP_STANDARD_UDP" if all(r["acceptance"].values()) else "NOT_PROVEN"
(out/"report.json").write_text(json.dumps(r,indent=2)+"\n");print(json.dumps(r,indent=2))
assert all(r["acceptance"].values()),r["acceptance"]
