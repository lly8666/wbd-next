# One GitHub-hosted runner, one WSL guest and one mode. Only the test-owned
# vEthernet underlay, exact test ports and ActiveStore routes are touched.
$ErrorActionPreference = 'Stop'
$integrationBrowser = ($env:GITHUB_EVENT_NAME -eq 'push' -and $env:GITHUB_REF -eq 'refs/heads/experiment/m0-win-android-integration-h3085' -and
                       $env:WBD_H3085_BROWSER_UPLOAD -eq '1' -and $env:WBD_WL_NATIVE_OUTER_FAMILY -eq '4' -and
                       $env:WIN_PRODUCT_SOURCE -eq '0dcc8b0b4e0957bff367bed831cd64d398d15d7a' -and
                       $env:LINUX_BINARY_SRC -eq $env:WIN_PRODUCT_SOURCE -and $env:WBD_WL_BINARY_SOURCE -eq $env:WIN_PRODUCT_SOURCE)
$h3091Dns = ($env:GITHUB_EVENT_NAME -eq 'push' -and $env:GITHUB_REF -eq 'refs/heads/experiment/m0-win-android-integration-h3085' -and
             $env:WBD_H3091_DNS -eq '1' -and $env:WIN_PRODUCT_SOURCE -eq "677e795510e91f4d76f7972696860127c55d0932" -and
             $env:LINUX_BINARY_SRC -eq '0dcc8b0b4e0957bff367bed831cd64d398d15d7a' -and
             $env:WIN_PRODUCT_SOURCE -eq $env:WBD_WL_BINARY_SOURCE -and
             (($env:WBD_WL_NATIVE_OUTER_FAMILY -eq '4' -and $env:WBD_WL_PUBLIC_MODE -eq 'normal') -or
              ($env:WBD_WL_NATIVE_OUTER_FAMILY -eq '6' -and $env:WBD_WL_PUBLIC_MODE -eq 'auto')))
$browser = (($env:GITHUB_REF -eq 'refs/heads/experiment/m0-browser-upload-h3058' -or $integrationBrowser) -and
            $env:WBD_H3058_BROWSER_UPLOAD -eq '1' -and $env:WBD_WL_PUBLIC_MODE -eq 'fixed')
$cleanSmoke = ($env:GITHUB_REF -eq 'refs/heads/experiment/m0-browser-upload-h3058' -and
               $env:WBD_H3068_CLEAN_SMOKE -eq '1' -and $env:WBD_WL_PUBLIC_MODE -in @('normal','auto') -and
               !$env:WBD_OUTER_STRESS -and !$env:WBD_H3058_BROWSER_UPLOAD)
$captureSmoke=($env:GITHUB_REF -eq 'refs/heads/experiment/m0-browser-upload-h3058' -and
               $env:WBD_H3071_IPV6_CAPTURE -eq '1' -and !$env:WBD_OUTER_STRESS -and
               (($env:WIN_PRODUCT_SOURCE -eq $env:GITHUB_SHA -and $env:WBD_WL_PUBLIC_MODE -in @('normal','auto')) -or
                ($env:WBD_H3072_IPV6_MATRIX -eq '1' -and $env:WBD_WL_NATIVE_OUTER_FAMILY -eq '6' -and
                 $env:WIN_PRODUCT_SOURCE -eq '98d218939b8551631504777bf8966bc7ad86d361' -and
                 $env:WBD_WL_PUBLIC_MODE -in @('normal','fixed','auto','game2','game2-fec','game4','game4-fec'))))
$perfSmoke=($env:GITHUB_REF -eq 'refs/heads/experiment/m0-browser-upload-h3058' -and
            $env:WBD_H3072_IPV6_PERF -eq '1' -and $env:WBD_WL_NATIVE_OUTER_FAMILY -eq '6' -and
            $env:WIN_PRODUCT_SOURCE -eq '98d218939b8551631504777bf8966bc7ad86d361' -and
            (($env:WBD_WL_PUBLIC_MODE -eq 'normal' -and $env:WBD_OUTER_STRESS -eq 'clean') -or
             ($env:WBD_WL_PUBLIC_MODE -eq 'fixed' -and $env:WBD_OUTER_STRESS -eq 'ge20')))
$h3112SamePeer = ($env:WBD_H3112_TX_TURN -eq '1' -and
    $env:GITHUB_WORKFLOW -eq 'H3112 first-send lifetime native release and verification' -and
    $env:RUNNER_ENVIRONMENT -eq 'github-hosted' -and
    $env:WIN_PRODUCT_SOURCE -eq $env:WBD_H3112_BUILD_SOURCE -and $env:LINUX_BINARY_SRC -eq $env:WBD_H3112_BUILD_SOURCE)
$h3113Source = if ($env:WBD_H3113_BUILD_SOURCE) {$env:WBD_H3113_BUILD_SOURCE} else {$env:GITHUB_SHA}
$h3113SamePeer = ($env:WBD_H3113_STABILITY -eq '1' -and
    $env:GITHUB_WORKFLOW -eq 'H3113 P1 lifecycle' -and
    $env:RUNNER_ENVIRONMENT -eq 'github-hosted' -and
    $env:WIN_PRODUCT_SOURCE -eq $h3113Source -and $env:LINUX_BINARY_SRC -eq $h3113Source)
$h3115Peer = ($env:WBD_H3115_RESTART -eq '1' -and
    $env:GITHUB_WORKFLOW -eq 'H3115 Windows recovery and long DPI layout' -and
    $env:RUNNER_ENVIRONMENT -eq 'github-hosted' -and
    $env:WIN_PRODUCT_SOURCE -eq $env:GITHUB_SHA -and
    $env:LINUX_BINARY_SRC -eq '84111c2eaac58047eb2b5c2f2e9a86d089b8aefc')
$h3119Dns = ($env:WBD_H3119_DNS -in @('system','manual') -and
    $env:GITHUB_WORKFLOW -eq 'H3119 Windows split DNS live' -and
    $env:RUNNER_ENVIRONMENT -eq 'github-hosted' -and
    $env:WIN_PRODUCT_SOURCE -eq '00ab999e0cd198904ec4452f04864c7f42d1ae70' -and
    $env:LINUX_BINARY_SRC -eq '84111c2eaac58047eb2b5c2f2e9a86d089b8aefc' -and
    $env:WBD_WL_NATIVE_OUTER_FAMILY -eq '4' -and $env:WBD_WL_PUBLIC_MODE -eq 'normal')
$clientUplink = ($env:WBD_H3111_UPLINK -eq '1' -and $env:GITHUB_REF -eq 'refs/heads/experiment/m0-win-android-integration-h3085' -and
    $env:GITHUB_EVENT_NAME -eq 'push' -and $env:WIN_PRODUCT_SOURCE -match '^[a-f0-9]{40}$' -and
    $env:WIN_PRODUCT_SOURCE -eq $env:WBD_WL_BINARY_SOURCE -and ($env:LINUX_BINARY_SRC -eq '0dcc8b0b4e0957bff367bed831cd64d398d15d7a' -or $h3112SamePeer -or $h3113SamePeer -or $h3115Peer -or $h3119Dns) -and
    (("$($env:WBD_WL_NATIVE_OUTER_FAMILY)/$($env:WBD_WL_PUBLIC_MODE)") -in @('4/normal','4/fixed','6/game2','6/game4-fec')) -and !$env:WBD_OUTER_STRESS)
$h3287QoS = ($env:GITHUB_REF -eq 'refs/heads/experiment/h3289-game-rx-win-pair' -and
    $env:RUNNER_ENVIRONMENT -eq 'github-hosted' -and $env:WBD_OUTER_WIN_STARVATION -eq '1' -and
    $env:WBD_OUTER_QOS_REPLAY -eq '51958589726' -and $env:WBD_WL_NATIVE_OUTER_FAMILY -eq '6' -and
    $env:WBD_WL_PUBLIC_MODE -eq 'game4-fec' -and
    $env:WBD_M0_RX_PACKET_STATS -eq '1' -and $env:WBD_H3289_GAME_RX_BATCH -in @('0','1') -and
    $env:WIN_PRODUCT_SOURCE -eq '3f55da5a1a6f9b73e65ae6e6cf38f9aefeec72f1' -and
    $env:LINUX_BINARY_SRC -eq '65176c94c210ff2d84b5d3f2abd466d057c00465' -and $env:WBD_WL_BINARY_SOURCE -eq $env:WIN_PRODUCT_SOURCE)
if ($env:GITHUB_ACTIONS -ne 'true' -or ($env:GITHUB_REF -ne 'refs/heads/experiment/m0-dual-rust-tcp' -and -not ($browser -or $cleanSmoke -or $captureSmoke -or $perfSmoke -or $h3091Dns -or $clientUplink -or $h3287QoS))) {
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
if ($clientUplink) {
    $env:WBD_H3111_TEST_GUID=([guid]$nic[0].InterfaceGuid).ToString('D')
    $env:WBD_H3111_TEST_IFINDEX=[string]$index
}

$host4 = @(Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $index | Where-Object { $_.IPAddress -notmatch '^169\.254\.' })
$creator = @(Get-NetFirewallHyperVVMCreator | Where-Object { $_.FriendlyName -eq 'WSL' })
if ($host4.Count -ne 1 -or $creator.Count -ne 1) { throw 'WSL test endpoints ambiguous' }
$env:WBD_OUTER_GUEST4 = $guestIP
$env:WBD_OUTER_HOST4 = [string]$host4[0].IPAddress
$env:WBD_WL_PUBLIC_MODES = $env:WBD_WL_PUBLIC_MODE
if($env:WBD_H3072_IPV6_MATRIX -eq '1' -or $clientUplink -or $h3287QoS){
    switch($env:WBD_WL_PUBLIC_MODE){
        'game2' { $env:WBD_M0_ARCH_WIN_GAME='w1q-off'; $env:WBD_WL_GAME2_W1Q_OFF='1' }
        'game2-fec' { $env:WBD_M0_ARCH_WIN_GAME='w1q'; $env:WBD_WL_GAME2_FIXED6_MANUAL_LEASE='1'; $env:WBD_WL_GAME2_FIXED6_NATIVE_ORIGIN_TCP='1' }
        'game4' { $env:WBD_M0_ARCH_WIN_GAME='w1q-game4-off'; $env:WBD_WL_GAME4_W1Q_OFF='1' }
        'game4-fec' { $env:WBD_M0_ARCH_WIN_GAME='w1q-game4'; $env:WBD_WL_GAME4_FIXED6_NATIVE_ORIGIN_TCP='1' }
    }
}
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
$ownedWebExit = $false
$ownedH3091Route = $false
$ownedH3091DNS = @()
$ownedH3119Config = $false
function Get-WbdTestDefaultRoute {
    Get-NetRoute -PolicyStore ActiveStore |
        Where-Object { $_.DestinationPrefix -in @('0.0.0.0/0','::/0') } |
        ForEach-Object { "$($_.DestinationPrefix)|$($_.InterfaceIndex)|$($_.NextHop)|$($_.RouteMetric)" } |
        Sort-Object
}
if ($clientUplink) { $baselineDefault = @(Get-WbdTestDefaultRoute) -join "`n" }
try {
    if ($version -eq '6') {
        $hostIP = 'fd42:b0d:81::1'
        $gateway = 'fd42:b0d:81::2'
        $serverIP = 'fd42:b0d:82::2'
        $prefix = $serverIP + '/128'
        # The lab supplies only the remote test prefix. The product owns
        # its exact /128 peer route; do not add an OS-wide IPv6 default.
        if ($clientUplink) { $prefix = 'fd42:b0d:82::/64' }
        if ($captureSmoke -or $perfSmoke -or $h3091Dns) {
            $prefix = '::/0'
            if (Get-NetRoute -AddressFamily IPv6 -DestinationPrefix $prefix -PolicyStore ActiveStore -ErrorAction SilentlyContinue) {
                throw 'isolated probe requires no existing IPv6 default route'
            }
        }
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
    if ($env:WBD_H3086_BOUND_IF) {
        if (-not $integrationBrowser -or !$env:WBD_H3086_SPEEDTEST_GROUP -or $version -ne '4' -or $env:WBD_WL_PUBLIC_MODE -ne 'fixed') {
            throw 'public web fixture exit is scoped to the owned Windows Fixed6 Actions test'
        }
        New-NetFirewallRule -Name ($name+'-web-exit') -DisplayName ($name+'-web-exit') -Direction Inbound -Action Allow -Protocol TCP -LocalAddress $hostIP -RemoteAddress $serverIP -LocalPort '46053' -InterfaceAlias $nic[0].Name | Out-Null
        $ownedWebExit = $true
    }
    $ports = @(41031..41158 | ForEach-Object { [string]$_ })
    New-NetFirewallHyperVRule -Name $name -DisplayName $name -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol TCP -LocalAddresses $serverIP -RemoteAddresses $hostIP -LocalPorts @('443') -RemotePorts $ports | Out-Null
    if ($h3287QoS) {
        New-NetFirewallHyperVRule -Name ($name+'-voice-direct') -DisplayName ($name+'-voice-direct') -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol UDP -LocalAddresses $serverIP -RemoteAddresses $hostIP -LocalPorts @('45933') | Out-Null
    }
    if (($captureSmoke -or $h3091Dns) -and $version -eq '6') {
        foreach ($proto in @('TCP','UDP')) {
            New-NetFirewallHyperVRule -Name ($name+'-capture-'+$proto) -DisplayName ($name+'-capture-'+$proto) -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol $proto -LocalAddresses 'fd42:b0d:82::3' -RemoteAddresses $hostIP -LocalPorts @('47063') | Out-Null
        }
    }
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
    if ($h3091Dns -or $h3119Dns) {
        $dnsPrefix = '192.0.2.0/24'
        if (Get-NetRoute -AddressFamily IPv4 -DestinationPrefix $dnsPrefix -PolicyStore ActiveStore -ErrorAction SilentlyContinue) {
            throw 'isolated dedicated DNS test requires its own unused route'
        }
        New-NetRoute -DestinationPrefix $dnsPrefix -InterfaceIndex $index -NextHop $guestIP -PolicyStore ActiveStore | Out-Null
        $ownedH3091Route = $true
        $dnsAddresses = if ($h3119Dns) {@('192.0.2.153','192.0.2.154')} else {@('192.0.2.153')}
        foreach ($proto in @('TCP','UDP')) {
            $ruleKey = $name+'-dns-lab-'+$proto
            New-NetFirewallHyperVRule -Name $ruleKey -DisplayName $ruleKey -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol $proto -LocalAddresses $dnsAddresses -RemoteAddresses $env:WBD_OUTER_HOST4 -LocalPorts @('53') | Out-Null
            $ownedH3091DNS += $ruleKey
        }
    }
    if ($h3119Dns) {
        # The runner-owned WSL vEthernet starts without a static IPv4 DNS.
        # Do not override a pre-existing static configuration.
        $guid = ([guid]$nic[0].InterfaceGuid).ToString('B')
        $reg = "HKLM:\SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces\$guid"
        $static = (Get-ItemProperty -Path $reg -Name NameServer -ErrorAction SilentlyContinue).NameServer
        if ($static) { throw 'DNS fixture requires an automatic IPv4 DNS setting on the WSL adapter' }
        $dnsBefore = (Get-DnsClientServerAddress -InterfaceIndex $index -AddressFamily IPv4).ServerAddresses -join ','
        $ownedH3119Config = $true
        & netsh.exe interface ipv4 set dnsservers "name=$index" source=static address=192.0.2.153 validate=no
        if ($LASTEXITCODE -ne 0) { throw 'isolated WSL adapter DNS setup failed' }
    }
    $appPeer = if ($h3119Dns) {'203.0.113.77'} else {'10.66.0.1'}
    New-NetFirewallRule -Name ($name+'-tcp') -DisplayName ($name+'-tcp') -Direction Inbound -Action Allow -Protocol TCP -LocalAddress 10.66.0.2 -RemoteAddress $appPeer -LocalPort @('45902','45912') | Out-Null
    New-NetFirewallRule -Name ($name+'-udp') -DisplayName ($name+'-udp') -Direction Inbound -Action Allow -Protocol UDP -LocalAddress 10.66.0.2 -RemoteAddress $appPeer -LocalPort @('45901','45911') | Out-Null
    Get-NetRoute -DestinationPrefix $prefix -InterfaceIndex $index -PolicyStore ActiveStore | Select-Object InterfaceIndex,DestinationPrefix,NextHop | ConvertTo-Json | Set-Content result/outer-route.json
    python -u tools/m0_outer_windows.py
    if ($LASTEXITCODE -ne 0) { throw 'original Windows / WSL native outer exchange failed' }
} finally {
    if ($ownedH3119Config) {
        & netsh.exe interface ipv4 set dnsservers "name=$index" source=dhcp
        $restored = ($LASTEXITCODE -eq 0 -and
            ((Get-DnsClientServerAddress -InterfaceIndex $index -AddressFamily IPv4).ServerAddresses -join ',') -ceq $dnsBefore)
        [ordered]@{restored=$restored;interface_index=$index;mode=$env:WBD_H3119_DNS} |
            ConvertTo-Json | Set-Content result/h3111-evidence/h3119-fixture-dns-restored.json
    }
    foreach ($ruleKey in $ownedH3091DNS) { Remove-NetFirewallHyperVRule -Name $ruleKey -ErrorAction SilentlyContinue }
    if ($ownedH3091Route) { Remove-NetRoute -DestinationPrefix $dnsPrefix -InterfaceIndex $index -NextHop $guestIP -PolicyStore ActiveStore -Confirm:$false }
    if ($ownedRoute) { Remove-NetRoute -DestinationPrefix $prefix -InterfaceIndex $index -NextHop $gateway -PolicyStore ActiveStore -Confirm:$false }
    if ($ownedAddr) { Remove-NetIPAddress -IPAddress $hostIP -InterfaceIndex $index -PolicyStore ActiveStore -Confirm:$false }
    if ($ownedDns) { Remove-NetFirewallHyperVRule -Name ($name+'-dns') -ErrorAction SilentlyContinue }
    if ($ownedWebExit) { Remove-NetFirewallRule -Name ($name+'-web-exit') -ErrorAction SilentlyContinue }
    foreach($rule in @($name,($name+'-capture-TCP'),($name+'-capture-UDP'),($name+'-voice-direct'))){Remove-NetFirewallHyperVRule -Name $rule -ErrorAction SilentlyContinue}
    Remove-NetFirewallRule -Name ($name+'-tcp'),($name+'-udp') -ErrorAction SilentlyContinue
}
if ($ownedH3119Config -and !$restored) {throw "WSL fixture IPv4 DNS restore failed"}
if ($clientUplink) {
    $afterDefault = @(Get-WbdTestDefaultRoute) -join "`n"
    $exactPeer = if ($version -eq '6') { "$serverIP/128" } else { "$serverIP/32" }
    $remaining = @(Get-NetAdapter -IncludeHidden | Where-Object { $_.InterfaceIndex -eq $index -and $_.Status -eq 'Up' })
    $proof = [ordered]@{
        default_routes_unchanged = ($baselineDefault -ceq $afterDefault)
        lab_route_removed = !(Get-NetRoute -DestinationPrefix $prefix,$exactPeer -InterfaceIndex $index -PolicyStore ActiveStore -ErrorAction SilentlyContinue)
        windows_tun_address_removed = !(Get-NetIPAddress -IPAddress '10.66.0.2' -ErrorAction SilentlyContinue)
        wsl_vethernet_remains = ($remaining.Count -eq 1 -and ([guid]$remaining[0].InterfaceGuid).ToString('D') -eq $env:WBD_H3111_TEST_GUID)
    }
    $proof | ConvertTo-Json | Set-Content result/h3111-evidence/cleanup.json
    if ($proof.Values -contains $false) { throw 'selected uplink lab or native Stop left a route/address change' }
}
