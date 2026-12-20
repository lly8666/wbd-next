# stock Windows PowerShell 5.1. Fixture mode never invokes a mutating Windows cmdlet.
param([switch]$InspectSystem)
$ErrorActionPreference='Stop'
. "$PSScriptRoot\Backend.ps1"
function A([bool]$value,[string]$name){ if (!$value) { throw "H3094: $name" } }
if ($InspectSystem) {
    $stock=@(Get-UoHvInventory)
    $enable=Get-Command 'Dism\Enable-WindowsOptionalFeature' -ErrorAction Stop
    A ($stock.Count -gt 0) 'Microsoft DISM read-only online feature inventory'
    A ($enable.Parameters['FeatureName'].ParameterType -eq [string[]]) 'array FeatureName parameter'
    foreach ($n in @('Online','All','NoRestart')) { A ($enable.Parameters.ContainsKey($n)) "servicing cmdlet supports $n" }
    $known=@($stock | Where-Object { $_.FeatureName -in $script:WbdHvFeatures }).Count
    Write-Output "H3094_DISM_READONLY_PASS feature_count=$($stock.Count) requested_ids_present=$known"
    exit 0
}
$realSaveAdapter=(Get-Command Save-UoResumeAdapter).ScriptBlock
$realSetState=(Get-Command Set-UoState).ScriptBlock
$script:fixtureNic=[pscustomobject]@{Name='Wi-Fi';InterfaceDescription='AX200 fixture';InterfaceGuid=[guid]::NewGuid();ifIndex=11;Status='Up'}
function Reset-Hv {
    $script:windows=[pscustomobject]@{Client=$true;Home=$false;Dep=$true}
    $script:features=@{}
    foreach ($f in $script:WbdHvFeatures) { $script:features[$f]='Disabled' }
    $script:count=0;$script:read=0;$script:resume='';$script:passedNames=@();$script:hardware=$true;$script:ready=$false
    $script:mode='Pending'
}
function Get-UoHvWindows { $script:windows }
function Test-UoHvHardware($Windows) { $script:hardware }
function Test-UoHyperVReady { $script:ready }
function Get-UoHvInventory {
    $script:read++
    foreach ($f in $script:features.Keys) {
        [pscustomobject]@{FeatureName=$f;State=$script:features[$f]}
    }
}
function Enable-UoHvSet([string[]]$Names) {
    $script:count++
    $script:passedNames=@($Names)
    if ($script:mode -eq 'DismError') { throw 'feature store fixture error' }
    if ($script:mode -eq 'NoReadback') { return [pscustomobject]@{RestartNeeded=$false} }
    foreach ($f in $Names) {
        if ($script:mode -eq 'Pending') { $script:features[$f]='EnablePending' }
        else { $script:features[$f]='Enabled' }
    }
    if ($script:mode -eq 'Immediate') { $script:ready=$true }
    [pscustomobject]@{RestartNeeded=($script:mode -in @('Pending','RestartReceipt'))}
}
function Get-UoPhysical { $script:fixtureNic }
function Save-UoResumeAdapter([guid]$Id) { $script:resume=$Id.ToString('D') }
function Get-UoResumeAdapter { $script:resume }
function Assert-UoLocalChange([bool]$Local,[bool]$Confirmed) { if (!$Local -or !$Confirmed) { throw 'fixture requires local confirmation' } }
function Set-UoState($State) { throw 'UNEXPECTED network registry mutation' }
function Get-UoState {}
function New-UoSwitch($Adapter,$Name,$Marker) { throw 'UNEXPECTED switch creation' }
function Remove-UoSwitch($Switch) { throw 'UNEXPECTED switch removal' }
function Set-UoMetric($Adapter,$Family,$Auto,$Metric) { throw 'UNEXPECTED metric change' }
function Set-AllEnabled {
    foreach ($f in $script:WbdHvFeatures) { $script:features[$f]='Enabled' }
}
function Inspect-Mock { Invoke-WbdUplink -Operation InspectHyperV | ConvertFrom-Json }
function Install-Mock([bool]$Local=$true,[bool]$Consent=$true,[string]$Device=$script:fixtureNic.InterfaceGuid.ToString('D')) {
    Invoke-WbdUplink -Operation InstallHyperV -AdapterId $Device -Local $Local -Confirmed $Consent | ConvertFrom-Json
}
$failed=0;$passed=0
function Case-Hv($Name,[scriptblock]$Run) {
    Reset-Hv
    try { & $Run; $script:passed++; Write-Output "PASS $Name" }
    catch { $script:failed++; Write-Output "FAIL $Name : $($_.Exception.Message)" }
}
Case-Hv 'Existing functional Windows client installation does not invoke DISM enable' {
    Set-AllEnabled; $script:ready=$true
    $r=Inspect-Mock; A ($r.Ok -and $r.HyperVState -eq 'Ready') 'pre-existing role usable'
    $r=Install-Mock; A ($r.HyperVState -eq 'Ready' -and $script:count -eq 0) 'idempotent'
}
Case-Hv 'Supported clean client requests only three missing features; restart and resume' {
    $r=Inspect-Mock; A ($r.Ok -and $r.Features.Count -eq 3 -and $r.HyperVState -eq 'CanInstall' -and $script:count -eq 0) 'inspect has no mutations'
    $r=Install-Mock; A ($r.Ok -and $r.HyperVState -eq 'RestartPending' -and $script:count -eq 1) 'confirmed Windows enable leaves network unchanged'
    A ((($script:passedNames | Sort-Object) -join ',') -ceq 'Microsoft-Hyper-V-Hypervisor,Microsoft-Hyper-V-Management-PowerShell,Microsoft-Hyper-V-Services') 'only needed features, no Hyper-V Manager'
    $r=Install-Mock; A ($r.HyperVState -eq 'RestartPending' -and $script:count -eq 1) 'does not re-enable pending components'
    Set-AllEnabled; $script:ready=$true
    $r=Invoke-WbdUplink -Operation List | ConvertFrom-Json
    A ($r.ResumeAdapter -eq $script:fixtureNic.InterfaceGuid.ToString('D') -and !$r.State) 'reopen remembers selection only, no network transaction'
    A ((Inspect-Mock).HyperVState -eq 'Ready') 'real service readiness after simulated reboot'
}
Case-Hv 'Only missing PowerShell installed when platform already enabled' {
    Set-AllEnabled; $script:features['Microsoft-Hyper-V-Management-PowerShell']='DisabledWithPayloadRemoved';$script:mode='Immediate'
    $r=Inspect-Mock
    A ($r.Features.Count -eq 1 -and $r.Features[0] -eq 'Microsoft-Hyper-V-Management-PowerShell') 'singleton remains JSON array'
    $r=Install-Mock; A ($r.HyperVState -eq 'Ready' -and $script:passedNames.Count -eq 1) 'ready only after service readback'
}
Case-Hv 'Pending prior Windows operation never enables again' {
    $script:features['Microsoft-Hyper-V-Services']='DisablePending'
    $r=Install-Mock; A ($r.HyperVState -eq 'RestartPending' -and $script:count -eq 0) 'restart-first'
}
Case-Hv 'Windows Home not changed even when names are present' {
    $script:windows.Home=$true
    $r=Install-Mock; A ($r.HyperVState -eq 'Unsupported' -and $script:count -eq 0 -and $script:read -eq 0) 'not an unofficial installation'
}
Case-Hv 'Missing virtualization compatibility blocks installation' {
    $script:hardware=$false
    $r=Install-Mock; A ($r.HyperVState -eq 'HardwareUnavailable' -and $script:count -eq 0) 'leave firmware unchanged'
}
Case-Hv 'Unknown Windows image with missing feature does not enable full role' {
    $script:features.Remove('Microsoft-Hyper-V-Services')
    $r=Install-Mock; A ($r.HyperVState -eq 'Unsupported' -and $script:count -eq 0) 'no broad fallback'
}
Case-Hv 'Windows Server can use an existing host but is not provisioned by this workflow' {
    $script:windows.Client=$false
    $r=Install-Mock; A ($r.HyperVState -eq 'Unsupported' -and $script:count -eq 0) 'no server feature changes'
    $script:ready=$true
    A ((Inspect-Mock).HyperVState -eq 'Ready') 'existing host reused'
}
Case-Hv 'DISM error does not report success or persist network changes' {
    $script:mode='DismError'
    $r=Install-Mock
    A (!$r.Ok -and $r.Message.Contains('feature store fixture error') -and !$script:resume -and !$r.State) 'actionable Windows result'
}
Case-Hv 'Remote, declined and reassigned adapter never mutate Windows' {
    $r=Install-Mock $false $true; A (!$r.Ok -and $script:count -eq 0) 'remote'
    $r=Install-Mock $true $false; A (!$r.Ok -and $script:count -eq 0) 'decline'
    $r=Install-Mock $true $true ([guid]::NewGuid().ToString('D')); A (!$r.Ok -and $script:count -eq 0) 'stale physical NIC'
}
Case-Hv 'Feature names enabled without a working VMMS are not sufficient' {
    Set-AllEnabled
    $r=Install-Mock; A ($r.HyperVState -eq 'Unavailable' -and $script:count -eq 0) 'no false readiness or BCD change'
}
Case-Hv 'Windows DISM restart receipt wins even before a pending feature state is readable' {
    $script:mode='RestartReceipt'
    $r=Install-Mock; A ($r.HyperVState -eq 'RestartPending' -and $script:resume -and !$r.State) 'explicit restart before network'
}
Case-Hv 'No successful readback and no restart receipt never continues' {
    $script:mode='NoReadback'
    $r=Install-Mock; A ($r.HyperVState -eq 'Unavailable' -and !$script:resume -and !$r.State) 'not reported as enabled'
}
Case-Hv 'Remembering an adapter retains pre-existing network transaction and vice versa' {
    $script:fixtureRegistry=@{Transaction='untouched';Other='keep'}
    function Test-Path($LiteralPath) { return ($LiteralPath -eq $script:WbdUpKey) }
    function New-Item($Path,[switch]$Force,$ErrorAction) { throw 'UNEXPECTED registry key replacement' }
    function New-ItemProperty($LiteralPath,$Name,$PropertyType,$Value,[switch]$Force) {
        A ($LiteralPath -eq $script:WbdUpKey -and $PropertyType -eq 'String') 'owned value only'
        $script:fixtureRegistry[$Name]=$Value
    }
    & $realSaveAdapter $script:fixtureNic.InterfaceGuid
    A ($script:fixtureRegistry.Transaction -eq 'untouched') 'resume never truncates prior transaction'
    & $realSetState ([pscustomobject]@{Version=1;Phase='active'})
    A ($script:fixtureRegistry.LastInstallAdapter -eq $script:fixtureNic.InterfaceGuid.ToString('D') -and
        $script:fixtureRegistry.Other -eq 'keep') 'saving transaction retains both other values'
}
if ($failed -ne 0) { throw "H3094_HYPERV_FAIL passed=$passed failed=$failed" }
Write-Output "H3094_HYPERV_PASS cases=$passed"
