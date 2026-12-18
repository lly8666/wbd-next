"""Check the audited scope of the source diff, not a physical-NIC test."""
import pathlib, re, sys
s = pathlib.Path(sys.argv[1]).read_text()
caps, params = "OID_GEN_RECEIVE_SCALE_CAPABILITIES", "OID_GEN_RECEIVE_SCALE_PARAMETERS"
body = s.split("XdpGenericRssInitialize(", 1)[1].split("XdpGenericRssCleanupQueues(", 1)[0]
assert body.count(caps) == 1 and body.count(params) == 2
assert body.count("XdpGenericRssQueryUnsupported(Status)") == 3
for oid in (caps, params):
    for block in body.split(oid)[1:]:
        assert "XdpGenericRssQueryUnsupported(Status)" in block[:550]
pred = s.split("XdpGenericRssQueryUnsupported(", 1)[1].split("}", 1)[0]
recognized = set(re.findall(r"Status == (?:\(NTSTATUS\))?(\w+)", pred))
assert recognized == {"STATUS_NOT_SUPPORTED", "NDIS_STATUS_INVALID_OID", "STATUS_NDIS_INVALID_OID"}, recognized
assert "ULONG QueueCount;" in body and "QueueCount = 1;" in body
assert "Entry->QueueIndex = 0;" in body
assert "XdpGenericRssCleanup(Generic);" in body
print("3 optional query sites, 3 allowed statuses; unrelated statuses retain existing error path")

