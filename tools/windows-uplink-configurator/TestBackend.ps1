# Run with Windows PowerShell, replacing all mutating/physical calls with local fixtures.
$ErrorActionPreference='Stop'
. "$PSScriptRoot\Backend.ps1"
function A([bool]$value,[string]$message) { if(!$value){throw "H3093 FAIL: $message"} }
function New-S {
    [pscustomobject]@{Id=[guid]::NewGuid();Name='Existing';SwitchType='External';
        NetAdapterInterfaceDescription=$script:phy.InterfaceDescription;AllowManagementOS=$true}
}
$script:phy=[pscustomobject]@{InterfaceGuid=[guid]::NewGuid();Name='Wi-Fi';InterfaceDescription='Intel Wi-Fi 6 AX200';
    ifIndex=11;Status='Up';HardwareInterface=$true}
$script:vnic=[pscustomobject]@{InterfaceGuid=[guid]::NewGuid();Name='vEthernet (test)';InterfaceDescription='Hyper-V Virtual Ethernet Adapter';
    ifIndex=21;Status='Up';HardwareInterface=$false}
function Reset-Mock {
    $script:state=$null;$script:switch=$null;$script:new=0;$script:removed=0;$script:metricChanges=@();$script:clear=0
    $script:noDhcp=$false;$script:static=$false;$script:vm=$false;$script:obscure=$false;$script:failCreate=$false;$script:loseMarker=$false
    $script:otherRoute=$true; $script:forceForeignPeer=$false;
    $script:metr=@{IPv4=[pscustomobject]@{AutomaticMetric='Enabled';InterfaceMetric=25;ConnectionState='Connected'};
                  IPv6=[pscustomobject]@{AutomaticMetric='Enabled';InterfaceMetric=25;ConnectionState='Connected'}}
}
function Get-UoState { if($script:state){return ($script:state | ConvertFrom-Json)} }
function Set-UoState($State) { $script:state=$State | ConvertTo-Json -Depth 6 -Compress }
function Clear-UoState { $script:state=$null;$script:clear++ }
function Get-UoPhysical { $script:phy }
function Get-UoHyperV { $true }
function Get-UoSwitches { if($script:switch){$script:switch} }
function Get-UoBinding($Adapter,$Component) { if($script:obscure -and $Component -eq 'ms_bridge'){[pscustomobject]@{Enabled=$true}} }
function Assert-UoDhcpOnly($Adapter) { if($script:static){throw 'static IPv4 fixture blocked'} }
function Assert-UoChange([bool]$Local,[bool]$Confirmed) { if(!$Local -or !$Confirmed){throw 'local-only fixture blocked'} }
function New-UoSwitch($Adapter,$Name,$Marker) {
    A ($Adapter.InterfaceGuid -eq $script:phy.InterfaceGuid) 'only selected physical device can be configured'
    $script:new++
    $script:switch=New-S; $script:switch.Name=$Name
    if (!$script:loseMarker) { $script:switch | Add-Member -Name Notes -MemberType NoteProperty -Value $Marker }
    if($script:failCreate){throw 'partial switch commit fixture'}
    $script:switch
}
function Get-UoHost($Switch) { $script:vnic }
function Get-UoOwnedGuests($Switch) { if($script:vm){[pscustomobject]@{Name='foreign VM'}} }
function Get-UoExtraHosts($Switch) { if($script:extraVnic){[pscustomobject]@{Name='foreign host vNIC'}} }
function Remove-UoSwitch($Switch) {
    A ($script:switch.Id -eq $Switch.Id) 'exact same switch GUID'
    $script:removed++;$script:switch=$null
}
function Get-NetIPInterface($InterfaceIndex,$AddressFamily,$ErrorAction) {
    if($InterfaceIndex -eq 21){return $script:metr[$AddressFamily]}
    if($InterfaceIndex -eq 8){return [pscustomobject]@{AutomaticMetric='Disabled';InterfaceMetric=10;ConnectionState='Connected'}}
    throw 'unknown fixture interface'
}
function Get-UoIpRows($Adapter,$Family) { @(Get-NetIPInterface -InterfaceIndex $Adapter.ifIndex -AddressFamily $Family) }
function Get-UoAddresses($Adapter) {
    [pscustomobject]@{IPAddress='192.0.2.10';AddressFamily='IPv4';AddressState='Preferred'}
    [pscustomobject]@{IPAddress='2001:db8::10';AddressFamily='IPv6';AddressState='Preferred'}
}
function Get-UoDefaults($Family) {
    [pscustomobject]@{InterfaceIndex=21;RouteMetric=256}
    if($script:otherRoute){[pscustomobject]@{InterfaceIndex=8;RouteMetric=256}}
}
function Get-UoPeerRoute($Peer) {
    $i=if($script:forceForeignPeer -or $script:metr.IPv4.InterfaceMetric -gt 10){8}else{21}
    [pscustomobject]@{DestinationPrefix='192.0.2.27/32';InterfaceIndex=$i}
}
function Set-UoMetric($Adapter,$Family,$Auto,$Metric) {
    A ($Adapter.InterfaceGuid -eq $script:vnic.InterfaceGuid) 'must not change another interface'
    $script:metricChanges+=("$Family/$Auto/$Metric")
    $script:metr[$Family].AutomaticMetric=$Auto
    $script:metr[$Family].InterfaceMetric=if($Auto -eq 'Enabled'){25}else{$Metric}
}
$realWait=(Get-Command Wait-UoStatus).ScriptBlock
function Wait-UoStatus($Switch,[string]$Peer) {
    if($script:noDhcp){throw 'DHCP wait fixture';}
    & $realWait $Switch $Peer
}
function Apply-Mock([bool]$Prefer=$false,[string]$Peer='', [bool]$Local=$true,[bool]$Confirm=$true,[string]$AdapterId=$script:phy.InterfaceGuid.ToString('D')) {
    Invoke-WbdUplink -Operation Apply -AdapterId $AdapterId -Peer $Peer -Prefer $Prefer -Local $Local -Confirmed $Confirm | ConvertFrom-Json
}
function Undo-Mock {
    Invoke-WbdUplink -Operation Undo -Local $true -Confirmed $true | ConvertFrom-Json
}
$failures=0;$done=0
function Case($name,[scriptblock]$test) {
    Reset-Mock;$script:extraVnic=$false
    try { & $test; $script:done++; Write-Output "PASS $name" }
    catch { $script:failures++; Write-Output "FAIL $name : $($_.Exception.Message)" }
}
Case 'DHCP: new switch, no default metric or route rewrite' {
    $r=Apply-Mock; A ($r.Ok -and $r.Status.Ready -and $script:new -eq 1 -and !$script:metricChanges.Count) 'new and scoped'
    A (!($r.Status.Families | Where-Object {$_.Best})) 'other gateway remains preferred by default'
    $r=Apply-Mock; A ($r.Ok -and $script:new -eq 1) 'idempotent same choice'
    $u=Undo-Mock; A ($u.Ok -and $script:removed -eq 1 -and !$script:state) ('owned undo: '+$u.Message)
}
Case 'Reuse verified switch; prefer vNIC only in both families, restore original' {
    $script:switch=New-S; $before=$script:switch.Id
    $r=Apply-Mock $true '192.0.2.27'; A ($r.Ok -and $r.Status.PeerOk -and $script:new -eq 0) 'verified borrowed'
    A ($r.Status.Families[0].Best -and $r.Status.Families[1].Best) 'default preferred'
    A ($script:metricChanges.Count -eq 2 -and $script:metr.IPv4.InterfaceMetric -eq 1) 'just two virtual metric writes'
    $u=Undo-Mock; A ($u.Ok -and $script:removed -eq 0 -and $script:switch.Id -eq $before) ('never delete borrowed: '+$u.Message)
    A ($script:metr.IPv4.AutomaticMetric -eq 'Enabled' -and $script:metr.IPv6.InterfaceMetric -eq 25) 'restored prior'
}
Case 'Explicit server route stays outside; never fake a match or rewrite a host route' {
    $script:forceForeignPeer=$true
    $s=Apply-Mock $true '192.0.2.27'
    A ($s.Ok -and !$s.Status.PeerOk -and $s.Status.Families[0].Best) 'default preference is not endpoint proof'
}
Case 'Failure waiting for host DHCP rolls back the owned switch' {
    $script:noDhcp=$true
    $r=Apply-Mock;A (!$r.Ok -and $script:new -eq 1 -and $script:removed -eq 1 -and !$script:state) ('automatic rollback: '+$r.Message)
}
Case 'Unknown half-created ID remains untouched' {
    $script:failCreate=$true;$script:loseMarker=$true
    $r=Apply-Mock; A (!$r.Ok -and $script:new -eq 1 -and $script:removed -eq 0 -and (Get-UoState).Phase -eq 'creating') 'never delete from name alone'
}
Case 'Partial commit with exact generated ownership marker rolls back' {
    $script:failCreate=$true
    $r=Apply-Mock; A (!$r.Ok -and $script:removed -eq 1 -and !$script:state) ('owned partial rollback: '+$r.Message)
}
Case 'Foreign switch replacement rejects undo' {
    $r=Apply-Mock; A $r.Ok 'initial apply'
    $script:switch.Id=[guid]::NewGuid()
    $u=Undo-Mock; A (!$u.Ok -and $script:removed -eq 0 -and $script:state) 'same name is not ownership'
}
Case 'New VM and extra management adapter block undo' {
    A (Apply-Mock).Ok 'initial apply'
    $script:vm=$true;A (!(Undo-Mock).Ok -and $script:removed -eq 0) 'VM preservation'
    $script:vm=$false; $script:extraVnic=$true; A (!(Undo-Mock).Ok -and $script:removed -eq 0) 'host vNIC preservation'
}
Case 'Foreign change to borrowed metrics is not overwritten' {
    $script:switch=New-S
    A (Apply-Mock $true).Ok 'borrowed apply'
    $script:metr.IPv4.InterfaceMetric=7
    $u=Undo-Mock; A (!$u.Ok -and $script:metr.IPv4.InterfaceMetric -eq 7 -and $script:removed -eq 0 -and $script:state) 'compare and restore'
}
Case 'Static and ambiguous bridge settings protected' {
    $script:static=$true;A (!(Apply-Mock).Ok -and $script:new -eq 0) 'static prerequisite'
    $script:static=$false;$script:obscure=$true;A (!(Apply-Mock).Ok -and $script:new -eq 0) 'ambiguous bridge prerequisite'
}
Case 'No remote, unconfirmed, arbitrary IP name or changed selection mutation' {
    A (!(Apply-Mock $false '' $false).Ok -and !(Apply-Mock $false '' $true $false).Ok) 'local confirmation gate'
    A (!(Apply-Mock $false 'not-a-literal.test').Ok -and $script:new -eq 0) 'no DNS or mutation for unknown peer'
    A (Apply-Mock).Ok 'local confirmed success'
    $other=[guid]::NewGuid().ToString('D')
    A (!(Apply-Mock $false '' $true $true $other).Ok -and $script:new -eq 1) 'selected identity required'
}
if($failures -or $done -ne 11){throw "$failures H3093 fixtures failed"}
Write-Output "H3093_BACKEND_PASS cases=$done"
