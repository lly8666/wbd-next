"""H1938 historical business relay retired by H2760; DNS accept ownership remains."""
import pathlib
import unittest
R=pathlib.Path(__file__).resolve().parents[1]
class DnsOnlyListener(unittest.TestCase):
 def test_legacy_business_relay_is_not_a_live_alternative(self):
  s=(R/"crates/wbd-engine/src/v4_windows_native_tcp_direct.rs").read_text()
  for token in ("business_direct:bool","TcpPhase::Relaying","schedule_connected_first_relay_tick","relay_needs_continuation","PhysicalTcpSocket::start"):
   self.assertNotIn(token,s)
 def test_dns_listener_retains_bounded_owned_accept(self):
  s=(R/"crates/wbd-engine/src/v4_windows_native_tcp_direct.rs").read_text()
  self.assertIn("DirectTcpNat::new_dns(",s)
  self.assertIn("let accepting=self.accept_armed&&!self.dns_pending.is_empty();",s)
  self.assertIn("for turn in 0..MAX_QUANTUM{",s)
  self.assertIn("if self.dns_pending.remove(&entry.proxy_port).is_none(){continue}",s)
  self.assertIn("ClientDnsTcp::new(stream,now_ms)",s)
if __name__=="__main__":unittest.main()
