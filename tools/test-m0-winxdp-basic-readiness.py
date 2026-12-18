"""Verify the production call sites; real packet receipts are a separate CI job."""
from pathlib import Path
import re
s = Path('crates/wbd-platform/native/winxdp_tx.cpp').read_text(encoding='utf-8')
setup = Path('tools/m0_winxdp_driver_setup.cs').read_text(encoding='utf-8')
readiness = s.split('extern "C" int wbd_xdp_driver_status(){',1)[1].split('\n}',1)[0]
assert readiness.count('XskCreate(') == 1 and 'CloseHandle(xsk)' in readiness
assert 'XdpMap' not in readiness and 'XskBind' not in readiness and 'XSKMAP' not in setup
rx = s.split('static RxOwner* open_rx(',1)[1].split('static bool provider_unavailable',1)[0]
assert len(re.findall(r'XdpMapCreate\(',rx)) == 1
assert re.search(r'if\(o->count>1\)\s*\{\s*hr=XdpMapCreate',rx)
assert 'WBD_XDP_RX_XSKMAP_REQUIRED' in rx
assert 'if(o->map){hr=XdpMapInsert' in rx
assert 'o->map?XDP_REDIRECT_TARGET_TYPE_XSKMAP_BY_QUEUEID:XDP_REDIRECT_TARGET_TYPE_XSK' in rx
assert 'bool single=!udp;' in rx and 'o->count=caps.NumberOfReceiveQueues?caps.NumberOfReceiveQueues:1;' in rx
assert 'o->single=true;o->count=1;' in rx
print('Readiness only creates XSK; actual one-queue redirect is direct; multi-queue uses map; UDP inventory intact.')

