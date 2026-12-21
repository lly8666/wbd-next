# No connection to the Actions transport: the target is created here on an internal-only switch.
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or
    $env:RUNNER_OS -ne 'Windows' -or $env:GITHUB_JOB -ne 'transparent-synthetic') {
    throw 'use only on this disposable, isolated hosted Windows experiment'
}
. (Join-Path (Split-Path $PSScriptRoot) 'Backend.ps1')
Add-Type -Path (Join-Path $PSScriptRoot 'HcnPrivateLab.cs') -ReferencedAssemblies 'System.Web.Extensions.dll'
$tag=[guid]::NewGuid().ToString('N')
$fixture='WBD-H3110-T-'+$tag
$control='WBD-H3110-C-'+$tag
$notes='WBD-H3110-QA-'+$tag
function Defaults {
    @(Get-UoDefaults 'IPv4')+@(Get-UoDefaults 'IPv6')
}
function Signature {
    @(Defaults | ForEach-Object { "$($_.AddressFamily)|$($_.InterfaceIndex)|$($_.NextHop)|$($_.RouteMetric)" } | Sort-Object)
}
function Get-OwnedExact([string]$Name) {
    @(Get-UoSwitches | Where-Object {$_.Name -ceq $Name})
}
function Undo-Lab([string]$Name,$Created) {
    $owned=@(Get-OwnedExact $Name)
    if($owned.Count) {
        if($owned.Count -ne 1 -or $owned[0].Notes -cne $notes -or ($Created -and $Created.Id -ne $owned[0].Id)) {
            throw 'will not remove an unowned or replaced switch'
        }
        Remove-UoSwitch $owned[0]
    }
    if(@(Get-OwnedExact $Name).Count) { throw 'owned switch still present after cleanup' }
}
function Read-HostBinding([string]$Name,$Readback) {
    for($n=0; $n -lt 16; $n++) {
        $sw=@(Get-OwnedExact $Name)
        if($sw.Count -eq 1) {
            $Readback.switch_visible=$true
            $Readback.switch_external=[string]$sw[0].SwitchType -eq 'External'
            if ($Readback.switch_external) {
                $key=Get-UoSwitchTargetKey $sw[0]
                $Readback.bound_exact=$key -in @(
                    ('id:'+([guid]$lab.InterfaceGuid).ToString('D').ToLowerInvariant()),
                    ('desc:'+$lab.InterfaceDescription)
                )
                $Readback.management_allowed=[bool]$sw[0].AllowManagementOS
                if ($Readback.bound_exact -and $Readback.management_allowed) {
                    $hostNic=Get-UoHost $sw[0]
                    $Readback.real_host_adapter=($null -ne $hostNic -and $hostNic.ifIndex -gt 0 -and !$hostNic.HardwareInterface)
                    if($Readback.real_host_adapter) { return }
                }
            }
        }
        Start-Sleep -Milliseconds 250
    }
}
function Assert-LabUplink($Nic) {
    if (!$Nic -or $Nic.Name -cne "vEthernet ($fixture)" -or $Nic.HardwareInterface -or
        [guid]$Nic.InterfaceGuid -eq [guid]::Empty -or $Nic.InterfaceDescription -notlike 'Hyper-V Virtual Ethernet*' -or
        @((Defaults) | Where-Object { $_.InterfaceIndex -eq $Nic.ifIndex }).Count -or
        @((Get-UoAddresses $Nic) | Where-Object { $_.IPAddress -notmatch '^(fe80:|169\.254\.)' }).Count) {
        throw 'synthetic target identity or isolation not proven; no external type requested'
    }
}
$before=@(Signature)
if(!$before.Count -or !(Test-UoHyperVReady)) { throw 'host prerequisites not met' }
$p=$null;$s=$null
$out=[ordered]@{source=$env:GITHUB_SHA; sku=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').EditionID;
    architecture=$env:RUNNER_ARCH; fixture='Internal software adapter only'; physical_uplink_attempted=$false; real_traffic='NotRun';
    hcn=$null; hcn_binding=[ordered]@{switch_visible=$false;switch_external=$false;bound_exact=$false;management_allowed=$false;real_host_adapter=$false};
    powershell=[ordered]@{attempted=$false;switch_visible=$false;switch_external=$false;bound_exact=$false;management_allowed=$false;real_host_adapter=$false;error=''};
    default_route_unchanged=$false; cleanup=$false; error=''}
try {
    $p=New-VMSwitch -SwitchType Internal -Name $fixture -Notes $notes -ErrorAction Stop
    $lab=$null
    for($j=0;$j -lt 25;$j++){
        $rows=@(Get-NetAdapter -IncludeHidden -Name "vEthernet ($fixture)" -ErrorAction SilentlyContinue)
        if($rows.Count -eq 1 -and [string]$rows[0].Status -eq 'Up') {$lab=$rows[0];break}
        Start-Sleep -Milliseconds 300
    }
    Assert-LabUplink $lab
    $observer=[Action[string]]{param($n) Read-HostBinding $n $out.hcn_binding}
    $out.hcn=[WbdHcnPrivateLab]::RunSyntheticTransparent($lab.Name,[guid]$lab.InterfaceGuid,$observer)
    if($out.hcn.cleanup -notin @('Pass','NotNeeded')) {throw 'HCN could not prove cleanup'}
    if(($before -join ';') -cne ((Signature) -join ';')) {throw 'route changed after HCN, do not proceed'}
    $lab=Get-NetAdapter -IncludeHidden -Name "vEthernet ($fixture)" -ErrorAction Stop
    Assert-LabUplink $lab
    try {
        $out.powershell.attempted=$true
        $s=New-UoSwitch $lab $control $notes
        Read-HostBinding $control $out.powershell
    } catch {$out.powershell.error=$_.Exception.Message}
} catch {$out.error=$_.Exception.Message}
finally {
    try { Undo-Lab $control $s; Undo-Lab $fixture $p; $out.cleanup=$true }
    catch { $out.cleanup_detail=$_.Exception.Message }
    $out.default_route_unchanged=($before -join ';') -ceq ((Signature) -join ';')
    $out | ConvertTo-Json -Depth 7 | Set-Content -LiteralPath synthetic-transparent.json -Encoding UTF8
    Get-Content -LiteralPath synthetic-transparent.json
}
if(!$out.cleanup -or !$out.default_route_unchanged -or $out.error) {throw 'isolation/readback not verified; see report'}
