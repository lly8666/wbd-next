# H3054: WinXDP Native 802.11 framing qualification
Scope: isolated experiment; no Windows product, installer, driver, protocol or host configuration change.

- Observed: affected AX200 reports NDIS 6.60 and logical/physical Native 802.11. Stock XDP 1.4 TX socket creation and UMEM succeed; Generic queue 0 TX bind fails. This does not establish the exact NTSTATUS or what bytes/metadata the miniport delivers at the proposed attachment level.
- Stock XDP v1.4 filter attach accepts NdisMedium802_3 only: https://github.com/microsoft/xdp-for-windows/blob/v1.4.0/src/xdplwf/bind.c#L154-L159
- Windows media contract: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/ntddndis/ne-ntddndis-_ndis_medium
- Microsoft Native 802.11 TX context: https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/windot11/ns-windot11-dot11_extsta_send_context . 802.11 native frame delivery and the TX metadata contract must be established on the target driver; bypassing attach is not an implementation.
- Offline harness: python tools/winxdp_native80211_contract.py. Synthetic framing cases only. It has no capture, packet transmission, kernel access, or speculative fallback. Its basic plain infrastructure LLC fixture is not evidence that this AX200 provides such frames and is not a supported policy to drop normal wireless traffic.
- Next engineering gate: an approved isolated physical AX200 test host with matching driver plus a supported, signed capture/observer at the NDIS attachment level. Measure counts/classification and metadata presence only on known local IPv4/IPv6/ARP traffic; collect no payload, addresses, or credentials. Separately verify TX envelope/metadata requirements with the documented interface; do not experimentally send raw frames on the user's network. If it exposes 802.3 at a valid binding use the regular Generic path there. If it actually exposes native frames, a media-aware Generic RX and supported TX interface are needed; only then design and test interoperability and resource ownership. Wi-Fi association/authentication remain with Windows and the vendor miniport.
- Limitations: no AX200 or matching Insider host in available controlled environment; no approved development driver signing path verified. CI could validate synthetic behavior/build mechanics only. No new working driver, claim of Wi-Fi support, or user install is implied.


## Built-in observer and stock build boundary

A local inventory-only check is possible without installing a driver or starting a capture:

    Get-AuthenticodeSignature (Get-Command pktmon.exe).Source | Select-Object Status
    pktmon status
    pktmon list --all

On the available 26100 LTSC host, PktMon has a valid Authenticode signature. That host does not have the target AX200/28020 combination. Do not collect on the user's active network.

For an authorized isolated physical AX200 bench: use only an owned AP plus owned IPv4/IPv6 peer and short known-size traffic. Identify AX200 component and the attachment side before collecting. Microsoft PktMon records snapshots with component IDs; correlate duplicate snapshots by PktGroupId and PktNumber and use the original raw link-type/header information. Confirm the component label and direction correspond to a miniport-side observation; a framing view from another edge or a converted Wireshark display is not evidence about the candidate NDIS binding. Only report counts, frame classification and stage, not raw packets, AP identity or addresses. If PktMon cannot show that edge or the raw media, the result is inconclusive. Even a correct snapshot does not establish the NET_BUFFER_LIST out-of-band send metadata or TX permissions. Ordinary NDIS ETW lifecycle events and WPP binding/status tracing do not replace that evidence.

- PktMon component/sequence documentation: https://learn.microsoft.com/en-us/windows-server/networking/technologies/pktmon/pktmon-syntax
- Exact official upstream x64 Release build of v1.4.0 commit d372b52577a724e04fa4c06acb90bbfa4719fc25: https://github.com/microsoft/xdp-for-windows/actions/runs/46349353297/job/141619040767
- The official v1.4 build workflow uses a WDK/MSBuild environment and test-sign mode; this build receipt does not establish our own trusted signing. Attestation and production distribution requirements differ: https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation and https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/driver-signing-offerings .

