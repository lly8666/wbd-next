$ErrorActionPreference='Stop'
$stored=Join-Path $env:RUNNER_TEMP 'm0-up-qpc-arms'
$assertPrivate=Join-Path $env:RUNNER_TEMP 'm0-up-probe-private'
$guestTmp='/tmp/h2442-'+$env:GITHUB_RUN_ID
if(Test-Path -LiteralPath $stored){throw 'owned arm work directory already exists'}
New-Item -ItemType Directory -Path $stored | Out-Null
function Assert-OwnedGapClean {
  if(Test-Path -LiteralPath $assertPrivate){throw 'old private attempt ledger remains'}
  & wsl.exe -d Ubuntu -u root --exec test '!' -e $guestTmp
  if($LASTEXITCODE -ne 0){throw 'old owned WSL temp root remains'}
}
function Wait-ExactTupleAbsent {
  $deadline=[DateTime]::UtcNow.AddSeconds(130)
  $stable=0
  do{
    # Query and match the fixed client tuple; never use socket options or another port.
    $owned=@(Get-NetTCPConnection -ErrorAction Stop | Where-Object {
      $_.LocalAddress -eq '10.66.0.2' -and $_.LocalPort -eq 54393 -and
      $_.RemoteAddress -eq '192.0.2.2' -and $_.RemotePort -eq 5402
    })
    if($owned.Count -eq 0){$stable++}else{$stable=0}
    if($stable -ge 2){Write-Output 'WBD_UP_CLOCK_FIXED_TUPLE_ABSENT'; return}
    Start-Sleep -Seconds 1
  }until([DateTime]::UtcNow -ge $deadline)
  throw 'same-runner A/B censored: exact tuple still present after 130s'
}
function Invoke-UpClockArm([string]$ClockMode) {
  $ErrorActionPreference='Stop'
  $guestText=(& python tools/m0_wl_windows_bounded_cmd.py 25 wsl.exe -d Ubuntu -u root -- ip -4 -o addr show dev eth0 | Out-String)
  $guestIP=[regex]::Match($guestText,'\binet\s+(\d{1,3}(?:\.\d{1,3}){3})/').Groups[1].Value
  if(-not $guestIP){throw 'WSL guest address absent'}
  $nic=@(Get-NetAdapter -IncludeHidden | Where-Object {$_.Name -match '^vEthernet \(WSL' -and $_.Status -eq 'Up'})
  if($nic.Count -ne 1){throw 'WSL adapter ambiguous'}
  $hostIP=@(Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $nic[0].InterfaceIndex | Where-Object {$_.IPAddress -notmatch '^169\.254\.'})
  $creator=@(Get-NetFirewallHyperVVMCreator | Where-Object {$_.FriendlyName -eq 'WSL'})
  if($hostIP.Count -ne 1 -or $creator.Count -ne 1){throw 'WSL test endpoints ambiguous'}
  $name='WBD-H2476-'+$env:GITHUB_RUN_ID+'-'+$ClockMode
  if([int]$env:UP_PROBE_REPLICA -notin 1,2,3 -or $env:WBD_W3_ROUTED_L4 -ne '1'){throw 'wrong UP probe selector'}
  $routedOwned=$false
  $bootstrapPrefix='10.248.82.0/30'
  $serverIP='10.248.82.2'
  try{
    $ports=@(41031..41094 | ForEach-Object {[string]$_})
    $appPorts=@('5202')
    New-NetFirewallHyperVRule -Name $name -DisplayName $name -Direction Inbound -Action Allow -Enabled True -Profiles Any -VMCreatorId $creator[0].VMCreatorId -Protocol TCP -LocalAddresses $serverIP -RemoteAddresses $hostIP[0].IPAddress -LocalPorts @('443') -RemotePorts $ports | Out-Null
    New-NetFirewallRule -Name ($name+'-tcp') -DisplayName ($name+'-tcp') -Direction Inbound -Action Allow -Protocol TCP -LocalAddress 10.66.0.2 -RemoteAddress 10.66.0.1 -LocalPort $appPorts | Out-Null

    # Keep the fixture router .1 and peer .2 reachable without owning the product's server /32.
    $winPrefixes=@(Get-NetRoute -AddressFamily IPv4 -PolicyStore ActiveStore | Select-Object -ExpandProperty DestinationPrefix)
    $guestRoutes=(& python tools/m0_wl_windows_bounded_cmd.py 25 wsl.exe -d Ubuntu -u root -- ip -j -4 route show table all | Out-String)
    if($LASTEXITCODE -ne 0){throw 'routed bootstrap WSL prefix readback unavailable'}
    @{prefix=$bootstrapPrefix;windows=$winPrefixes;wsl=@($guestRoutes | ConvertFrom-Json)} |
      ConvertTo-Json -Depth 8 -Compress |
      python -c 'import ipaddress,json,sys; p=json.load(sys.stdin); net=ipaddress.IPv4Network(p["prefix"]); routes=list(p["windows"])+[r.get("dst","default") for r in p["wsl"]]; conflicts=[r for r in routes if r not in ("default","0.0.0.0/0") and net.overlaps(ipaddress.IPv4Network(r,strict=False))]; assert not conflicts, ("routed test prefix overlaps existing Windows/WSL network",conflicts); print("WBD_ROUTED_L4_BOOTSTRAP_PREFIX_CLEAR "+str(net))'
    if($LASTEXITCODE -ne 0){throw 'routed bootstrap prefix is not isolated'}
    New-NetRoute -DestinationPrefix $bootstrapPrefix -InterfaceIndex $nic[0].InterfaceIndex -NextHop $guestIP -PolicyStore ActiveStore | Out-Null
    $routedOwned=$true
    $psi=[System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName=(Get-Command python -ErrorAction Stop).Source
    $psi.WorkingDirectory=(Get-Location).Path
    $psi.UseShellExecute=$false
    $psi.RedirectStandardInput=$true
    foreach($s in @('-u','tools/m0_w2_direct_batch.py','windows')){$psi.ArgumentList.Add($s)}
    $psi.Environment['WBD_PLAN024_NATIVE_VERIFIED_GUEST_IP4']=$guestIP
    $psi.Environment['WBD_PLAN024_NATIVE_VERIFIED_HOST_IP4']=[string]$hostIP[0].IPAddress
    $psi.Environment['WBD_PLAN024_NATIVE_VERIFIED_IFINDEX']=[string]$nic[0].InterfaceIndex
    $psi.Environment['WBD_W3_ROUTED_PEER']=$serverIP
    $psi.Environment['WBD_W3_ROUTED_GATEWAY']=$guestIP
    $psi.Environment['WBD_M0_UP_APP_PACER_CLOCK']=$ClockMode
    $child=[System.Diagnostics.Process]::Start($psi)
    if(-not $child){throw 'isolated app arm process unavailable'}
    try{
      $child.StandardInput.Close()
      $child.WaitForExit()
      $pressureExit=$child.ExitCode
    } finally {$child.Dispose()}
    if($pressureExit -ne 0){throw "UP probe 80 Mbps TCP300 fixture failed (exit $pressureExit)"}
    $left=@(Get-NetRoute -AddressFamily IPv4 -PolicyStore ActiveStore | Where-Object {$_.DestinationPrefix -eq "$serverIP/32"})
    if($left.Count -ne 0){throw 'routed product /32 remains after owned Stop'}
    & wsl.exe -d Ubuntu -u root --exec sh -c 'links=$(ip -o link show) && names=$(ip netns list) && queues=$(tc qdisc show dev eth0) && ! printf "%s\n" "$links" | grep -Eq "^[0-9]+: l4router0(@[^:]+)?:" && ! printf "%s\n" "$names" | grep -Eq "^h228node([[:space:]]|$)" && ! printf "%s\n" "$queues" | grep -q "^qdisc prio 41:"'
    if($LASTEXITCODE -ne 0){throw 'routed topology not absent after owned Stop'}
    Write-Output 'WBD_UP_PROBE300_OWNED_STOP_AND_GUEST_CLEAN'
  } finally {
    if($routedOwned){Remove-NetRoute -DestinationPrefix $bootstrapPrefix -InterfaceIndex $nic[0].InterfaceIndex -NextHop $guestIP -PolicyStore ActiveStore -Confirm:$false}
    Remove-NetFirewallHyperVRule -Name $name -ErrorAction SilentlyContinue
    Remove-NetFirewallRule -Name ($name+'-tcp') -ErrorAction SilentlyContinue
  }
  if(@(Get-NetRoute -AddressFamily IPv4 -PolicyStore ActiveStore | Where-Object {$_.DestinationPrefix -eq $bootstrapPrefix -and $_.InterfaceIndex -eq $nic[0].InterfaceIndex}).Count -ne 0){throw 'owned Windows bootstrap route remains'}
  Write-Output 'WBD_UP_PROBE300_OWNED_WINDOWS_CLEAN'
}
$order=$env:UP_QPC_BATCH_ORDER
if(-not $order){$order='AB'}
if($order -notin 'AB','BA'){throw 'invalid UP clock pair order'}
$modes=@('monotonic','qpc')
if($order -eq 'BA'){$modes=@('qpc','monotonic')}
Write-Output "WBD_UP_CLOCK_PAIR_CASE replica=$env:UP_QPC_BATCH_REPLICA order=$order runner=$env:RUNNER_NAME"
Assert-OwnedGapClean
Wait-ExactTupleAbsent
foreach($mode in $modes){
  if(Test-Path -LiteralPath 'h2476-out'){throw 'unclean application-arm result root'}
  Write-Output "WBD_UP_CLOCK_ARM_START mode=$mode runner=$env:RUNNER_NAME"
  Invoke-UpClockArm $mode
  Assert-OwnedGapClean
  $summary='h2476-out/client/case-0/up-probe300-safe.json'
  $read=Get-Content -LiteralPath $summary -Raw | ConvertFrom-Json
  if(-not ($read.business_verified -and $read.probes_complete -and $read.dual_owned_stop -and $read.owned_routes_absent) -or $read.measurement.app_pacer_timing.clock.arm -ne $mode -or $read.measurement.window_seconds_each -ne 300){throw "missing verified exact own arm receipt: $mode"}
  Copy-Item -LiteralPath $summary -Destination "up-qpc-out/$mode-safe.json"
  Move-Item -LiteralPath 'h2476-out' -Destination (Join-Path $stored $mode)
  Write-Output "WBD_UP_CLOCK_ARM_EXACT mode=$mode"
  if($mode -eq $modes[0]){Wait-ExactTupleAbsent}
}
Write-Output 'WBD_UP_CLOCK_SAME_RUNNER_PAIR_EXACT'
