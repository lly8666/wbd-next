# Stock DISM, only the GUI leaf, only a disposable GitHub-hosted Windows client job.
# Never touches the network adapter, boot config, platform, Hyper-V PowerShell module or user host.
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows' -or
    $env:GITHUB_JOB -ne 'client-without-manager') { throw 'not an authorized disposable Windows client lab job' }
. (Join-Path (Split-Path $PSScriptRoot) 'Backend.ps1')
$os=Get-UoHvWindows
$edition=(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' -Name EditionID).EditionID
if(!$os.Client -or $os.Home -or $edition -notin @('Enterprise','Professional')) {throw 'unexpected client edition'}
Import-UoWindowsDism
$gui='Microsoft-Hyper-V-Management-Clients'
$msc=Join-Path $env:WINDIR 'System32\virtmgmt.msc'
function Feature([string]$Id) {
    $rows=@(Dism\Get-WindowsOptionalFeature -Online -FeatureName $Id -ErrorAction Stop)
    if($rows.Count -ne 1 -or $rows[0].FeatureName -cne $Id){throw "unexpected optional feature response: $Id"}
    [string]$rows[0].State
}
function Sample-Defaults {
    @('0.0.0.0/0','::/0' | ForEach-Object { Get-NetRoute -DestinationPrefix $_ -ErrorAction SilentlyContinue } |
        ForEach-Object { "$($_.AddressFamily)|$($_.InterfaceIndex)|$($_.NextHop)|$($_.RouteMetric)" } | Sort-Object)
}
function Read-Core { foreach($id in $script:WbdHvFeatures) { Feature $id } }
$r=[ordered]@{
    source=$env:GITHUB_SHA; image=$env:ImageOS; image_version=$env:ImageVersion; arch=$env:RUNNER_ARCH; sku=$edition;
    feature_touched=$gui; initial=$(Feature $gui); initial_manager_file=$(Test-Path $msc);
    target_platform_ready_before=$(Test-UoHyperVReady);
    core_before=@(Read-Core); core_after=@(); disable_restart=$null; disabled=$null; disabled_manager_file=$null;
    host_capability_report='NotRun'; restoration='NotNeeded'; restored_manager_file=$null;
    core_restored=@(); default_route_unchanged=$false; status='NotVerified'; detail=''
}
$before=@(Sample-Defaults)
$attempt=$false
try {
    if($r.initial -ne 'Enabled' -or !$r.initial_manager_file -or !$r.target_platform_ready_before -or
        $r.core_before.Count -ne 3 -or @($r.core_before | Where-Object {$_ -ne 'Enabled'}).Count -or !$before.Count) {
        throw 'stock GUI/core/default route prerequisites not met; no system change'
    }
    $attempt=$true
    $disable=Dism\Disable-WindowsOptionalFeature -Online -FeatureName $gui -NoRestart -ErrorAction Stop
    $r.disable_restart=($disable.RestartNeeded -eq $true)
    $r.disabled=Feature $gui
    $r.disabled_manager_file=Test-Path $msc
    $r.core_after=@(Read-Core)
    if($r.disable_restart -or $r.disabled -ne 'Disabled' -or $r.disabled_manager_file) {
        throw 'GUI absence not proven without reboot'
    }
    if(($r.core_after -join ',') -cne ($r.core_before -join ',') -or !(Test-UoHyperVReady)) {
        throw 'core state differs or VMMS not ready after GUI-only change'
    }
    & (Join-Path $PSScriptRoot 'TestHostSwitchCapabilities.ps1') -Report 'capability-without-manager.json'
    $e=Get-Content -LiteralPath 'capability-without-manager.json' -Raw | ConvertFrom-Json
    $r.host_capability_report='Read'
    if ($e.hyperv_manager_file -or $e.program_inspect -ne 'Ready' -or
        $e.powershell_internal.status -ne 'Pass' -or !$e.powershell_internal.management_vnic -or !$e.powershell_internal.removed -or
        $e.wmi_no_ports.status -ne 'Pass' -or !$e.wmi_no_ports.removed -or
        $e.hcn_private.status -ne 'Pass' -or $e.hcn_private.cleanup -ne 'Pass') {
        throw 'one or more headless internal/private entry points not proved'
    }
    $r.status='Pass'
} catch { $r.detail=$_.Exception.Message }
finally {
    if($attempt) {
        try {
            if((Feature $gui) -ne 'Enabled') {
                $enable=Dism\Enable-WindowsOptionalFeature -Online -FeatureName $gui -NoRestart -ErrorAction Stop
                $r.restore_restart=($enable.RestartNeeded -eq $true)
            }
            $r.restoration=Feature $gui
            $r.restored_manager_file=Test-Path $msc
        } catch { $r.restoration='Failed'; $r.restore_detail=$_.Exception.Message }
    }
    $r.core_restored=@(Read-Core)
    $r.default_route_unchanged=(($before -join ';') -ceq ((Sample-Defaults) -join ';'))
    $r | ConvertTo-Json -Depth 6 | Set-Content -LiteralPath 'manager-component.json' -Encoding UTF8
    Get-Content -LiteralPath 'manager-component.json'
}
if(!$r.default_route_unchanged -or ($attempt -and (($r.core_restored -join ',') -cne ($r.core_before -join ',') -or
    $r.restoration -ne 'Enabled' -or !$r.restored_manager_file))) { throw 'restore/route readback did not meet disposable lab gate' }
Write-Output "H3110_GUI_COMPONENT status=$($r.status) state=$($r.disabled) file=$($r.disabled_manager_file) restoration=$($r.restoration)"
