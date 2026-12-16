"""Owned CI-only traffic isolation; do not alter product routes or firewall policy."""
import ipaddress,json,os,subprocess,uuid
from m0_winxdp_game_download import ps_route,route_for

def physical_route():
    # One bounded retry of a read-only CIM query. Do not repeat Apply,
    # route changes, business tests or product Stop on query failure.
    try:return route_for("192.0.2.2")
    except subprocess.TimeoutExpired:
        print("H2958 physical route inventory timed out once; retry read-only",flush=True)
        return route_for("192.0.2.2")

def cleanup_ps(script):
    # Explicit exit status and captured exception, independent of the
    # last PowerShell pipeline's success flag.
    command="$ErrorActionPreference='Stop';try {"+script+";exit 0} catch {[Console]::Error.WriteLine(($_|Out-String));exit 1}"
    p=subprocess.run(["powershell.exe","-NoProfile","-NonInteractive","-Command",command],capture_output=True,text=True,timeout=30)
    if p.returncode:
        raise RuntimeError(f"cleanup exit={p.returncode} stderr={p.stderr[-1200:]!r} stdout={p.stdout[-1200:]!r}")
    result=json.loads(p.stdout.strip())
    if result["after"]!=0:raise RuntimeError("owned object remains: "+repr(result))
    return result

def remove_owned_route(prefix,idx,hop):
    # An exact-key Get-NetRoute query for a missing route can report a
    # CIM not-found error. Enumerate, filter exact owned identity, then
    # verify absence from a fresh enumeration; never delete by prefix alone.
    predicate=f"$_.DestinationPrefix -eq '{prefix}' -and $_.InterfaceIndex -eq {int(idx)} -and $_.NextHop -eq '{hop}'"
    return cleanup_ps("function Exact { Get-NetRoute -AddressFamily IPv4 -PolicyStore ActiveStore -ErrorAction Stop | Where-Object {"+predicate+"} };"+
        "$before=@(Exact);foreach($entry in $before){$entry|Remove-NetRoute -Confirm:$false -ErrorAction Stop};"+
        "$after=@(Exact);[pscustomobject]@{before=$before.Count;after=$after.Count}|ConvertTo-Json -Compress")

def remove_owned_rule(name):
    # ActiveStore is the aggregate effective view, not the write store.
    # Create and delete by our exact unique name in PersistentStore.
    # Verify absence in BOTH stores; never hide an unsuccessful deletion.
    if not name.startswith("WBD-H2955-"):raise ValueError("not a fixture-owned name")
    selector=" | Where-Object {$_.Name -eq '"+name+"'}"
    return cleanup_ps("function Stored { Get-NetFirewallRule -PolicyStore PersistentStore -ErrorAction Stop"+selector+" };"+
        "function Active { Get-NetFirewallRule -PolicyStore ActiveStore -ErrorAction Stop"+selector+" };"+
        "$before=@(Stored);if($before.Count -gt 0){Remove-NetFirewallRule -Name '"+name+"' -PolicyStore PersistentStore -ErrorAction Stop};"+
        "$stored=@(Stored);$active=@(Active);"+
        "for($i=0;$i -lt 10 -and $stored.Count -eq 0 -and $active.Count -gt 0;$i++){Start-Sleep -Milliseconds 100;$active=@(Active)};"+
        "[pscustomobject]@{before=$before.Count;after=($stored.Count+$active.Count);persistent_after=$stored.Count;active_after=$active.Count}|ConvertTo-Json -Compress")

class Isolation:
    def __init__(self,out,physical):
        assert os.environ.get("GITHUB_ACTIONS")=="true"
        self.out=out;self.physical=physical;self.routes=[];self.rules=[]
        self.token="WBD-H2955-"+uuid.uuid4().hex
        self.receipt={"physical":physical,"routes":[],"rules":[]}
        nets=[ipaddress.ip_network("0.0.0.0/0")]
        # Preserve actual app destination and original tunneled DNS target.
        for addr in ("10.66.0.1/32","1.1.1.1/32"):
            target=ipaddress.ip_network(addr)
            nets=[p for n in nets for p in (list(n.address_exclude(target)) if target.subnet_of(n) else [n])]
        self.remote=",".join("'"+str(n)+"'" for n in nets)
    def save(self):
        (self.out/"h2955-isolation.json").write_text(json.dumps(self.receipt,indent=2))
    def route(self,prefix,r):
        idx=int(r["InterfaceIndex"]);hop=r["NextHop"]
        ps_route(f"New-NetRoute -DestinationPrefix '{prefix}' -InterfaceIndex {idx} -NextHop '{hop}' -RouteMetric 1 -PolicyStore ActiveStore | Out-Null")
        self.routes.append((prefix,idx,hop));self.receipt["routes"].append([prefix,idx,hop]);self.save()
    def rule(self,suffix,scope):
        name=self.token+"-"+suffix
        ps_route(f"New-NetFirewallRule -PolicyStore PersistentStore -Name '{name}' -DisplayName '{name}' -Direction Outbound -Action Block -Enabled True -Profile Any {scope} -RemoteAddress @({self.remote}) | Out-Null")
        self.rules.append(name)
        stored=json.loads(ps_route(f"Get-NetFirewallRule -PolicyStore PersistentStore -Name '{name}' -ErrorAction Stop | Select-Object Name,Enabled,Direction,Action | ConvertTo-Json -Compress"))
        assert stored["Name"]==name and stored["Enabled"]==1 and stored["Direction"]==2 and stored["Action"]==4,stored
        actual=json.loads(ps_route(f"Get-NetFirewallRule -PolicyStore ActiveStore -Name '{name}' | Select-Object Name,Enabled,Direction,Action,PrimaryStatus | ConvertTo-Json -Compress"))
        # Read back the actual installed scope and action. No host-wide
        # policy change, no blanket disable of the runner firewall.
        check=ps_route(f"$r=Get-NetFirewallRule -PolicyStore ActiveStore -Name '{name}';if($r.Enabled -ne 'True' -or $r.Action -ne 'Block' -or $r.Direction -ne 'Outbound'){{throw 'scope rule inactive'}}; $r|Get-NetFirewallAddressFilter|Select-Object LocalAddress,RemoteAddress|ConvertTo-Json -Compress")
        self.receipt["rules"].append({"rule":actual,"persistent_rule":stored,"address_filter":json.loads(check),"scope":scope});self.save()
    def before_apply(self):
        # Avoid the open interval between global tunnel Apply and Ready.
        self.rule("lease","-LocalAddress '10.66.0.2'")
        # Do not add physical /2 routes until the protected app /32
        # is installed. They otherwise outrank the product's broad
        # Wintun route and make route_for(app) return the physical NIC.
        self.receipt["before_apply"]=True;self.save()
    def after_apply(self):
        r=route_for("10.66.0.1")
        assert r["InterfaceAlias"]=="WBDWLMAIN",r
        if r["DestinationPrefix"]!="10.66.0.1/32":self.route("10.66.0.1/32",r)
        self.rule("interface","-InterfaceAlias 'WBDWLMAIN'")
        # The app /32 now wins longest-prefix selection; install the
        # physical bypass only after the exact Wintun route is read back.
        assert route_for("10.66.0.1")["InterfaceAlias"]=="WBDWLMAIN"
        for p in ("0.0.0.0/2","64.0.0.0/2","128.0.0.0/2","192.0.0.0/2"):self.route(p,self.physical)
        check={h:route_for(h) for h in ("10.66.0.1","8.8.8.8","140.82.114.24","72.145.35.102")}
        assert check["10.66.0.1"]["InterfaceAlias"]=="WBDWLMAIN"
        assert all(check[h]["InterfaceIndex"]==self.physical["InterfaceIndex"] for h in check if h!="10.66.0.1"),check
        self.receipt["active_routes"]=check;self.receipt["after_apply"]=True;self.save()
    def close(self):
        # The exact Wintun /32 may already have vanished with the adapter.
        # A successful enumeration proving absence counts as cleanup, not
        # a suppressed removal failure. Keep each attempt and full identity.
        if self.receipt.get("cleanup_ok"):return
        errors=[];checks=[]
        for prefix,idx,hop in reversed(self.routes):
            identity=[prefix,idx,hop]
            try:checks.append({"route":identity,**remove_owned_route(*identity)})
            except Exception as exc:errors.append({"route":identity,"error":repr(exc)})
        for name in reversed(self.rules):
            try:checks.append({"rule":name,**remove_owned_rule(name)})
            except Exception as exc:errors.append({"rule":name,"error":repr(exc)})
        self.receipt.setdefault("cleanup_attempts",[]).append({"checks":checks,"errors":errors})
        self.receipt["cleanup_errors"]=errors
        self.receipt["cleanup_ok"]=not errors and len(checks)==len(self.routes)+len(self.rules)
        self.save()
        if not self.receipt["cleanup_ok"]:raise RuntimeError("H2958 owned isolation cleanup: "+repr(errors))
