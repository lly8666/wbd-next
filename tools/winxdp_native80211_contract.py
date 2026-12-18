"""Offline framing contract test: no capture, drivers, packet sockets or sends."""
from enum import Enum
import unittest

class Frame(Enum):
    ETHERNET = "ethernet"
    DOT11_LLC = "dot11-llc"
    UNSUPPORTED = "unsupported"

def classify(data, medium):
    # Caller must establish the binding medium; never auto-infer from bytes.
    if medium == "802.3":
        if len(data) < 14 or int.from_bytes(data[12:14], "big") not in (0x0800, 0x0806, 0x86DD):
            return Frame.UNSUPPORTED
        return Frame.ETHERNET
    if medium != "native-802.11" or len(data) < 32:
        return Frame.UNSUPPORTED
    fc = int.from_bytes(data[:2], "little")
    if (fc & 0xFF) != 0x08 or (fc & 0xC700) != 0x0200 or data[22] & 15:
        # Deliberately only basic unprotected infrastructure receive data,
        # FromDS set; do not silently accept QoS, aggregates, fragments,
        # encrypted, WDS, management, controls, or HT extensions.
        return Frame.UNSUPPORTED
    if data[24:30] != bytes.fromhex("aa aa 03 00 00 00"):
        return Frame.UNSUPPORTED
    if int.from_bytes(data[30:32], "big") not in (0x0800, 0x0806, 0x86DD):
        return Frame.UNSUPPORTED
    return Frame.DOT11_LLC

class ContractTest(unittest.TestCase):
    def test_media_and_protocol(self):
        for proto in (0x0800, 0x0806, 0x86DD):
            eth = bytes(12) + proto.to_bytes(2, "big")
            wlan = bytes.fromhex("08 02") + bytes(22) + bytes.fromhex("aa aa 03 00 00 00") + proto.to_bytes(2, "big")
            self.assertEqual(classify(eth, "802.3"), Frame.ETHERNET)
            self.assertEqual(classify(wlan, "native-802.11"), Frame.DOT11_LLC)
            self.assertEqual(classify(wlan, "802.3"), Frame.UNSUPPORTED)
            self.assertEqual(classify(eth, "native-802.11"), Frame.UNSUPPORTED)
    def test_unsupported_does_not_fall_back(self):
        tail = bytes(22) + bytes.fromhex("aa aa 03 00 00 00 08 00")
        for fc in (b"\x88\x02", b"\x08\x42", b"\x08\x03", b"\x08\x06", b"\x00\x02"):
            self.assertEqual(classify(fc + tail, "native-802.11"), Frame.UNSUPPORTED)
        self.assertEqual(classify(b"\x08\x02"+tail[:-1], "native-802.11"), Frame.UNSUPPORTED)

if __name__ == "__main__":
    unittest.main()

