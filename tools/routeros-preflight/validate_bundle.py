#!/usr/bin/env python3
"""Extract only the existing native server and library for ABI/config checks."""
import hashlib
import json
import os
from pathlib import Path
import struct
import sys
import tarfile

bundle, destination, architecture, source = sys.argv[1:]
dst = Path(destination)
dst.mkdir(parents=True, exist_ok=True)
expected = {"x86_64": 62, "aarch64": 183}[architecture]
wanted = {"manifest.json", "wbd-v4-server", "libwbd_engine.so"}
with tarfile.open(bundle, "r:*") as tf:
    found = {}
    for member in tf.getmembers():
        name = member.name.removeprefix("./")
        if name in wanted:
            if not member.isfile() or name in found:
                raise ValueError("invalid member: " + name)
            found[name] = tf.extractfile(member).read()
    if set(found) != wanted:
        raise ValueError("incomplete native package")
manifest = json.loads(found["manifest.json"])
if (manifest["source_sha"], manifest["architecture"]) != (source, architecture):
    raise ValueError("unexpected existing package source or architecture")
for name in ("wbd-v4-server", "libwbd_engine.so"):
    data = found[name]
    if data[:6] != b"\x7fELF\x02\x01" or struct.unpack_from("<H", data, 18)[0] != expected:
        raise ValueError("ELF architecture mismatch: " + name)
    if hashlib.sha256(data).hexdigest() != manifest["sha256"][name]:
        raise ValueError("original manifest checksum mismatch: " + name)
    (dst / name).write_bytes(data)
    (dst / name).chmod(0o755 if name == "wbd-v4-server" else 0o644)
(dst / "manifest.json").write_bytes(found["manifest.json"])
print(json.dumps({"result":"PASS","source":source,"architecture":architecture,
                  "elf_version_needs":manifest["elf_version_needs"],
                  "scope":"unmodified server and library, no native execution"}))
