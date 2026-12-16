"""Fixture-only deterministic route-order regression check. No OS mutation."""
import os,tempfile,pathlib,unittest
from unittest.mock import patch
import m0_h2955_isolate as mod

class RouteOrder(unittest.TestCase):
    def test_protected_host_precedes_bypass(self):
        physical={"InterfaceIndex":14,"InterfaceAlias":"Ethernet","DestinationPrefix":"0.0.0.0/0","NextHop":"10.1.0.1"}
        tunnel={"InterfaceIndex":99,"InterfaceAlias":"WBDWLMAIN","DestinationPrefix":"0.0.0.0/1","NextHop":"0.0.0.0"}
        events=[]
        routes=set()
        def add(prefix,r):
            events.append(prefix);routes.add(prefix)
        def lookup(host):
            if host=="10.66.0.1":
                if host+"/32" in routes:return dict(tunnel,DestinationPrefix=host+"/32")
                if "0.0.0.0/2" in routes:return physical
                return tunnel
            return physical
        with tempfile.TemporaryDirectory() as d,patch.dict(os.environ,{"GITHUB_ACTIONS":"true"}),patch.object(mod,"route_for",side_effect=lookup):
            i=mod.Isolation(pathlib.Path(d),physical)
            with patch.object(i,"route",side_effect=add),patch.object(i,"rule"):
                i.before_apply()
                self.assertEqual(events,[])
                i.after_apply()
                self.assertEqual(events,["10.66.0.1/32","0.0.0.0/2","64.0.0.0/2","128.0.0.0/2","192.0.0.0/2"])
                self.assertTrue(i.receipt["after_apply"])
    def test_cleanup_already_absent_is_idempotent_and_exact(self):
        physical={"InterfaceIndex":14,"InterfaceAlias":"Ethernet","DestinationPrefix":"0.0.0.0/0","NextHop":"10.1.0.1"}
        with tempfile.TemporaryDirectory() as d,patch.dict(os.environ,{"GITHUB_ACTIONS":"true"}):
            i=mod.Isolation(pathlib.Path(d),physical)
            i.routes=[("10.66.0.1/32",99,"0.0.0.0"),("0.0.0.0/2",14,"10.1.0.1")]
            i.rules=[i.token+"-lease"]
            with patch.object(mod,"cleanup_ps",side_effect=[{"before":1,"after":0},{"before":0,"after":0},{"before":1,"after":0}]) as ps:
                i.close();i.close()
                self.assertEqual(ps.call_count,3)
                commands=[x.args[0] for x in ps.call_args_list]
                self.assertIn("$_.DestinationPrefix -eq '0.0.0.0/2' -and $_.InterfaceIndex -eq 14 -and $_.NextHop -eq '10.1.0.1'",commands[0])
                self.assertIn("$after=@(Exact)",commands[1])
                self.assertIn("Remove-NetFirewallRule -Name '"+i.rules[0]+"' -PolicyStore PersistentStore",commands[2])
                self.assertIn("Get-NetFirewallRule -PolicyStore ActiveStore",commands[2])
                self.assertIn("persistent_after=$stored.Count;active_after=$active.Count",commands[2])
                self.assertTrue(i.receipt["cleanup_ok"])
                self.assertEqual(len(i.receipt["cleanup_attempts"]),1)
    def test_cleanup_failure_stays_failure(self):
        physical={"InterfaceIndex":14,"InterfaceAlias":"Ethernet","DestinationPrefix":"0.0.0.0/0","NextHop":"10.1.0.1"}
        with tempfile.TemporaryDirectory() as d,patch.dict(os.environ,{"GITHUB_ACTIONS":"true"}):
            i=mod.Isolation(pathlib.Path(d),physical);i.routes=[("10.66.0.1/32",99,"0.0.0.0")]
            with patch.object(mod,"cleanup_ps",side_effect=RuntimeError("real enumeration failure")):
                with self.assertRaises(RuntimeError):i.close()
                self.assertFalse(i.receipt["cleanup_ok"])
                self.assertIn("real enumeration failure",i.receipt["cleanup_errors"][0]["error"])
    def test_physical_route_read_timeout_only_once(self):
        import subprocess
        physical={"InterfaceIndex":14,"InterfaceAlias":"Ethernet","DestinationPrefix":"0.0.0.0/0","NextHop":"10.1.0.1"}
        with patch.object(mod,"route_for",side_effect=[subprocess.TimeoutExpired("Find-NetRoute",20),physical]) as q:
            self.assertEqual(mod.physical_route(),physical)
            self.assertEqual(q.call_count,2)
        with patch.object(mod,"route_for",side_effect=RuntimeError("not a timeout")) as q:
            with self.assertRaises(RuntimeError):mod.physical_route()
            self.assertEqual(q.call_count,1)
if __name__=="__main__":unittest.main()
