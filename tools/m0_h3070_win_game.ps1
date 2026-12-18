# Only an isolated Windows Actions runner with a fresh owned WSL peer.
$ErrorActionPreference='Stop'
$mode=$env:WBD_WL_PUBLIC_MODE
$source=if($env:WBD_H3070_FROZEN_PRODUCT){$env:WBD_H3070_FROZEN_PRODUCT}else{$env:GITHUB_SHA}
if($env:WBD_H3070_FROZEN_PRODUCT -and $source -ne 'ea3ec716a3e4d1fa88220af363a9ae5468a71359'){throw 'unrecognized frozen H3070 candidate'}
if($env:GITHUB_ACTIONS -ne 'true' -or $env:GITHUB_REF -ne 'refs/heads/experiment/m0-browser-upload-h3058' -or
   $env:WBD_H3070_GAME_DEFAULT -ne '1' -or $mode -notin @('game2-fec','game4-fec') -or
   $env:WIN_PRODUCT_SOURCE -ne $source -or $env:LINUX_BINARY_SRC -ne $source){
  throw 'H3070 isolated exact-source Game scope required'
}
$n=if($mode -eq 'game4-fec'){4}else{2}
$env:WBD_WL_PUBLIC_MODES=$mode
$env:WBD_M0_ARCH_WIN_GAME=if($n -eq 4){'w1q-game4'}else{'w1q'}
$env:WBD_WL_GAME2_FIXED6_MANUAL_LEASE='1'
$env:WBD_WL_GAME2_FIXED6_NATIVE_ORIGIN_TCP='1'
$env:WBD_WL_GAME4_FIXED6_NATIVE_ORIGIN_TCP='1'
foreach($k in @('LINUX_COPY','ROUTED_GE20','ROUTED_GE20_UP')){Set-Item "Env:WBD_WL_GAME${n}_$k" '1'}
Set-Item "Env:WBD_WL_GAME${n}_L4_BULK_DIR" 'up'
Remove-Item Env:WBD_WL_NATIVE_OUTER_FAMILY -ErrorAction SilentlyContinue
$nic=@(Get-NetAdapter -IncludeHidden | Where-Object {$_.Name -match '^vEthernet \(WSL' -and $_.Status -eq 'Up'})
if($nic.Count -ne 1){throw 'WSL adapter ambiguous'}
$hosts=@(Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $nic[0].InterfaceIndex | Where-Object {$_.IPAddress -notmatch '^169\.254\.'})
$creator=@(Get-NetFirewallHyperVVMCreator | Where-Object {$_.FriendlyName -eq 'WSL'})
if($hosts.Count -ne 1 -or $creator.Count -ne 1){throw 'WSL topology ambiguous'}
$hostIP=[string]$hosts[0].IPAddress
$addr=(& python tools/m0_wl_windows_bounded_cmd.py 25 wsl.exe -d Ubuntu -u root -- ip -4 -o addr show dev eth0 | Out-String)
$guestIP=[regex]::Match($addr,'\binet\s+(\d{1,3}(?:\.\d{1,3}){3})/').Groups[1].Value
if(!$guestIP){throw 'WSL address unavailable'}
$env:WBD_PLAN024_NATIVE_VERIFIED_HOST_IP4=$hostIP
$env:WBD_PLAN024_NATIVE_VERIFIED_GUEST_IP4=$guestIP
$env:WBD_PLAN024_NATIVE_VERIFIED_IFINDEX=[string]$nic[0].InterfaceIndex
$env:WBD_W3_ROUTED_PEER='10.248.82.2'
$env:WBD_W3_ROUTED_GATEWAY=$guestIP
$name='WBD-H3070-'+$env:GITHUB_RUN_ID
$prefix='10.248.82.0/30'
if(Get-NetRoute -DestinationPrefix $prefix -ErrorAction SilentlyContinue){throw 'foreign fixture prefix'}
$route=$false
try {
  New-NetRoute -DestinationPrefix $prefix -InterfaceIndex $nic[0].InterfaceIndex -NextHop $guestIP -PolicyStore ActiveStore | Out-Null
  $route=$true
  $ports=@(41031..41094 | ForEach-Object {[string]$_})
  New-NetFirewallHyperVRule -Name $name -DisplayName $name -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol TCP -LocalAddresses $env:WBD_W3_ROUTED_PEER -RemoteAddresses $hostIP -LocalPorts @('443') -RemotePorts $ports | Out-Null
  foreach($proto in @('TCP','UDP')){
    New-NetFirewallRule -Name "$name-$proto" -DisplayName "$name-$proto" -Direction Inbound -Action Allow -Protocol $proto -LocalAddress 10.66.0.2 -RemoteAddress 10.66.0.1 -LocalPort @('45901','45902','45903','5202') | Out-Null
  }
  python -u tools/m0_wl_public_modes_e2e.py
  if($LASTEXITCODE -ne 0){throw "$mode did not pass real business"}
  $r=Get-Content "result/wl-public/${mode}-report.json" -Raw | ConvertFrom-Json
  $up=$r.PSObject.Properties["game${n}_native_up"].Value
  $stop=$r.PSObject.Properties["game${n}_router_cleanup"].Value
  $log=Get-Content result/wl-public/client.log -Raw
  $fec=[regex]::Match($log,"WBD_GAME_FEC_PIPELINE_STOP depth=\d+ lanes=$n peak_flights=\d+ source_offered=\d+ repair_copied=([1-9]\d*)")
  $serverLog=Get-Content result/wl-public/server.log -Raw
  $l4=[regex]::Match($serverLog,'WBD_M0_ARCH_L4_STOP published=([1-9]\d*) completed=(\d+) full=\d+ kicks=\d+ pending=0\b')
  if($r.product_binary_source -ne $source -or $r.linux_binary_source -ne $source -or
     !$l4.Success -or $l4.Groups[1].Value -ne $l4.Groups[2].Value -or
     $r.mode_public -ne "PASS_ACTUAL_WINDOWS_LINUX_NATIVE_$mode" -or $r.stop -ne 'PASS_BOTH_OWNED' -or
     $up.status -ne 'MEASURED_EXACT' -or $up.rx_mbps -le 0 -or $up.fixture_injected_delay_ms -ne 400 -or
     $up.fixture_injected_loss_pct -ne 20 -or $stop -ne 'OWNED_REMOVED' -or !$fec.Success -or
     !$log.Contains('WBD_H3067_LOCAL_MSS_POLICY aligned=true carrier=windows-game')){
    throw 'exact Game default policy, weak-network uplink, parity copy or owned Stop proof missing'
  }
  Write-Output "H3070_GAME_DEFAULT_PASS mode=$mode rx_mbps=$($up.rx_mbps) repair_copied=$($fec.Groups[1].Value) stop=$($r.stop)"
} finally {
  Remove-NetFirewallHyperVRule -Name $name -ErrorAction SilentlyContinue
  Remove-NetFirewallRule -Name "$name-TCP","$name-UDP" -ErrorAction SilentlyContinue
  if($route){Remove-NetRoute -DestinationPrefix $prefix -InterfaceIndex $nic[0].InterfaceIndex -NextHop $guestIP -PolicyStore ActiveStore -Confirm:$false}
}
