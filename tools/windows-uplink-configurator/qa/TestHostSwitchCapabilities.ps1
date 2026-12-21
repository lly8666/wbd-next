# Test-only: never select an uplink, install an OS component, edit the SKU, or launch mmc.
param([Parameter(Mandatory=$true)][string]$Report)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows') {
    throw 'Use only on a disposable GitHub-hosted Windows job.'
}
. (Join-Path (Split-Path $PSScriptRoot) 'Backend.ps1')
$ns = 'root\virtualization\v2'
function Try-Read([scriptblock]$Run) {
    try { [ordered]@{status='Read'; value=(& $Run); code=''} }
    catch { [ordered]@{status='Unavailable'; value=$null; code=('0x{0:X8}' -f $_.Exception.HResult); error=$_.FullyQualifiedErrorId} }
}
function Assert-Lab([bool]$Condition,[string]$Reason) { if (!$Condition) { throw $Reason } }
function Get-DefaultSignature {
    @('0.0.0.0/0','::/0' | ForEach-Object { Get-NetRoute -DestinationPrefix $_ -ErrorAction SilentlyContinue } |
        ForEach-Object { "$($_.AddressFamily)|$($_.InterfaceIndex)|$($_.NextHop)|$($_.RouteMetric)" } | Sort-Object)
}
function Invoke-SkuFixtures {
    # Child-scope functions simulate inventory, not Windows edition or component mutations.
    function Get-CimInstance { [pscustomobject]@{ProductType=1;Version='10.0.26100';DataExecutionPrevention_Available=$true} }
    function Get-ItemProperty { [pscustomobject]@{EditionID=$sku} }
    function Test-UoHvHardware { $true }
    function Test-UoHyperVReady { $available }
    function Get-UoHvInventory {
        foreach ($feature in $script:WbdHvFeatures) {
            [pscustomobject]@{FeatureName=$feature;State=$featureStates}
        }
        [pscustomobject]@{FeatureName='VirtualMachinePlatform';State='Enabled'}
        [pscustomobject]@{FeatureName='Microsoft-Hyper-V-Management-Clients';State='Disabled'}
    }
    function Get-UoState {}
    function Enable-UoHvSet { throw 'unexpected actual optional-feature enable' }
    function New-UoSwitch { throw 'unexpected actual external switch creation' }
    function Set-UoState { throw 'unexpected actual state change' }
    $cases=@(
        @('Core','Enabled',$true,'Unsupported'),
        @('CoreN','Disabled',$false,'Unsupported'),
        @('CoreSingleLanguage','Disabled',$false,'Unsupported'),
        @('Professional','Enabled',$true,'Ready'),
        @('Professional','Enabled',$false,'Unavailable'),
        @('Professional','Disabled',$false,'CanInstall'),
        @('Professional','EnablePending',$false,'RestartPending')
    )
    foreach($c in $cases) {
        $sku=$c[0]; $featureStates=$c[1]; $available=$c[2]
        $r=Invoke-WbdUplink -Operation InspectHyperV | ConvertFrom-Json
        Assert-Lab ($r.Ok -and $r.HyperVState -eq $c[3]) "SKU fixture failed for $sku ($featureStates/$available)"
        if($r.HyperVState -eq 'CanInstall') {
            Assert-Lab (@($r.Features).Count -eq 3 -and 'Microsoft-Hyper-V-Management-Clients' -notin $r.Features) 'unexpected request for GUI'
        } else { Assert-Lab (@($r.Features).Count -eq 0) 'unexpected request for component enabling' }
        [ordered]@{edition=$sku;fixture_only=$true;platform_features=$featureStates;vmms_provider=$available;
            manager_enabled=$false;virtual_machine_platform=$true;plan=$r.HyperVState}
    }
}
function Test-HeadlessInternal {
    $r=[ordered]@{status='NotRun';error='';created=$false;management_vnic=$false;removed=$false;switch_type='Internal'}
    if (!(Test-UoHyperVReady)) { $r.error='local PowerShell/VMMS provider not ready'; return $r }
    $name='WBD-H3110-I-'+[guid]::NewGuid().ToString('N')
    $sw=$null
    try {
        $sw=New-VMSwitch -Name $name -SwitchType Internal -Notes $name -ErrorAction Stop
        $r.created=($sw.Name -ceq $name -and [string]$sw.SwitchType -eq 'Internal' -and [guid]$sw.Id -ne [guid]::Empty)
        Assert-Lab $r.created 'PowerShell returned wrong internal switch'
        # Check an actual host port and real Windows adapter; switch creation alone is not enough.
        for($n=0; $n -lt 20; $n++) {
            $p=@(Get-VMNetworkAdapter -ManagementOS -ErrorAction Stop | Where-Object {$_.SwitchName -ceq $name})
            $a=@(Get-NetAdapter -IncludeHidden -Name "vEthernet ($name)" -ErrorAction SilentlyContinue)
            if($p.Count -eq 1 -and $a.Count -eq 1 -and !$a[0].HardwareInterface -and $a[0].ifIndex -gt 0) {
                $r.management_vnic=$true; break
            }
            Start-Sleep -Milliseconds 300
        }
        Assert-Lab $r.management_vnic 'no real management OS vEthernet'
        $r.status='Pass'
    } catch { $r.status='NotVerified'; $r.error=$_.Exception.Message }
    finally {
        $own=@(Get-VMSwitch -ErrorAction Stop | Where-Object {$_.Name -ceq $name})
        if($own.Count) {
            Assert-Lab ($own.Count -eq 1 -and $own[0].Notes -ceq $name -and [string]$own[0].SwitchType -eq 'Internal' -and
                (!$sw -or $own[0].Id -eq $sw.Id)) 'will not remove unowned PowerShell switch'
            Remove-VMSwitch -VMSwitch $own[0] -Force -Confirm:$false -ErrorAction Stop
        }
        $r.removed=@(Get-VMSwitch -ErrorAction Stop | Where-Object {$_.Name -ceq $name}).Count -eq 0
        Assert-Lab $r.removed 'owned internal switch still present'
    }
    return $r
}
function Complete-WmiJob($Result) {
    if($Result.ReturnValue -eq 0) { return }
    if($Result.ReturnValue -ne 4096) { throw "WMI return $($Result.ReturnValue)" }
    $job=[wmi]$Result.Job
    for($n=0; $n -lt 25; $n++) {
        $job.Get()
        if ($job.JobState -eq 7) {
            if($job.ErrorCode) { throw "WMI job error $($job.ErrorCode)" }; return
        }
        if ($job.JobState -in @(8,9,10)) { throw "WMI job state $($job.JobState), error $($job.ErrorCode)" }
        Start-Sleep -Milliseconds 300
    }
    throw 'timed out waiting for WMI job'
}
function Test-WmiPrivate {
    $r=[ordered]@{status='NotRun';error='';created=$false;removed=$false;switch_type='NoPorts'}
    try {
        $s=@(Get-WmiObject -Namespace $ns -Class Msvm_VirtualEthernetSwitchManagementService -ErrorAction Stop)
        if($s.Count -ne 1) { $r.error='no unique virtual switch management service'; return $r }
    } catch { $r.error=$_.FullyQualifiedErrorId; return $r }
    $name='WBD-H3110-W-'+[guid]::NewGuid().ToString('N')
    try {
        $c=Get-WmiObject -List -Namespace $ns -Class Msvm_VirtualEthernetSwitchSettingData -ErrorAction Stop
        $setting=$c.CreateInstance()
        $setting.ElementName=$name
        Complete-WmiJob ($s[0].DefineSystem($setting.GetText([System.Management.TextFormat]::WmiDtd20),$null,$null))
        $r.created=@(Get-WmiObject -Namespace $ns -Class Msvm_VirtualEthernetSwitch -Filter "ElementName='$name'" -ErrorAction Stop).Count -eq 1
        Assert-Lab $r.created 'WMI define succeeded without readback'
        $r.status='Pass'
    } catch { $r.status='NotVerified'; $r.error=$_.Exception.Message }
    finally {
        $prior=@(Get-WmiObject -Namespace $ns -Class Msvm_VirtualEthernetSwitch -Filter "ElementName='$name'" -ErrorAction Stop)
        if($prior.Count) {
            Assert-Lab ($prior.Count -eq 1) 'ambiguous owned WMI switch'
            Complete-WmiJob ($s[0].DestroySystem($prior[0].Path.Path))
        }
        $r.removed=@(Get-WmiObject -Namespace $ns -Class Msvm_VirtualEthernetSwitch -Filter "ElementName='$name'" -ErrorAction Stop).Count -eq 0
        Assert-Lab $r.removed 'owned WMI switch still present'
    }
    return $r
}
Add-Type -Path (Join-Path $PSScriptRoot 'HcnPrivateLab.cs') -ReferencedAssemblies 'System.Web.Extensions.dll'
$os=Get-CimInstance Win32_OperatingSystem
$reg=Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$features=@(Get-UoHvInventory | Where-Object {$_.FeatureName -match '^Microsoft-Hyper-V|^VirtualMachinePlatform$|^HypervisorPlatform$|^Containers$'} |
    Sort-Object FeatureName | ForEach-Object { [ordered]@{id=$_.FeatureName;state=[string]$_.State} })
$serverRoles=if(Get-Command Get-WindowsFeature -ErrorAction SilentlyContinue) {
    @(Get-WindowsFeature -Name 'Hyper-V','Hyper-V-Tools','Hyper-V-PowerShell','Containers' -ErrorAction Stop |
        ForEach-Object { [ordered]@{id=$_.Name;state=[string]$_.InstallState} })
} else { @() }
$services=@('vmms','hns','vmcompute' | ForEach-Object {
    $s=Get-Service $_ -ErrorAction SilentlyContinue
    [ordered]@{id=$_;state=$(if($s){[string]$s.Status}else{'Absent'})}
})
$driver=@('vmswitch','vmsmp','vmbus' | ForEach-Object {
    $d=Get-CimInstance Win32_SystemDriver -Filter "Name='$_'"
    [ordered]@{id=$_;state=$(if($d){[string]$d.State}else{'Absent'})}
})
$defaultBefore=Get-DefaultSignature
$defaultCount=@($defaultBefore).Count
Assert-Lab ($defaultCount -gt 0) 'could not snapshot the hosted runner default route'
$bindings=Try-Read {
    @(Get-NetAdapterBinding -ComponentID vms_pp -AllBindings -ErrorAction Stop | Group-Object Enabled |
        ForEach-Object { [ordered]@{enabled=$_.Name;count=$_.Count} })
}
$module=Get-UoHyperV
$ui=Test-Path (Join-Path $env:WINDIR 'System32\virtmgmt.msc')
$hv=Invoke-WbdUplink -Operation InspectHyperV | ConvertFrom-Json
# Keep actual platform probes separate from our Home and Pro fixtures.
$fixtures=@(Invoke-SkuFixtures)
$hvRead=Try-Read { @(Get-VMSwitch -ErrorAction Stop).Count }
$wmiRead=Try-Read { @(Get-CimInstance -Namespace $ns -ClassName Msvm_VirtualEthernetSwitchManagementService -ErrorAction Stop).Count }
$private=[WbdHcnPrivateLab]::Run()
Write-Output ("H3110_HCN_PRIVATE " + ($private | ConvertTo-Json -Compress))
Assert-Lab ($private['cleanup'] -in @('Pass','NotNeeded')) 'owned HCN resource cleanup failed'
$headless=Test-HeadlessInternal
$wmi=Test-WmiPrivate
$after=Get-DefaultSignature
Assert-Lab (($defaultBefore -join ';') -ceq ($after -join ';')) 'default route snapshot changed'
$result=[ordered]@{
    source=$env:GITHUB_SHA; runner_image=$env:ImageOS; runner_image_version=$env:ImageVersion;
    architecture=$env:RUNNER_ARCH; sku=$reg.EditionID; caption=$os.Caption; product_type=$os.ProductType; build=$os.BuildNumber;
    hypervisor_seen=(Get-CimInstance Win32_ComputerSystem).HypervisorPresent;
    optional_features=@($features); server_features=@($serverRoles); services=$services; driver_services=$driver; vms_pp_binding_counts=$bindings;
    hns_inbox_present=(Test-Path (Join-Path $env:WINDIR 'System32\ComputeNetwork.dll'));
    hyperv_manager_file=$ui; powershell_module=$module; powershell_read=$hvRead; wmi_read=$wmiRead;
    program_inspect_ok=$hv.Ok; program_inspect=$hv.HyperVState; program_feature_plan=@($hv.Features); sku_fixtures=$fixtures;
    hcn_private=$private; powershell_internal=$headless; wmi_no_ports=$wmi; default_route_unchanged=$true;
    host_external_create='NotRun'; physical_wbd_traffic='NotRun'; system_components_changed=$false; mmc_used=$false
}
$result | ConvertTo-Json -Depth 10 | Set-Content -LiteralPath $Report -Encoding UTF8
Get-Content -LiteralPath $Report
Write-Output "H3110_CAPABILITY_REPORT cases=$($fixtures.Count) sku=$($result.sku) hcn_private=$($private['status']) internal=$($headless.status) wmi=$($wmi.status)"
