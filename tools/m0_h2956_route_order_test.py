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
if __name__=="__main__":unittest.main()
