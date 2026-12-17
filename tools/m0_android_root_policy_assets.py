#!/usr/bin/env python3
"""Produce the signed APK's offline China allocation and domain snapshots."""
import argparse
import gzip
import hashlib
import ipaddress
import json
from pathlib import Path

APNIC = "https://ftp.apnic.net/stats/apnic/2026/delegated-apnic-20261116.gz"
APNIC_SHA = "f5bc4f8969b76afce7622820711e446db09da71c981cdf1f6cf49c3573fbc557"
DLC = "https://github.com/v2fly/domain-list-community/releases/download/20261216140025/dlc.dat"
DLC_SHA = "200cc04d3a980b76b58343d8b24a4526d93d00eba7f7a27f476606e3d7a30b32"
SPECS = "https://github.com/v2fly/v2ray-core/blob/master/app/router/routercommon/common.proto"

def sha(data):
    return hashlib.sha256(data).hexdigest()

def write(dest, name, data):
    (dest / name).write_bytes(data)

def jsonfile(dest, name, value):
    write(dest, name, (json.dumps(value, indent=2, sort_keys=True) + "\n").encode())

def numbered_fields(data):
    """GeoSiteList, GeoSite and Domain from the published protobuf schema."""
    i = 0
    def varint():
        nonlocal i
        result = 0
        for shift in range(0, 64, 7):
            if i == len(data):
                raise ValueError("truncated GeoSite varint")
            byte = data[i]
            i += 1
            result |= (byte & 127) << shift
            if byte < 128:
                return result
        raise ValueError("invalid GeoSite varint")
    while i < len(data):
        key = varint()
        number, kind = divmod(key, 8)
        if number < 1:
            raise ValueError("invalid GeoSite field")
        if kind == 0:
            yield number, varint()
        elif kind == 2:
            size = varint()
            if i + size > len(data):
                raise ValueError("truncated GeoSite field")
            end = i + size
            yield number, data[i:end]
            i = end
        else:
            raise ValueError("unexpected GeoSite wire kind")

def china_rules(data):
    [domains] = [fields for k, entry in numbered_fields(data) if k == 1
                 for fields in [list(numbered_fields(entry))] if (1, b"CN") in fields]
    rules = set()
    for k, entry in domains:
        if k != 2:
            continue
        fields = dict(numbered_fields(entry))
        kind = {0: "keyword", 1: "regexp", 2: "domain", 3: "full"}[fields.get(1, 0)]
        value = fields[2].decode("utf8").strip()
        if not value or any(ch in value for ch in "\r\n\x00"):
            raise ValueError("invalid GeoSite rule text")
        rules.add(f"{kind}:{value}")
    if len(rules) < 1000:
        raise ValueError("incomplete China rules")
    return sorted(rules)

def china_prefixes(raw):
    prefixes = []
    for line in raw.decode("utf8").splitlines():
        fields = line.split("|")
        if fields[:3] != ["apnic", "CN", "ipv4"] or fields[6] not in ("allocated", "assigned"):
            continue
        first = ipaddress.IPv4Address(fields[3])
        last = first + (int(fields[4]) - 1)
        prefixes.extend(ipaddress.summarize_address_range(first, last))
    values = list(ipaddress.collapse_addresses(prefixes))
    if not 1 < len(values) <= 8192 or any(n.prefixlen == 0 for n in values):
        raise ValueError("invalid China IPv4 prefix count")
    return sorted(str(n) for n in values)

def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("apnic_gzip", type=Path)
    p.add_argument("geosite", type=Path)
    p.add_argument("license", type=Path)
    p.add_argument("out", type=Path)
    o = p.parse_args()
    apnic, dlc, license = gzip.decompress(o.apnic_gzip.read_bytes()), o.geosite.read_bytes(), o.license.read_bytes()
    if sha(apnic) != APNIC_SHA or sha(dlc) != DLC_SHA:
        raise ValueError("source digest differs from the frozen APNIC/DLC input")
    if b"MIT License" not in license or b"V2Ray" not in license:
        raise ValueError("missing upstream GeoSite license")
    o.out.mkdir(parents=True, exist_ok=True)
    prefixes, rules = china_prefixes(apnic), china_rules(dlc)
    piv = ("\n".join(prefixes) + "\n").encode()
    geo = ("\n".join(rules) + "\n").encode()
    if len(piv) > 256 * 1024 or len(geo) > 6_000_000:
        raise ValueError("snapshot exceeds Android cold asset bounds")
    write(o.out, "wbd-cn-ipv4.txt", piv)
    write(o.out, "wbd-cn-geosite.txt", geo)
    write(o.out, "wbd-cn-geosite-license.txt", license)
    # Preserve the published Conditions of Use with the derived offline list.
    write(o.out, "APNIC-conditions.txt", b"\n".join(apnic.splitlines()[:25]) + b"\n")
    jsonfile(o.out, "cn-ipv4-provenance.json", {
        "source": APNIC, "source_uncompressed_sha256": sha(apnic), "cidr_sha256": sha(piv),
        "country": "CN", "allocation_snapshot": "2026-11-16", "prefix_count": len(prefixes)})
    jsonfile(o.out, "cn-geosite-provenance.json", {
        "source": DLC, "source_sha256": sha(dlc), "schema": SPECS, "text_sha256": sha(geo),
        "license": "MIT", "output_distinct_rules": len(rules), "group": "CN"})
    print(f"CN_IPV4 {len(prefixes)} {sha(piv)}; CN_GEOSITE {len(rules)} {sha(geo)}")

if __name__ == "__main__":
    main()
