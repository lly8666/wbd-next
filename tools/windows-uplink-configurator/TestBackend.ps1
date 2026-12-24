# Run with Windows PowerShell, replacing all mutating/physical calls with local fixtures.
$ErrorActionPreference='Stop'
. "$PSScriptRoot\Backend.ps1"
$realGetState=(Get-Command Get-UoState).ScriptBlock
$realSetState=(Get-Command Set-UoState).ScriptBlock
$realClearState=(Get-Command Clear-UoState).ScriptBlock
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
    $script:editionHome=$false;$script:phyUp=$true;$script:leaveUnbound=$false;$script:physicalChanged=$false
    $script:foreignBridgeAfter=$false;$script:renewWorks=$true;$script:removeMode='Normal'
    $script:phy.Status='Up';$script:rebinds=@();$script:renew=0
    $script:bindings=@{ms_tcpip=$true;ms_tcpip6=$true}
    $script:metr=@{IPv4=[pscustomobject]@{AutomaticMetric='Enabled';InterfaceMetric=25;ConnectionState='Connected'};
                  IPv6=[pscustomobject]@{AutomaticMetric='Enabled';InterfaceMetric=25;ConnectionState='Connected'}}
}
function Get-UoState { if($script:state){return ($script:state | ConvertFrom-Json)} }
function Set-UoState($State) { $script:state=$State | ConvertTo-Json -Depth 6 -Compress }
function Clear-UoState { $script:state=$null;$script:clear++ }
function Get-UoPhysical { $script:phy }
function Get-UoAdapterList { $script:phy; if($script:switch -and $script:switch.AllowManagementOS){$script:vnic} }
function Get-UoHyperV { $true }
function Get-UoHvWindows { [pscustomobject]@{Home=$script:editionHome;Client=$true;Dep=$true} }
function Get-UoSwitches { if($script:switch){$script:switch} }
function Get-UoBinding($Adapter,$Component) {
    if (($script:obscure -or ($script:foreignBridgeAfter -and $script:removed)) -and $Component -eq 'ms_bridge') {
        return [pscustomobject]@{Enabled=$true}
    }
    if ($Adapter.InterfaceGuid -eq $script:phy.InterfaceGuid -and $script:bindings.ContainsKey($Component)) {
        [pscustomobject]@{Enabled=$script:bindings[$Component];ComponentID=$Component;Owner=$Adapter.InterfaceGuid}
    }
}
function Assert-UoDhcpOnly($Adapter) { if($script:static){throw 'static IPv4 fixture blocked'} }
function Assert-UoChange([bool]$Local,[bool]$Confirmed) { if(!$Local -or !$Confirmed){throw 'local-only fixture blocked'} }
function New-UoSwitch($Adapter,$Name,$Marker) {
    A ($Adapter.InterfaceGuid -eq $script:phy.InterfaceGuid) 'only selected physical device can be configured'
    $script:new++
    $script:switch=New-S; $script:switch.Name=$Name
    if (!$script:loseMarker) { $script:switch | Add-Member -Name Notes -MemberType NoteProperty -Value $Marker }
    if ($script:physicalChanged) { $script:bindings.ms_tcpip=$false; $script:phyUp=$false }
    if($script:failCreate){throw 'partial switch commit fixture'}
    $script:switch
}
function Get-UoHost($Switch) { if ($Switch.AllowManagementOS) { $script:vnic } }
function Get-UoOwnedGuests($Switch) { if($script:vm){[pscustomobject]@{Name='foreign VM'}} }
function Get-UoExtraHosts($Switch) { if($script:extraVnic){[pscustomobject]@{Name='foreign host vNIC'}} }
function Remove-UoSwitch($Switch) {
    A ($script:switch.Id -eq $Switch.Id) 'exact same switch GUID'
    if ($script:removeMode -eq 'Before') { throw 'mock failure before switch deletion' }
    $script:removed++;$script:switch=$null
    if (!$script:leaveUnbound) {
        if ($script:physicalChanged) { $script:bindings.ms_tcpip=$true }
        $script:phyUp=$true
    }
    if ($script:removeMode -eq 'After') { throw 'mock receipt lost after switch deletion' }
}
function Get-NetIPInterface($InterfaceIndex,$AddressFamily,$ErrorAction) {
    if($InterfaceIndex -eq 21){return $script:metr[$AddressFamily]}
    if($InterfaceIndex -eq 8){return [pscustomobject]@{AutomaticMetric='Disabled';InterfaceMetric=10;ConnectionState='Connected'}}
    if($InterfaceIndex -eq 11){return [pscustomobject]@{AutomaticMetric='Enabled';InterfaceMetric=30;ConnectionState='Connected';Dhcp='Enabled'}}
    throw 'unknown fixture interface'
}
function Get-UoIpRows($Adapter,$Family) { @(Get-NetIPInterface -InterfaceIndex $Adapter.ifIndex -AddressFamily $Family) }
function Get-UoAddresses($Adapter) {
    if ($Adapter.InterfaceGuid -eq $script:phy.InterfaceGuid -and !$script:phyUp) { return }
    [pscustomobject]@{IPAddress='192.0.2.10';AddressFamily='IPv4';AddressState='Preferred'}
    [pscustomobject]@{IPAddress='2001:db8::10';AddressFamily='IPv6';AddressState='Preferred'}
}
function Get-UoDefaults($Family) {
    [pscustomobject]@{InterfaceIndex=21;RouteMetric=256}
    if($script:otherRoute){[pscustomobject]@{InterfaceIndex=8;RouteMetric=256}}
    if (!$script:switch -and $script:phyUp) {[pscustomobject]@{InterfaceIndex=11;RouteMetric=256}}
}
function Wait-UoPhysicalRecovery($State,[int]$Seconds) { Read-UoPhysicalRecovery $State }
function Enable-UoRecordedBinding($Binding) {
    A ($Binding.Owner -eq $script:phy.InterfaceGuid) 'only selected physical GUID'
    A ($Binding.ComponentID -in @('ms_tcpip','ms_tcpip6')) 'only recorded IPv4/IPv6'
    $script:rebinds+=$Binding.ComponentID
    $script:bindings[$Binding.ComponentID]=$true
}
function Invoke-UoNicDhcpRenew($Adapter) {
    A ($Adapter.InterfaceGuid -eq $script:phy.InterfaceGuid) 'never renew all adapters'
    $script:renew++
    if ($script:renewWorks) { $script:phyUp=$true }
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
function Undo-Mock([string]$AdapterId='') {
    Invoke-WbdUplink -Operation Undo -AdapterId $AdapterId -Local $true -Confirmed $true | ConvertFrom-Json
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
Case 'Foreign same-name replacement is preserved; vanished original record cleared' {
    $r=Apply-Mock; A $r.Ok 'initial apply'
    $script:switch.Id=[guid]::NewGuid();$script:switch.Notes='not a WBD owner marker'
    $id=$script:switch.Id
    $u=Undo-Mock; A ($u.Ok -and $script:removed -eq 0 -and !$script:state -and $script:switch.Id -eq $id) 'same name is not ownership; old record gone'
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
Case 'Ordinary fallback restores only switch-disabled IPv4 plus exact DHCP, then repeated Undo is no-op' {
    $script:bindings.ms_tcpip6=$false
    $script:physicalChanged=$true;$script:leaveUnbound=$true
    A (Apply-Mock).Ok 'initial apply'
    $rec=Get-UoState
    A ($rec.Version -eq 2 -and $rec.Physical.DisabledBySwitch.Count -eq 1 -and $rec.Physical.DisabledBySwitch[0] -eq 'ms_tcpip') 'only observed real change'
    $u=Undo-Mock
    A ($u.Ok -and $script:removed -eq 1 -and $script:rebinds.Count -eq 1 -and $script:rebinds[0] -eq 'ms_tcpip' -and $script:renew -eq 1) ('scoped fallback: '+$u.Message)
    A ($script:bindings.ms_tcpip -and !$script:bindings.ms_tcpip6) 'originally disabled IPv6 preserved'
    A ((Undo-Mock).Ok -and $script:removed -eq 1 -and $script:renew -eq 1 -and !$script:state) 'repeat no mutation'
}
Case 'Post-create DHCP failure also uses the owned physical fallback' {
    $script:noDhcp=$true;$script:physicalChanged=$true;$script:leaveUnbound=$true
    $r=Apply-Mock
    A (!$r.Ok -and !$r.State -and $script:removed -eq 1 -and $script:rebinds.Count -eq 1 -and $script:renew -eq 1) ('automatic rollback after configure failure: '+$r.Message)
}
Case 'Failed removal stays owned, repeat after readback; lost completion is resolved by absence' {
    A (Apply-Mock).Ok 'initial apply'
    $script:removeMode='Before';$u=Undo-Mock
    A (!$u.Ok -and $u.State -and (Get-UoState).Phase -eq 'removing' -and !$script:removed -and !$script:rebinds.Count) 'keep exact record, no fallback while switch exists'
    $script:removeMode='After';$u=Undo-Mock
    A ($u.Ok -and !$u.State -and $script:removed -eq 1) ('read back exact absence: '+$u.Message)
}
Case 'If DHCP does not come back, retain the repair record and never renew repeatedly' {
    $script:physicalChanged=$true;$script:leaveUnbound=$true;$script:renewWorks=$false
    A (Apply-Mock).Ok 'initial apply'
    $u=Undo-Mock
    A (!$u.Ok -and $u.State -and (Get-UoState).Phase -eq 'restoring' -and $script:renew -eq 1) 'unrecovered route correctly pending'
    $u=Undo-Mock
    A (!$u.Ok -and $script:removed -eq 1 -and $script:renew -eq 1 -and $script:rebinds.Count -eq 1) 'repeat after disappearance is non-mutating'
    $script:phyUp=$true;$u=Undo-Mock
    A ($u.Ok -and !$u.State -and $script:removed -eq 1 -and $script:renew -eq 1) 'later network readback clears owned journal'
}
Case 'Unknown bridge after removal prevents even exact binding repair' {
    $script:physicalChanged=$true;$script:leaveUnbound=$true;$script:foreignBridgeAfter=$true
    A (Apply-Mock).Ok 'initial apply'
    $u=Undo-Mock
    A (!$u.Ok -and $u.State -and $script:removed -eq 1 -and !$script:rebinds.Count -and !$script:renew) 'external bridge kept'
}
Case 'Recorded same switch can be reconfigured and removed despite changed Notes' {
    A (Apply-Mock).Ok 'initial apply'
    $script:switch.Notes=''
    A ((Apply-Mock).Ok -and $script:new -eq 1) 'exact recorded switch reused; no second switch'
    $u=Undo-Mock
    A ($u.Ok -and !$u.State -and $script:removed -eq 1) 'editable Notes no longer block exact owned cleanup'
}
Case 'External target change under the same GUID is not the original configuration' {
    A (Apply-Mock).Ok 'initial apply'
    $script:switch.Notes='changed notes';$script:switch.NetAdapterInterfaceDescription='other external uplink'
    A (!(Apply-Mock).Ok -and !(Undo-Mock).Ok -and !$script:removed) 'switch retarget preserved'
}
Case 'Host sharing turned off can still remove exact recorded idle WBD switch' {
    A (Apply-Mock).Ok 'initial apply'
    $script:switch.AllowManagementOS=$false;$script:switch.Notes=''
    $u=Undo-Mock
    A ($u.Ok -and !$u.State -and $script:removed -eq 1) 'remove exact recorded switch; no absent host to reconfigure'
}
Case 'Reconfiguration replaces exact idle WBD switch whose host sharing was turned off' {
    A (Apply-Mock).Ok 'initial apply'
    $script:switch.AllowManagementOS=$false;$script:switch.Notes=''
    $r=Apply-Mock
    A ($r.Ok -and $script:new -eq 2 -and $script:removed -eq 1 -and $script:switch.AllowManagementOS) 'explicit reconfigure replaces switch with unusable host side'
    A (Undo-Mock).Ok 'new shared switch can be removed again'
}
Case 'Legacy V1 lost Notes still recognized by exact recorded physical target' {
    A (Apply-Mock).Ok 'initial apply'
    $s=Get-UoState;$s.Version=1;$s.PSObject.Properties.Remove('Physical');$s.PSObject.Properties.Remove('UplinkKey');Set-UoState $s
    $script:switch.Notes=''
    A ((Apply-Mock).Ok -and $script:new -eq 1) 'V1 same physical target reused'
    $u=Undo-Mock
    A ($u.Ok -and !$u.State -and $script:removed -eq 1) 'V1 exact target cleanup without inventing snapshot'
}
Case 'Later manual configuration on the owned host vNIC blocks deletion' {
    A (Apply-Mock).Ok 'initial apply'
    $script:static=$true;$u=Undo-Mock
    A (!$u.Ok -and !$script:removed -and !$script:renew -and !$script:rebinds.Count) 'new manual settings not discarded'
}
Case 'H3094 record can remove its marked switch without guessing a physical baseline' {
    $script:physicalChanged=$true;$script:leaveUnbound=$true
    A (Apply-Mock).Ok 'initial apply'
    $s=Get-UoState;$s.Version=1;$s.PSObject.Properties.Remove('Physical');$s.PSObject.Properties.Remove('UplinkKey');Set-UoState $s
    $u=Undo-Mock
    A ($u.Ok -and !$u.State -and $script:removed -eq 1 -and !$script:rebinds.Count -and !$script:renew) 'v1 fallback is read-only, not speculative'
}
Case 'Home direct configuration call cannot reach an optional feature or switch mutation' {
    $script:editionHome=$true
    $r=Apply-Mock
    A (!$r.Ok -and !$script:new -and !$script:state -and !$script:renew) 'Home cannot enter Apply even via backend'
}
Case 'Externally removed active switch is rebuilt by Apply without manual Undo' {
    A (Apply-Mock).Ok 'initial apply'
    $old=(Get-UoState).SwitchId;$oldVnic=(Get-UoState).VnicId
    $script:switch=$null
    $r=Apply-Mock
    A ($r.Ok -and $r.State -and $script:new -eq 2 -and $script:removed -eq 0 -and (Get-UoState).SwitchId -ne $old) 'create after real absence rather than stale journal'
    A ($oldVnic -in @($r.RemovedVnics)) 'retired host selection is reported'
    A (Undo-Mock).Ok 'new one can be removed'
}
Case 'Reconfigure after external same-name replacement reuses it without deleting it' {
    A (Apply-Mock).Ok 'initial apply'
    $script:switch.Id=[guid]::NewGuid();$script:switch.Notes='another owner'
    $foreign=$script:switch.Id
    $r=Apply-Mock
    A ($r.Ok -and $script:new -eq 1 -and !$script:removed -and !(Get-UoState).Owned -and $script:switch.Id -eq $foreign) 'borrow replacement'
    A ((Undo-Mock).Ok -and !$script:removed -and $script:switch.Id -eq $foreign) 'only release borrowed transaction'
}
Case 'Apply recovers a deleted switch with pending original physical restore' {
    $script:physicalChanged=$true;$script:leaveUnbound=$true
    A (Apply-Mock).Ok 'initial apply'
    $script:switch=$null
    $state=Get-UoState;$state.Phase='restoring';Set-UoState $state
    $r=Apply-Mock
    A ($r.Ok -and $script:new -eq 2 -and !$script:removed -and $script:rebinds.Count -eq 1 -and $script:renew -eq 1) 'restore exact old physical change then create'
}
Case 'Apply finishes interrupted prior configuration then makes fresh one' {
    A (Apply-Mock).Ok 'initial apply'
    $state=Get-UoState;$state.Phase='configuring';Set-UoState $state
    $r=Apply-Mock
    A ($r.Ok -and $script:new -eq 2 -and $script:removed -eq 1 -and $r.RemovedVnics.Count -eq 1) 'reconcile and recreate'
}
Case 'Recognise existing WBD marker after journal lost; reuse then remove' {
    A (Apply-Mock).Ok 'initial apply'
    $id=$script:switch.Id
    Clear-UoState
    $r=Apply-Mock
    A ($r.Ok -and (Get-UoState).Owned -and (Get-UoState).Version -eq 1 -and (Get-UoState).UplinkKey -and $script:new -eq 1 -and $script:switch.Id -eq $id) 'adopt exact marked switch on selected physical'
    A ((Undo-Mock).Ok -and $script:removed -eq 1 -and !$script:state) 'no guessed original physical snapshot'
}
Case 'Name-only orphan is borrowed and not deleted; failed marked reuse leaves switch intact' {
    A (Apply-Mock).Ok 'initial apply'
    Clear-UoState;$marker=$script:switch.Notes;$script:switch.Notes=''
    A ((Apply-Mock).Ok -and !(Get-UoState).Owned) 'name alone is not ownership'
    A ((Undo-Mock).Ok -and !$script:removed) 'no deletion'
    $script:switch.Notes=$marker;$script:noDhcp=$true
    A (!(Apply-Mock).Ok -and !$script:removed -and !$script:state) 'failed existing switch qualification does not remove it'
}
Case 'Explicit Undo selected NIC removes orphan WBD marker without first configuring' {
    A (Apply-Mock).Ok 'initial apply'
    $oldVnic=(Get-UoState).VnicId;$mark=$script:switch.Notes
    Clear-UoState;$script:switch.Notes='external notes'
    $u=Undo-Mock ($script:phy.InterfaceGuid.ToString('D'))
    A ($u.Ok -and !$script:removed -and !$script:state) 'unmarked same name ignored'
    $script:switch.Notes=$mark
    $u=Undo-Mock ($script:phy.InterfaceGuid.ToString('D'))
    A ($u.Ok -and !$u.State -and $script:removed -eq 1 -and $u.RemovedVnic -eq $oldVnic) 'explicit exact WBD marker and selected physical association'
}
# Real registry selection/serialization functions, with a private in-memory
# provider instead of touching any Windows registry key.
function Read-UoTransaction([string]$Key) {
    if ($script:records.ContainsKey($Key)) { [pscustomobject]@{Transaction=$script:records[$Key]} }
}
function Ensure-UoRegistry([string]$Key) { A ($Key -in @('mock-current','mock-legacy')) 'only fixture keys' }
function New-ItemProperty($LiteralPath,$Name,$PropertyType,$Value,[switch]$Force) {
    A ($Name -eq 'Transaction') 'only transaction'
    $script:records[$LiteralPath]=$Value
}
function Remove-ItemProperty($LiteralPath,$Name,$ErrorAction) {
    A ($Name -eq 'Transaction' -and $script:records.ContainsKey($LiteralPath)) 'only exact transaction'
    $script:records.Remove($LiteralPath)
}
Case 'Current and standalone legacy transactions retain their original namespace' {
    A (Apply-Mock).Ok 'create fixture state'
    $saved=$script:state
    $script:WbdUpKey='mock-current';$script:WbdLegacyUpKey='mock-legacy'
    $script:records=@{'mock-legacy'=$saved}
    $old=& $realGetState
    A ($old.SwitchId -eq (Get-UoState).SwitchId -and $script:WbdStateKey -eq 'mock-legacy') 'read legacy record'
    $old.Phase='configuring';& $realSetState $old
    A (!$script:records.ContainsKey('mock-current') -and ($script:records['mock-legacy'] | ConvertFrom-Json).Phase -eq 'configuring') 'update legacy in original key'
    & $realClearState
    A (!$script:records.Count) 'clear original legacy key only'
    $script:records=@{'mock-current'=$saved;'mock-legacy'=$saved}
    $now=& $realGetState;A ($now -and $script:WbdStateKey -eq 'mock-current') 'current wins when both exist'
    & $realClearState
    A (!$script:records.ContainsKey('mock-current') -and $script:records.ContainsKey('mock-legacy')) 'preserve distinct legacy record'
    $next=& $realGetState;A ($next -and $script:WbdStateKey -eq 'mock-legacy') 'legacy remains available'
}
Case 'Apply automatically retires two stale current and historical transactions' {
    A (Apply-Mock).Ok 'create fixture state'
    $saved=$script:state;$old=(Get-UoState).SwitchId
    $script:switch=$null
    $script:WbdUpKey='mock-current';$script:WbdLegacyUpKey='mock-legacy'
    $script:records=@{'mock-current'=$saved;'mock-legacy'=$saved}
    # Use the exact real transaction methods within this fixture.
    function Get-UoState { & $realGetState }
    function Set-UoState($State) { & $realSetState $State }
    function Clear-UoState { & $realClearState }
    $r=Apply-Mock
    $new=Get-UoState
    A ($r.Ok -and $script:new -eq 2 -and !$script:removed -and $new.SwitchId -ne $old -and $script:records.Count -eq 1 -and $script:records.ContainsKey('mock-current')) 'both vanished records settled; new transaction current only'
}
if($failures -or $done -ne 33){throw "$failures H3151 fixtures failed; passed $done"}
Write-Output "H3151_BACKEND_PASS cases=$done"
