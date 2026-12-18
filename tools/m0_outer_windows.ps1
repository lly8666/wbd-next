# One GitHub-hosted runner, one WSL guest and one mode. Only the test-owned
# vEthernet underlay, exact test ports and ActiveStore routes are touched.
$ErrorActionPreference = 'Stop'
$audit = $env:WBD_OUTER_IPV6_AUDIT -eq '1'
$auditBranch = 'refs/heads/experiment/m0-win-ipv6-audit-0553189d'
if ($env:GITHUB_ACTIONS -ne 'true' -or
    ($audit -and ($env:GITHUB_REF -ne $auditBranch -or $env:WIN_PRODUCT_SOURCE -ne '0553189ddd90cdbaa3247df671a9f75bf8879e06')) -or
    (!$audit -and $env:GITHUB_REF -ne 'refs/heads/experiment/m0-dual-rust-tcp')) {
    throw 'native outer smoke is scoped to the experiment runner'
}
$version = $env:WBD_WL_NATIVE_OUTER_FAMILY
if ($version -notin @('4','6')) { throw 'unrecognized outer address family' }
$guestText = (& python tools/m0_wl_windows_bounded_cmd.py 25 wsl.exe -d Ubuntu -u root -- ip -4 -o addr show dev eth0 | Out-String)
$guestIP = [regex]::Match($guestText,'\binet\s+(\d{1,3}(?:\.\d{1,3}){3})/').Groups[1].Value
if (!$guestIP) { throw 'WSL guest address absent' }
$nic = @(Get-NetAdapter -IncludeHidden | Where-Object { $_.Name -match '^vEthernet \(WSL' -and $_.Status -eq 'Up' })
if ($nic.Count -ne 1) { throw 'WSL adapter ambiguous' }
$index = $nic[0].InterfaceIndex
$host4 = @(Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $index | Where-Object { $_.IPAddress -notmatch '^169\.254\.' })
$creator = @(Get-NetFirewallHyperVVMCreator | Where-Object { $_.FriendlyName -eq 'WSL' })
if ($host4.Count -ne 1 -or $creator.Count -ne 1) { throw 'WSL test endpoints ambiguous' }
$env:WBD_OUTER_GUEST4 = $guestIP
$env:WBD_OUTER_HOST4 = [string]$host4[0].IPAddress
$env:WBD_WL_PUBLIC_MODES = $env:WBD_WL_PUBLIC_MODE
$name = 'WBD-outer-' + $env:GITHUB_RUN_ID
$hostIP = $env:WBD_OUTER_HOST4
$serverIP = '10.248.82.2'
$gateway = $guestIP
# H2975: bootstrap the actual router.configure /30, leaving the exact
# peer /32 exclusively to the product's authenticated route WAL.
$prefix = '10.248.82.0/30'
$ownedAddr = $false
$ownedRoute = $false
$ownedDns = $false
$auditAddr = 'fd42:b0d:82::3'
$auditPrefix = $auditAddr + '/128'
$ownedAuditRoute = $false
try {
    if ($version -eq '6') {
        $hostIP = 'fd42:b0d:81::1'
        $gateway = 'fd42:b0d:81::2'
        $serverIP = 'fd42:b0d:82::2'
        $prefix = $serverIP + '/128'
        New-NetIPAddress -AddressFamily IPv6 -InterfaceIndex $index -IPAddress $hostIP -PrefixLength 64 -PolicyStore ActiveStore | Out-Null
        $ownedAddr = $true
        for ($i = 0; $i -lt 40; $i++) {
            $addr = Get-NetIPAddress -InterfaceIndex $index -IPAddress $hostIP -PolicyStore ActiveStore
            if ($addr.AddressState -eq 'Preferred') { break }
            Start-Sleep -Milliseconds 250
        }
        if ($addr.AddressState -ne 'Preferred') { throw 'WSL vEthernet IPv6 did not become preferred' }
    }
    New-NetRoute -DestinationPrefix $prefix -InterfaceIndex $index -NextHop $gateway -PolicyStore ActiveStore | Out-Null
    $ownedRoute = $true
    if ($audit) {
        if ($version -ne '6' -or $env:WBD_WL_PUBLIC_MODE -ne 'normal') { throw 'H3048 one IPv6 Normal scene only' }
        if (@(Get-NetRoute -DestinationPrefix $auditPrefix -PolicyStore ActiveStore -ErrorAction SilentlyContinue).Count) {
            throw 'H3048 candidate found a foreign route'
        }
        $env:WBD_OUTER_AUDIT_IFINDEX = [string]$index
        New-NetRoute -DestinationPrefix $auditPrefix -InterfaceIndex $index -NextHop $gateway -PolicyStore ActiveStore | Out-Null
        $ownedAuditRoute = $true
        New-NetFirewallHyperVRule -Name ($name+'-audit-udp') -DisplayName ($name+'-audit-udp') -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol UDP -LocalAddresses $auditAddr -RemoteAddresses $hostIP -LocalPorts @('46061','46062','46063') | Out-Null
        New-NetFirewallHyperVRule -Name ($name+'-audit-tcp') -DisplayName ($name+'-audit-tcp') -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol TCP -LocalAddresses $auditAddr -RemoteAddresses $hostIP -LocalPorts @('46071','46072','46073') | Out-Null
    }
    $ports = @(41031..41158 | ForEach-Object { [string]$_ })
    New-NetFirewallHyperVRule -Name $name -DisplayName $name -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol TCP -LocalAddresses $serverIP -RemoteAddresses $hostIP -LocalPorts @('443') -RemotePorts $ports | Out-Null
    if ($env:WBD_WL_PUBLIC_MODE -eq 'auto') {
        New-NetFirewallHyperVRule -Name ($name+'-dns') -DisplayName ($name+'-dns') -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol UDP -LocalAddresses $guestIP -RemoteAddresses $env:WBD_OUTER_HOST4 -LocalPorts @('53') | Out-Null
        $ownedDns = $true
        # Only the directly attached IPv4 dns.direct resolver has WSL's
        # host-self SendARP ambiguity. Supply the original exact H2929
        # four-field attestation read back from this runner. Do not write a
        # static neighbor or override NDP for the selected IPv6 endpoint.
        if ($version -ne '6') { throw 'expected an IPv6 Auto association' }
        $guestLink = (& python tools/m0_wl_windows_bounded_cmd.py 25 wsl.exe -d Ubuntu -u root -- ip -j link show dev eth0 | ConvertFrom-Json)
        if ($LASTEXITCODE -ne 0) { throw 'WSL DNS Ethernet identity unavailable' }
        $mac = [string]$guestLink.address
        if ($mac -notmatch '^(?:[0-9a-f]{2}:){5}[0-9a-f]{2}$' -or $mac -eq ([string]$nic[0].MacAddress).Replace('-',':')) {
            throw 'WSL DNS authority did not have its own Ethernet identity'
        }
        $env:WBD_PLAN024_NATIVE_VERIFIED_GUEST_MAC = $mac
        $env:WBD_PLAN024_NATIVE_VERIFIED_GUEST_IP4 = $guestIP
        $env:WBD_PLAN024_NATIVE_VERIFIED_HOST_IP4 = $env:WBD_OUTER_HOST4
        $env:WBD_PLAN024_NATIVE_VERIFIED_IFINDEX = [string]$index
        Write-Output "OUTER_DNS_WSL_IDENTITY ifindex=$index resolver4=$guestIP verified_eth0=1 static_neighbors=0"
    }
    New-NetFirewallRule -Name ($name+'-tcp') -DisplayName ($name+'-tcp') -Direction Inbound -Action Allow -Protocol TCP -LocalAddress 10.66.0.2 -RemoteAddress 10.66.0.1 -LocalPort @('45902','45912') | Out-Null
    New-NetFirewallRule -Name ($name+'-udp') -DisplayName ($name+'-udp') -Direction Inbound -Action Allow -Protocol UDP -LocalAddress 10.66.0.2 -RemoteAddress 10.66.0.1 -LocalPort @('45901','45911') | Out-Null
    Get-NetRoute -DestinationPrefix $prefix -InterfaceIndex $index -PolicyStore ActiveStore | Select-Object InterfaceIndex,DestinationPrefix,NextHop | ConvertTo-Json | Set-Content result/outer-route.json
    python -u tools/m0_outer_windows.py
    if ($LASTEXITCODE -ne 0) { throw 'original Windows / WSL native outer exchange failed' }
} finally {
    if ($ownedAuditRoute) {
        Remove-NetRoute -DestinationPrefix $auditPrefix -InterfaceIndex $index -NextHop $gateway -PolicyStore ActiveStore -Confirm:$false
        foreach ($auditRule in @($name+'-audit-udp'; $name+'-audit-tcp')) {
            Remove-NetFirewallHyperVRule -Name $auditRule -ErrorAction SilentlyContinue
        }
    }
    if ($ownedRoute) { Remove-NetRoute -DestinationPrefix $prefix -InterfaceIndex $index -NextHop $gateway -PolicyStore ActiveStore -Confirm:$false }
    if ($ownedAddr) { Remove-NetIPAddress -IPAddress $hostIP -InterfaceIndex $index -PolicyStore ActiveStore -Confirm:$false }
    if ($ownedDns) { Remove-NetFirewallHyperVRule -Name ($name+'-dns') -ErrorAction SilentlyContinue }
    Remove-NetFirewallHyperVRule -Name $name -ErrorAction SilentlyContinue
    Remove-NetFirewallRule -Name ($name+'-tcp'),($name+'-udp') -ErrorAction SilentlyContinue
}

if ($audit) {
    if (@(Get-NetRoute -DestinationPrefix $auditPrefix -PolicyStore ActiveStore -ErrorAction SilentlyContinue).Count -or
        @(Get-NetIPAddress -IPAddress $hostIP -InterfaceIndex $index -PolicyStore ActiveStore -ErrorAction SilentlyContinue).Count -or
        @(Get-NetFirewallHyperVRule -Name ($name+'-audit-udp') -ErrorAction SilentlyContinue).Count -or
        @(Get-NetFirewallHyperVRule -Name ($name+'-audit-tcp') -ErrorAction SilentlyContinue).Count) {
        throw 'H3048 exact owned IPv6 fixture left Windows residue'
    }
    [ordered]@{source_sha=$env:WIN_PRODUCT_SOURCE; harness_sha=$env:GITHUB_SHA; destination=$auditPrefix; windows_route_and_address_remaining=0; hyperv_rules_remaining=0} |
        ConvertTo-Json | Set-Content result/h3048-owned-cleanup.json
}
