import json, pathlib, re, sys
root=pathlib.Path(sys.argv[1])
v=json.loads((root/'result.json').read_text())
complete=v['status']=='PASS_SCOPED' and v['fixture_stage']=='COMPLETE'
cleanup_adb_closed=(v.get('error','').startswith("RuntimeError(") and "adb: unable to connect for unroot: closed" in v.get('error',''))
assert complete or cleanup_adb_closed,v.get('error')
if cleanup_adb_closed: print("H3307_ORIGINAL_FIXTURE_CLEANUP_UNQUALIFIED",v['error'])
rows=[]
for mode in ('normal-fixed4','game2-fixed4'):
    tag=mode+'-down-default'
    p=root/tag
    r=v['direct_cli_business'][tag]
    assert r['stop']['android']['joined_reader'] and r['stop']['linux']['joined_reader'] and r['stop']['owned_tuns_removed'],r['stop']
    env=json.loads((p/'h3261-selector.json').read_text())
    assert env['client']==env['server_actual']=={},env
    receipts=[json.loads(x.read_text()) for x in p.rglob('receipt.json')]
    flow=[x for x in receipts if 'tcp_exact' in x and x.get('direction')=='down']
    assert len(flow)==1 and flow[0]['tcp_exact'] and flow[0]['tcp_total_bytes']>0,flow
    server=(p/'linux-server.log').read_text()
    client=(p/'android-root-client.log').read_text()
    assert 'H3307_PAIR_DOWN_PENDING' in server
    assert 'H3307_PAIR_DOWN_ACCEPT' not in server
    assert re.search(r'H3307_PAIR_DOWN_FINAL[^\n]*\baccepted=0\b[^\n]*\benabled=0\b',server)
    assert not re.search(r'H3299_DELAYED_RETRANS_START[^\n]*\benabled=1\b',server+client)
    # Logs need not contain historical explicitly-disabled sender STOP on an unset Android client.
    # A server waiting for request emits pending and explicit stop witness if provided.
    for line in (server+client).splitlines():
        if 'H3299_DELAYED_RETRANS_STOP' in line:
            m=re.search(r'\bactual_copied=(\d+)\b',line)
            if m: assert int(m.group(1))==0,line
    rows.append(dict(mode=mode,tcp_mbps=flow[0]['tcp_mbps'],tcp_total_bytes=flow[0]['tcp_total_bytes'],exact=True,stop=r['stop'],pending=True,accept=False,selectors=env))
print('H3307_ANDROID_EXCLUSION',json.dumps(rows))
(root/'h3307-android-exclusion.json').write_text(json.dumps(rows,indent=2))
