# Windows PowerShell 5.1. Only inbox Hyper-V via Windows servicing; no WinXDP driver or WBD changes.
$script:WbdHvFeatures = @('Microsoft-Hyper-V-Hypervisor','Microsoft-Hyper-V-Services','Microsoft-Hyper-V-Management-PowerShell')
$script:WbdUpKey = 'HKLM:\SOFTWARE\WBD-Uplink-Setup'
$script:WbdRestorableBindings = @('ms_tcpip','ms_tcpip6')
$script:WbdLegacyUpKey = ''
$script:WbdStateKey = $script:WbdUpKey
function Read-UoTransaction([string]$Key) {
    if (Test-Path -LiteralPath $Key) {
        Get-ItemProperty -LiteralPath $Key -Name Transaction -ErrorAction SilentlyContinue
    }
}
function Get-UoState {
    $script:WbdStateKey = $script:WbdUpKey
    $rec = Read-UoTransaction $script:WbdStateKey
    # The integrated client can finish old standalone WBD transactions
    # in their original namespace. No ownership is inferred from a name.
    if ($null -eq $rec -and $script:WbdLegacyUpKey) {
        $legacy = Read-UoTransaction $script:WbdLegacyUpKey
        if ($null -ne $legacy) {
            $rec = $legacy
            $script:WbdStateKey = $script:WbdLegacyUpKey
        }
    }
    if ($null -eq $rec) { return }
    $state = $rec.Transaction | ConvertFrom-Json -ErrorAction Stop
    $phases=@('creating','configuring','active')
    if ($state.Version -eq 2 -and $state.Owned) { $phases+=@('removing','restoring') }
    $good = $state.Version -in @(1,2) -and [string]$state.AdapterId -match '^[0-9a-f-]{36}$' -and
        $state.Phase -in $phases -and $state.Owned -is [bool]
    if (-not $good -or ($state.Owned -and ($state.Name -notmatch '^WBD-Uplink-[0-9a-f]{12}$' -or $state.Marker -notmatch '^WBD-UPLINK/[0-9a-f]{32}$')) -or
        ($state.SwitchId -and [string]$state.SwitchId -notmatch '^[0-9a-f-]{36}$') -or
        (!$state.Owned -and !$state.SwitchId) -or ($state.VnicId -and [string]$state.VnicId -notmatch '^[0-9a-f-]{36}$')) {
        throw '现有配置记录不完整。未删除任何交换机；请保留记录排查。'
    }
    $families = @()
    foreach ($m in @($state.Metrics)) {
        if ($m.Family -notin @('IPv4','IPv6') -or $m.Family -in $families -or
            $m.Auto -notin @('Enabled','Disabled') -or $m.Old -lt 0 -or $m.Old -gt 65535 -or
            $m.New -ne 1 -or !$state.VnicId) { throw '接口设置记录不完整。未处理未知配置。' }
        $families += $m.Family
    }
    if ($state.Version -eq 2) {
        if (([string]$state.UplinkKey).Length -gt 2048 -or
            ($state.Phase -in @('removing','restoring') -and (!$state.SwitchId -or !$state.UplinkKey))) {
            throw '物理出口记录不完整；不修改网卡。'
        }
        $b=$state.Physical
        if ($state.Owned -and (!$b -or $b.DhcpV4 -isnot [bool] -or $b.RenewTried -isnot [bool] -or
            @($b.Before | Where-Object {$_ -notin $script:WbdRestorableBindings}).Count -or
            @($b.DisabledBySwitch | Where-Object {$_ -notin @($b.Before)}).Count -or
            @($b.Families | Where-Object {$_ -notin @('IPv4','IPv6')}).Count)) {
            throw '物理网卡恢复记录不完整；不会重置 Windows 网络。'
        }
    }
    return $state
}
function Ensure-UoRegistry([string]$Key=$script:WbdUpKey) {
    # Registry New-Item -Force truncates an existing key. The selection and transaction must coexist.
    if (!(Test-Path -LiteralPath $Key)) { $null = New-Item -Path $Key -ErrorAction Stop }
}
function Set-UoState($State) {
    Ensure-UoRegistry $script:WbdStateKey
    $value = $State | ConvertTo-Json -Depth 5 -Compress
    $null = New-ItemProperty -LiteralPath $script:WbdStateKey -Name Transaction -PropertyType String -Value $value -Force
}
function Clear-UoState { Remove-ItemProperty -LiteralPath $script:WbdStateKey -Name Transaction -ErrorAction Stop }
function Get-UoAdapterList {
    @(Get-NetAdapter -IncludeHidden -ErrorAction Stop)
}
function Get-UoPhysical {
    @(Get-UoAdapterList | Where-Object { $_.HardwareInterface -and $_.MediaType -ne 'Loopback' })
}
function Get-UoHyperV {
    $null -ne (Get-Module -ListAvailable -Name Hyper-V | Select-Object -First 1)
}
function Get-UoSwitches { @(Get-VMSwitch -ErrorAction Stop) }
function Test-UoHyperVReady {
    try {
        if (!(Get-UoHyperV) -or (Get-Service -Name vmms -ErrorAction Stop).Status -ne 'Running') { return $false }
        $null = @(Get-UoSwitches) # The module or service alone does not prove the local provider works.
        return $true
    } catch { return $false }
}
function Get-UoHvWindows {
    $os = Get-CimInstance -ClassName Win32_OperatingSystem -ErrorAction Stop
    $ed = (Get-ItemProperty -LiteralPath 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion' -Name EditionID -ErrorAction Stop).EditionID
    [pscustomobject]@{Client=($os.ProductType -eq 1 -and ([version]$os.Version).Major -eq 10);
        Home=($ed -match '^(Core|Starter|Cloud)');Dep=($os.DataExecutionPrevention_Available -eq $true)}
}
function Test-UoHvHardware($Windows) {
    $hostOs = Get-CimInstance -ClassName Win32_ComputerSystem -ErrorAction Stop
    # Hyper-V/VBS can mask the CPU virtualization flags after a hypervisor starts.
    if ($hostOs.HypervisorPresent -eq $true) { return $true }
    $cpu = @(Get-CimInstance -ClassName Win32_Processor -ErrorAction Stop)
    return ($Windows.Dep -and $cpu.Count -gt 0 -and @($cpu | Where-Object {
        $_.VirtualizationFirmwareEnabled -ne $true -or $_.SecondLevelAddressTranslationExtensions -ne $true -or
        $_.VMMonitorModeExtensions -ne $true
    }).Count -eq 0)
}
function Import-UoWindowsDism {
    $system = [Environment]::GetFolderPath([Environment+SpecialFolder]::System)
    $windowsModule = Join-Path $system 'WindowsPowerShell\v1.0\Modules\Dism\Dism.psd1'
    Import-Module -Name $windowsModule -ErrorAction Stop
}
function Get-UoHvInventory {
    Import-UoWindowsDism
    Dism\Get-WindowsOptionalFeature -Online -ErrorAction Stop
}
function Enable-UoHvSet([string[]]$Names) {
    if (!$Names.Count -or @($Names | Where-Object {$_ -notin $script:WbdHvFeatures}).Count) { throw 'Windows 组件清单不匹配。' }
    Import-UoWindowsDism
    # -All adds required parents, not an explicit request for every Hyper-V client/tool.
    # Only Windows servicing accesses the component store / update source already chosen by Windows.
    Dism\Enable-WindowsOptionalFeature -Online -FeatureName $Names -All -NoRestart -ErrorAction Stop
}
function New-UoHvPlan([string]$State,[string]$Message,[string[]]$Features=@()) {
    [pscustomobject]@{State=$State;Message=$Message;Features=@($Features)}
}
function Get-UoHvPlan {
    $windows = Get-UoHvWindows
    if ($windows.Home) {
        return (New-UoHvPlan 'Unsupported' '微软不支持在此版本（如 Windows 家庭版）安装 Hyper-V 角色。即使有 HCN/WSL 虚拟网卡，本工具也不会据此创建外部交换机或更改网卡。')
    }
    if (!$windows.Client) {
        if (Test-UoHyperVReady) { return (New-UoHvPlan 'Ready' '现有 Hyper-V 可用。') }
        return (New-UoHvPlan 'Unsupported' '自动启用仅用于受支持的 Windows 10/11 客户端。此机器的现有 Hyper-V 未就绪。')
    }
    $inventory = @(Get-UoHvInventory)
    $missing = @(); $pending = $false
    foreach ($f in $script:WbdHvFeatures) {
        $rows = @($inventory | Where-Object { $_.FeatureName -eq $f })
        if ($rows.Count -ne 1) { return (New-UoHvPlan 'Unsupported' '该 Windows 映像未提供所需的原生 Hyper-V 组件；未更改系统。') }
        switch ([string]$rows[0].State) {
            'Enabled' {}
            {$_ -in @('EnablePending','DisablePending')} { $pending=$true }
            {$_ -in @('Disabled','DisabledWithPayloadRemoved')} { $missing+=$f }
            default { return (New-UoHvPlan 'Unavailable' 'Windows 组件处于无法识别的状态；请先完成 Windows 更新，再重新检查。') }
        }
    }
    if ($pending) { return (New-UoHvPlan 'RestartPending' 'Hyper-V 组件有待重启的更改。请保存工作，手动重启 Windows 后重新打开工具。') }
    if (!$missing.Count) {
        if (Test-UoHyperVReady) { return (New-UoHvPlan 'Ready' '现有 Hyper-V 可用。') }
        return (New-UoHvPlan 'Unavailable' 'Hyper-V 组件已启用，但本机交换机服务未就绪。请检查 Windows 是否已重启、虚拟化和 Hyper-V 服务状态；工具不改启动项。')
    }
    if (!(Test-UoHvHardware $windows)) {
        return (New-UoHvPlan 'HardwareUnavailable' '未能确认虚拟化、SLAT 和 NX/DEP 可用。请检查 BIOS/UEFI；若在虚拟机内，需宿主机提供嵌套虚拟化。未修改系统。')
    }
    return (New-UoHvPlan 'CanInstall' '缺少 Hyper-V 所需组件，可以由 Windows 启用缺项。' $missing)
}
function Get-UoResumeAdapter {
    if (!(Test-Path -LiteralPath $script:WbdUpKey)) { return '' }
    $v = Get-ItemProperty -LiteralPath $script:WbdUpKey -Name LastInstallAdapter -ErrorAction SilentlyContinue
    [guid]$selection=[guid]::Empty
    if ($v -and [guid]::TryParse([string]$v.LastInstallAdapter,[ref]$selection) -and $selection -ne [guid]::Empty) {
        return $selection.ToString('D')
    }
    return ''
}
function Save-UoResumeAdapter([guid]$Id) {
    Ensure-UoRegistry
    $null = New-ItemProperty -LiteralPath $script:WbdUpKey -Name LastInstallAdapter -PropertyType String -Value $Id.ToString('D') -Force
}
function Install-UoMinimalHyperV([string]$AdapterId,[bool]$Local,[bool]$Confirmed) {
    Assert-UoLocalChange $Local $Confirmed
    $adapter = Resolve-UoAdapter $AdapterId
    $before = Get-UoHvPlan
    if ($before.State -ne 'CanInstall') { return $before }
    try {
        $receipt = @(Enable-UoHvSet $before.Features)
    } catch {
        throw ('Windows 未确认组件启用完成。请查系统的 Windows 更新或组件源，勿反复手动改网络；可重开工具读取状态。明细：'+$_.Exception.Message)
    }
    $reboot = @($receipt | Where-Object { $_.RestartNeeded -eq $true }).Count -gt 0
    $after = if (!$reboot) { Get-UoHvPlan }
    if ($reboot -or $after.State -in @('RestartPending','Ready')) {
        $resume=''
        try { Save-UoResumeAdapter ([guid]$adapter.InterfaceGuid) }
        catch { $resume=' 未保存网卡选择，重开后请重新选择。' }
        if ($reboot -or $after.State -eq 'RestartPending') {
            return (New-UoHvPlan 'RestartPending' ('已请求 Windows 启用所需组件。请保存工作并手动重启，重开工具后继续配置网卡。未创建交换机。'+$resume))
        }
        return (New-UoHvPlan 'Ready' ('Hyper-V 已可用。'+$resume))
    }
    return (New-UoHvPlan 'Unavailable' ('Windows 未确认可创建交换机，未改网卡。'+$after.Message))
}
function Get-UoBinding($Adapter,$Component) {
    @(Get-NetAdapterBinding -Name $Adapter.Name -AllBindings -ComponentID $Component -ErrorAction SilentlyContinue |
        Where-Object { $_.Name -eq $Adapter.Name })
}
function Get-UoIpRows($Adapter,$Family) {
    @(Get-NetIPInterface -InterfaceIndex $Adapter.ifIndex -AddressFamily $Family -ErrorAction SilentlyContinue)
}
function Get-UoDefaults($Family) {
    $prefix = if ($Family -eq 'IPv6') { '::/0' } else { '0.0.0.0/0' }
    @(Get-NetRoute -AddressFamily $Family -DestinationPrefix $prefix -PolicyStore ActiveStore -ErrorAction SilentlyContinue)
}
function Get-UoAddresses($Adapter) {
    @(Get-NetIPAddress -InterfaceIndex $Adapter.ifIndex -ErrorAction SilentlyContinue)
}
function Assert-UoDhcpOnly($Adapter) {
    # Only modifying a new external Wi-Fi/Ethernet switch: leave hand-managed IP, DNS and static routes alone.
    foreach ($a in @(Get-UoAddresses $Adapter)) {
        if ($a.PrefixOrigin -eq 'Manual' -and $a.IPAddress -notmatch '^(fe80:|169\.254\.)') {
            throw '所选网卡有手工 IP 配置。不会自动迁移或覆盖，请先由管理员处理。'
        }
    }
    $id = ([guid]$Adapter.InterfaceGuid).ToString('B')
    foreach ($svc in @('Tcpip','Tcpip6')) {
        $path = "HKLM:\SYSTEM\CurrentControlSet\Services\$svc\Parameters\Interfaces\$id"
        $p = Get-ItemProperty -LiteralPath $path -Name NameServer -ErrorAction SilentlyContinue
        if ($p -and $p.NameServer) { throw '所选网卡有手工 DNS。不会自动迁移或覆盖。' }
    }
    $custom = @(Get-NetRoute -InterfaceIndex $Adapter.ifIndex -PolicyStore PersistentStore -ErrorAction SilentlyContinue |
        Where-Object { [string]$_.Protocol -eq 'NetMgmt' })
    if ($custom.Count) { throw '所选网卡有持久手工路由，未改设置。' }
}
function Find-UoExisting($Adapter,$Switches) {
    $description = [string]$Adapter.InterfaceDescription
    $id = ([guid]$Adapter.InterfaceGuid).ToString('D')
    $unique = @(Get-UoPhysical | Where-Object { $_.InterfaceDescription -eq $description }).Count -eq 1
    $matches = @($Switches | Where-Object {
        if ($_.SwitchType -ne 'External') { return $false }
        $ids = @(@($_.NetAdapterInterfaceGuid)+@($_.NetAdapterInterfaceGuids) |
            Where-Object { $_ -and [string]$_ -ne [guid]::Empty.ToString() } |
            ForEach-Object { ([string]$_).Trim('{}') })
        if ($ids.Count) { return $id -in $ids }
        return $unique -and ((@($_.NetAdapterInterfaceDescription)+@($_.NetAdapterInterfaceDescriptions)) -contains $description)
    })
    if ($matches.Count -gt 1) { throw '有多个外部交换机关联到所选网卡，未自动选其中一个。' }
    if ($matches.Count -eq 1) {
        if (!$matches[0].AllowManagementOS) { throw '该外部交换机没有启用宿主机共享。不会修改已有交换机。' }
        return $matches[0]
    }
    foreach ($comp in @('ms_bridge','ms_bridgemp','vms_pp','ms_vms_pp')) {
        if (@(Get-UoBinding $Adapter $comp | Where-Object { $_.Enabled }).Count) {
            throw '所选网卡已接入网桥或外部交换机，但无法核实对应关系。不会叠建第二个交换机。'
        }
    }
}
function New-UoSwitch($Adapter,$Name,$Marker) {
    # Use PowerShell's parameter interface, never concatenate a command from an adapter name.
    New-VMSwitch -Name $Name -NetAdapterName $Adapter.Name -AllowManagementOS $true -Notes $Marker -ErrorAction Stop
}
function Get-UoHost($Switch) {
    $management = @(Get-VMNetworkAdapter -ManagementOS -ErrorAction Stop | Where-Object { $_.SwitchName -eq $Switch.Name })
    $macs = @($management | ForEach-Object { ([string]$_.MacAddress -replace '[^0-9A-Fa-f]','').ToUpperInvariant() } |
        Where-Object { $_ -match '^[0-9A-F]{12}$' -and $_ -ne '000000000000' })
    if (!$macs.Count) { return }
    $same = @(Get-UoAdapterList | Where-Object {
        !$_.HardwareInterface -and $_.InterfaceDescription -match 'Hyper-V Virtual Ethernet' -and
            (([string]$_.MacAddress -replace '[^0-9A-Fa-f]','').ToUpperInvariant() -in $macs)
    })
    if ($same.Count -eq 1) { return $same[0] }
    $primary = @($same | Where-Object { $_.Name -eq ('vEthernet ('+$Switch.Name+')') })
    if ($primary.Count -eq 1) { return $primary[0] }
    if ($same.Count -gt 1) { throw '该外部交换机有多个宿主 vEthernet，不能确认唯一出口。' }
}
function Get-UoOwnedGuests($Switch) {
    @(Get-VMNetworkAdapter -All -ErrorAction Stop | Where-Object { !$_.IsManagementOS -and $_.SwitchName -eq $Switch.Name })
}
function Get-UoExtraHosts($Switch) {
    $hosts = @(Get-VMNetworkAdapter -ManagementOS -ErrorAction Stop | Where-Object { $_.SwitchName -eq $Switch.Name })
    if ($hosts.Count -gt 1) { return $hosts }
}
function Remove-UoSwitch($Switch) {
    # Hyper-V generated ID (Switch object) only; unfamiliar names are never passed for deletion.
    Remove-VMSwitch -VMSwitch $Switch -Force -ErrorAction Stop | Out-Null
}
function Set-UoMetric($Adapter,$Family,$Auto,$Metric) {
    $args = @{InterfaceIndex=$Adapter.ifIndex; AddressFamily=$Family; AutomaticMetric=$Auto; ErrorAction='Stop'}
    if ($Auto -eq 'Disabled') { $args.InterfaceMetric=[int]$Metric }
    Set-NetIPInterface @args | Out-Null
}
function Assert-UoLocalChange([bool]$Local,[bool]$Confirmed) {
    if (!$Local -or !$Confirmed) { throw '安装、配置与撤销必须在这台电脑本机确认后操作。' }
    $p = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
    if (!$p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw '需要 Windows 管理员权限。' }
    if (Get-Process -Name wbd-client,wbd-client-embedded -ErrorAction SilentlyContinue) {
        throw 'WBD 客户端正在使用网络。请先在 WBD 里断开，让它完成原有 Stop。'
    }
}
function Assert-UoChange([bool]$Local,[bool]$Confirmed) {
    Assert-UoLocalChange $Local $Confirmed
    if (!(Test-UoHyperVReady)) { throw 'Hyper-V 的本机交换机服务尚未就绪。未修改网络。' }
}
function Get-UoLiteral([string]$Peer) {
    if (!$Peer.Trim()) { return '' }
    [Net.IPAddress]$ip = $null
    $x = $Peer.Trim()
    if ($x -notmatch '^[0-9a-fA-F:.]+$' -or ![Net.IPAddress]::TryParse($x,[ref]$ip) -or
        [Net.IPAddress]::IsLoopback($ip) -or $ip.Equals([Net.IPAddress]::Any) -or
        $ip.Equals([Net.IPAddress]::IPv6Any) -or $ip.IsIPv6Multicast -or $ip.IsIPv6LinkLocal -or $ip.IsIPv4MappedToIPv6) {
        throw '可选服务器地址只能是数字 IPv4 或 IPv6；这里不读取账号，也不解析域名。'
    }
    if ($ip.AddressFamily -eq 'InterNetwork' -and ($x -ne $ip.ToString() -or $ip.GetAddressBytes()[0] -ge 224)) {
        throw '请输入完整的单播 IPv4 地址。'
    }
    return $ip.ToString()
}
function Get-UoPeerRoute([string]$Peer) {
    @(Find-NetRoute -RemoteIPAddress $Peer -ErrorAction SilentlyContinue |
        Where-Object { $_.PSObject.Properties['DestinationPrefix'] })
}
function Get-UoStatus($Vnic,[string]$Peer) {
    $ips = @((Get-UoAddresses $Vnic) | Where-Object {
        $_.AddressState -eq 'Preferred' -and $_.IPAddress -notmatch '^(fe80:|169\.254\.|127\.|::1$)'
    })
    $families = foreach ($fam in @('IPv4','IPv6')) {
        $ours = @($ips | Where-Object { $_.AddressFamily -eq $fam })
        $choices = foreach ($r in @(Get-UoDefaults $fam)) {
            $p = @(Get-NetIPInterface -InterfaceIndex $r.InterfaceIndex -AddressFamily $fam -ErrorAction SilentlyContinue |
                Where-Object { $_.ConnectionState -eq 'Connected' })
            if ($p.Count -eq 1) { [pscustomobject]@{Index=[int]$r.InterfaceIndex;Cost=([int]$r.RouteMetric+[int]$p[0].InterfaceMetric)} }
        }
        $best = @($choices | Sort-Object Cost,Index)
        $winner = @(if ($best.Count) { $best | Where-Object { $_.Cost -eq $best[0].Cost } | Select-Object -ExpandProperty Index -Unique })
        [pscustomobject]@{Family=$fam;Address=$ours.Count -gt 0;Gateway=@($choices | Where-Object {$_.Index -eq $Vnic.ifIndex}).Count -gt 0;
            Best=(@($winner).Count -eq 1 -and $winner[0] -eq $Vnic.ifIndex);Winner=@($winner)}
    }
    $pRoute = if ($Peer) { @(Get-UoPeerRoute $Peer) } else { @() }
    $okPeer = $Peer -and @($pRoute).Count -eq 1 -and $pRoute[0].InterfaceIndex -eq $Vnic.ifIndex
    return [pscustomobject]@{Alias=[string]$Vnic.Name;Guid=([guid]$Vnic.InterfaceGuid).ToString('D');Index=[int]$Vnic.ifIndex;Families=@($families);Peer=$Peer;PeerOk=[bool]$okPeer;
        Ready=([bool]$okPeer -or @($families | Where-Object { $_.Address -and $_.Gateway }).Count -gt 0)}
}
function Wait-UoStatus($Switch,[string]$Peer) {
    $end = [DateTime]::UtcNow.AddSeconds(55)
    do {
        $v = Get-UoHost $Switch
        if ($v -and $v.Status -eq 'Up') {
            $status = Get-UoStatus $v $Peer
            if ($status.Ready) { return [pscustomobject]@{Vnic=$v;Status=$status} }
        }
        Start-Sleep -Milliseconds 900
    } while ([DateTime]::UtcNow -lt $end)
    throw '宿主 vEthernet 未取得可用 IP 和路由。不会把交换机创建成功当成联网成功。'
}
function Get-UoSwitchTargetKey($Switch) {
    $ids=@(@($Switch.NetAdapterInterfaceGuid)+@($Switch.NetAdapterInterfaceGuids) |
        Where-Object {$_ -and [string]$_ -ne [guid]::Empty.ToString()} |
        ForEach-Object {([string]$_).Trim('{}').ToLowerInvariant()} | Sort-Object -Unique)
    if ($ids.Count) { return 'id:'+($ids -join '|') }
    # On Wi-Fi the switch may legitimately bind a bridge object rather
    # than the AX200 directly. Record what Hyper-V actually reports.
    $labels=@(@($Switch.NetAdapterInterfaceDescription)+@($Switch.NetAdapterInterfaceDescriptions) |
        Where-Object {$_} | ForEach-Object {[string]$_} | Sort-Object -Unique)
    if ($labels.Count) { return 'desc:'+($labels -join '|') }
    return ''
}
function Get-UoPhysicalSnapshot($Adapter) {
    $before=@(foreach ($comp in $script:WbdRestorableBindings) {
        $row=@(Get-UoBinding $Adapter $comp)
        if ($row.Count -eq 1 -and $row[0].Enabled -eq $true) { $comp }
    })
    $status=Get-UoStatus $Adapter ''
    $v4=@(Get-UoIpRows $Adapter 'IPv4')
    [pscustomobject]@{Before=$before;DisabledBySwitch=@();DhcpV4=($v4.Count -eq 1 -and [string]$v4[0].Dhcp -eq 'Enabled');
        Families=@($status.Families | Where-Object {$_.Address -and $_.Gateway} | ForEach-Object {$_.Family});RenewTried=$false}
}
function Read-UoPhysicalRecovery($State) {
    $nic=Resolve-UoAdapter $State.AdapterId
    $status=Get-UoStatus $nic ''
    $families=@($status.Families | Where-Object {$_.Address -and $_.Gateway} | ForEach-Object {$_.Family})
    $bindings=@(foreach ($comp in @($State.Physical.DisabledBySwitch)) {
        if (!$comp) { continue }
        $r=@(Get-UoBinding $nic $comp)
        if ($r.Count -ne 1 -or $r[0].Enabled -ne $true) { $comp }
    })
    $was=@($State.Physical.Families | Where-Object {$_})
    $usable=$nic.Status -eq 'Up' -and (!$was.Count -or @($families | Where-Object {$_ -in $was}).Count -gt 0)
    [pscustomobject]@{Adapter=$nic;Families=$families;Bindings=$bindings;Ready=($usable -and !$bindings.Count)}
}
function Wait-UoPhysicalRecovery($State,[int]$Seconds) {
    $until=[DateTime]::UtcNow.AddSeconds($Seconds)
    do {
        $result=Read-UoPhysicalRecovery $State
        if ($result.Ready -or [DateTime]::UtcNow -ge $until) { return $result }
        Start-Sleep -Milliseconds 600
    } while ($true)
}
function Assert-UoPhysicalUnshared($Adapter) {
    $sw=Find-UoExisting $Adapter @(Get-UoSwitches) # Includes the unknown bridge/binding checks.
    if ($sw) { throw '原物理网卡现已被其它外部交换机使用，未修改绑定或 DHCP。' }
    Assert-UoDhcpOnly $Adapter
}
function Enable-UoRecordedBinding($Binding) {
    # Pass the fresh exact binding instance; adapter aliases may contain
    # wildcard characters. Never enable all protocols or all adapters.
    Enable-NetAdapterBinding -InputObject $Binding -ErrorAction Stop | Out-Null
}
function Invoke-UoNicDhcpRenew($Adapter) {
    $setting=([guid]$Adapter.InterfaceGuid).ToString('B')
    $cfg=@(Get-CimInstance Win32_NetworkAdapterConfiguration -Filter "SettingID='$setting'" -ErrorAction Stop |
        Where-Object {$_.InterfaceIndex -eq $Adapter.ifIndex -and $_.DHCPEnabled -eq $true})
    if ($cfg.Count -ne 1) { return }
    $null=Invoke-CimMethod -InputObject $cfg[0] -MethodName RenewDHCPLease -OperationTimeoutSec 8 -ErrorAction Stop
}
function Restore-UoPhysical($State) {
    $result=Wait-UoPhysicalRecovery $State 3
    if (!$result.Ready -and $State.Physical) {
        $nic=$result.Adapter
        if ($nic.Status -eq 'Disabled') { throw '原物理网卡当前已禁用，未替你启用；恢复记录已保留。' }
        Assert-UoPhysicalUnshared $nic
        foreach ($comp in @($result.Bindings)) {
            $nic=Resolve-UoAdapter $State.AdapterId
            $row=@(Get-UoBinding $nic $comp)
            if ($row.Count -ne 1) { throw '无法唯一读回本工具记录的物理网卡绑定，未覆盖。' }
            if ($row[0].Enabled -eq $false) { Enable-UoRecordedBinding $row[0] }
        }
        $result=Wait-UoPhysicalRecovery $State 8
        $nic=$result.Adapter
        if (!$result.Ready -and $nic.Status -eq 'Up' -and $State.Physical.DhcpV4 -and
            'IPv4' -in $State.Physical.Families -and !$State.Physical.RenewTried -and !$result.Bindings.Count) {
            $current=@(Get-UoIpRows $nic 'IPv4')
            if ($current.Count -eq 1 -and [string]$current[0].Dhcp -eq 'Enabled') {
                Assert-UoPhysicalUnshared $nic
                $State.Physical.RenewTried=$true
                Set-UoState $State
                try { Invoke-UoNicDhcpRenew $nic } catch { Write-Verbose 'Windows did not confirm the exact NIC renewal.' }
                $result=Wait-UoPhysicalRecovery $State 8
            }
        }
    }
    if (!$result.Ready) {
        if (!$State.Physical) { return '已删除自己的外部交换机；旧版记录没有物理绑定快照，未强行改网卡。请检查原物理网卡连通。' }
        throw '自己的交换机已撤销，但物理网卡还未确认恢复地址/路由。保留记录；网络连好后可再次撤销检查。'
    }
    if ($result.Families.Count) { return ('已撤销自己的交换机；原物理网卡已读到 '+($result.Families -join '、')+' 地址和默认路由。未代替业务测速。') }
    return '已撤销自己的交换机；原物理网卡链路已恢复，未确认默认路由。'
}
function Assert-UoOwnedIdentity($State,$Switch) {
    # After creation the exact recorded switch ID (not the editable Notes
    # or AllowManagementOS flag) identifies the object. Keep the original
    # Notes marker requirement for recovery before an ID was recorded.
    if (!$State.Owned -or !$State.SwitchId -or [string]$Switch.Id -ne $State.SwitchId -or
        $Switch.Name -ne $State.Name -or $Switch.SwitchType -ne 'External') {
        throw '交换机身份与 WBD 记录不符，未修改。'
    }
    if ($State.Version -eq 2 -or $State.UplinkKey) {
        if (!$State.UplinkKey -or (Get-UoSwitchTargetKey $Switch) -cne $State.UplinkKey) {
            throw '外部物理连接身份已变化或不可读，未修改。'
        }
    } elseif ($Switch.Notes -cne $State.Marker) {
        # V1 did not persist the exact Hyper-V target key. If Notes
        # changed, require the live target to match its recorded NIC.
        $nic=Resolve-UoAdapter $State.AdapterId
        $target=Get-UoSwitchTargetKey $Switch
        $id=([guid]$nic.InterfaceGuid).ToString('D')
        $desc=[string]$nic.InterfaceDescription
        $same=$target -ceq ('id:'+$id)
        if ($target.StartsWith('desc:') -and $desc) {
            $same=$target -ceq ('desc:'+$desc) -and
                @(Get-UoPhysical | Where-Object {$_.InterfaceDescription -eq $desc}).Count -eq 1
        }
        if (!$same) { throw '旧版交换机的物理出口无法与原记录核对，未修改。' }
    }
}
function Undo-Uo($State) {
    if (!$State) { return '没有由本工具生效的配置。' }
    $swAll = @(Get-UoSwitches)
    $mt = @(if ($State.SwitchId) { $swAll | Where-Object { [string]$_.Id -eq $State.SwitchId } })
    if (!$State.SwitchId -and $State.Owned) {
        # New-VMSwitch may complete but return an error before we store the ID.
        # Only our random Notes marker plus exact name/type can recover ownership.
        $candidate = @($swAll | Where-Object { $_.Name -eq $State.Name -and
            $_.Notes -ceq $State.Marker -and $_.SwitchType -eq 'External' })
        if ($candidate.Count -eq 1 -and $candidate[0].Id) {
            $State.SwitchId = [string]$candidate[0].Id
            if ($State.Version -eq 2) { $State.UplinkKey=Get-UoSwitchTargetKey $candidate[0] }
            Set-UoState $State
            $mt = @($candidate[0])
        }
    }
    if (!$mt.Count) {
        # A recorded GUID that has disappeared is different from an
        # interrupted creation that never recorded an ID. Never delete
        # the new switch merely because its name matches the old one.
        if (!$State.SwitchId -and @($swAll | Where-Object { $_.Name -eq $State.Name }).Count) {
            throw '交换机创建回执未完成，且发现同名未核实对象，未删除。'
        }
        if ($State.Owned -and $State.Version -eq 2 -and $State.SwitchId -and $State.UplinkKey) {
            $replacement=@($swAll | Where-Object { $_.SwitchType -eq 'External' -and
                (Get-UoSwitchTargetKey $_) -ceq $State.UplinkKey })
            $physical=@(Get-UoPhysical | Where-Object { ([guid]$_.InterfaceGuid).ToString('D') -eq $State.AdapterId })
            if ($replacement.Count -or !$physical.Count) {
                Clear-UoState
                return '原 WBD 交换机已不存在，旧记录已清理；保留当前其它交换机及网卡。'
            }
            $State.Phase='restoring'
            Set-UoState $State
            $receipt=Restore-UoPhysical $State
            Clear-UoState
            return $receipt
        }
        if (!$State.Owned -and @($State.Metrics).Count -and
            @(Get-UoAdapterList | Where-Object {([guid]$_.InterfaceGuid).ToString('D') -eq $State.VnicId}).Count) {
            throw '原交换机已消失但旧宿主网卡仍在，保留其跃点恢复记录。'
        }
        Clear-UoState
        return '原交换机已不存在，旧记录已清理。'
    }
    if ($mt.Count -ne 1 -or $mt[0].Name -ne $State.Name -or $mt[0].SwitchType -ne 'External') {
        throw '交换机身份与记录不符，未修改。'
    }
    $sw = $mt[0]
    if ($State.Owned) {
        if ($State.Phase -eq 'restoring') { throw '已撤销的交换机重新出现，未修改。' }
        Assert-UoOwnedIdentity $State $sw
        if (@(Get-UoOwnedGuests $sw).Count) { throw '此交换机已经接入虚拟机；为避免中断，未删除。' }
        if (@(Get-UoExtraHosts $sw).Count) { throw '此交换机已有额外宿主网卡，未删除。' }
        $v=Get-UoHost $sw
        if ($State.VnicId -and (($v -and ([guid]$v.InterfaceGuid).ToString('D') -ne $State.VnicId) -or
            (!$v -and $sw.AllowManagementOS))) {
            throw '宿主网卡身份已变化，未删除交换机。'
        }
        if ($v) {
            Assert-UoDhcpOnly $v
            foreach ($m in @($State.Metrics)) {
                $now=@(Get-UoIpRows $v $m.Family)
                if ($now.Count -eq 1 -and $now[0].AutomaticMetric -eq $m.Auto -and
                    ($m.Auto -eq 'Enabled' -or $now[0].InterfaceMetric -eq $m.Old)) { continue }
                if ($now.Count -ne 1 -or $now[0].AutomaticMetric -ne 'Disabled' -or $now[0].InterfaceMetric -ne $m.New) {
                    throw '宿主网卡已有外部跃点变更，未删除交换机。'
                }
            }
        }
        if ($State.Version -eq 2) { $State.Phase='removing'; Set-UoState $State }
        $failed=''
        try { Remove-UoSwitch $sw } catch { $failed=$_.Exception.Message }
        if (@(Get-UoSwitches | Where-Object { [string]$_.Id -eq $State.SwitchId -or $_.Name -eq $State.Name }).Count) {
            throw "删除未确认或同名对象已变化，恢复记录已保留。$failed"
        }
        if ($State.Version -eq 2) { $State.Phase='restoring'; Set-UoState $State }
        $receipt=Restore-UoPhysical $State
        Clear-UoState
        return $receipt
    } elseif (@($State.Metrics).Count) {
        $v = Get-UoHost $sw
        if (!$v -or ([guid]$v.InterfaceGuid).ToString('D') -ne $State.VnicId) { throw '已有宿主网卡身份变化，不覆盖。' }
        foreach ($m in @($State.Metrics)) {
            $current = @(Get-UoIpRows $v $m.Family)
            if ($current.Count -ne 1) { throw '无法核实原接口的跃点设置，不覆盖。' }
            if ($current[0].AutomaticMetric -eq $m.Auto -and ($m.Auto -eq 'Enabled' -or $current[0].InterfaceMetric -eq $m.Old)) { continue }
            if ($current[0].AutomaticMetric -ne 'Disabled' -or $current[0].InterfaceMetric -ne $m.New) {
                throw '这个接口的跃点已被其他设置改过，未覆盖；记录保留。'
            }
            Set-UoMetric $v $m.Family $m.Auto $m.Old
            $checked = @(Get-UoIpRows $v $m.Family)
            if ($checked.Count -ne 1 -or $checked[0].AutomaticMetric -ne $m.Auto -or
                ($m.Auto -eq 'Disabled' -and $checked[0].InterfaceMetric -ne $m.Old)) { throw '恢复后读回不符。' }
        }
    }
    Clear-UoState
    return '已解除工具配置；保留原有外部交换机。'
}
function Use-UoPreference($State,$Sw,$Prepared,[bool]$Prefer,[string]$Peer) {
    $v=$Prepared.Vnic
    $q=$Prepared.Status
    if ($Prefer) {
        foreach ($fam in @($q.Families | Where-Object { $_.Address -and $_.Gateway -and !$_.Best })) {
            if (@($State.Metrics | Where-Object { $_.Family -eq $fam.Family }).Count) { continue }
            $p = @(Get-UoIpRows $v $fam.Family)
            if ($p.Count -ne 1) { throw '无法唯一读回 vEthernet 跃点，未调整。' }
            if ($p[0].InterfaceMetric -eq 1 -and $p[0].AutomaticMetric -eq 'Disabled') { continue }
            $State.Metrics = @($State.Metrics) + [pscustomobject]@{
                Family=$fam.Family;Auto=[string]$p[0].AutomaticMetric;Old=[int]$p[0].InterfaceMetric;New=1
            }
            Set-UoState $State
            Set-UoMetric $v $fam.Family 'Disabled' 1
            $after = @(Get-UoIpRows $v $fam.Family)
            if ($after.Count -ne 1 -or $after[0].InterfaceMetric -ne 1 -or $after[0].AutomaticMetric -ne 'Disabled') {
                throw '跃点写入后读回不符。'
            }
        }
        $q = Get-UoStatus $v $Peer
    }
    $State.Phase='active'
    Set-UoState $State
    return $q
}
function Resolve-UoAdapter([string]$AdapterId) {
    [guid]$id = [guid]::Empty
    if (![guid]::TryParse($AdapterId,[ref]$id) -or $id -eq [guid]::Empty) { throw '请先选择一块真实上游网卡。' }
    $list = @(Get-UoPhysical | Where-Object { ([guid]$_.InterfaceGuid) -eq $id })
    if ($list.Count -ne 1) { throw '未找到原来选择的物理网卡，刷新后再试。' }
    return $list[0]
}
function Test-UoMarked($Switch) {
    $null -ne $Switch -and $Switch.Name -cmatch '^WBD-Uplink-[0-9a-f]{12}$' -and
        $Switch.Notes -cmatch '^WBD-UPLINK/[0-9a-f]{32}$'
}
function New-UoMarkedRecord($Adapter,$Switch) {
    $v=Get-UoHost $Switch
    $r=[pscustomobject]@{Version=1;Phase='active';AdapterId=([guid]$Adapter.InterfaceGuid).ToString('D');Owned=$true;
        UplinkKey=(Get-UoSwitchTargetKey $Switch);Name=[string]$Switch.Name;SwitchId=[string]$Switch.Id;
        VnicId=$(if ($v) {([guid]$v.InterfaceGuid).ToString('D')} else {''});Metrics=@();Marker=[string]$Switch.Notes}
    if (!$r.UplinkKey) { throw '旧 WBD 交换机的物理出口不可读。' }
    Assert-UoOwnedIdentity $r $Switch
    return $r
}
function Apply-Uo([string]$AdapterId,[string]$Peer,[bool]$Prefer,[bool]$Local,[bool]$Confirmed) {
    if ((Get-UoHvWindows).Home) { throw '此 Windows 版本未获外部 Hyper-V 交换机配置支持。未修改网络。' }
    Assert-UoChange $Local $Confirmed
    $adapter = Resolve-UoAdapter $AdapterId
    $id = [guid]$adapter.InterfaceGuid
    # Reuse a live matching transaction; otherwise settle the previous
    # owned/borrowed transaction with the same undo code before configuring.
    # There are at most two historical WBD transaction namespaces.
    for ($i=0;$i -lt 2;$i++) {
        $found = Get-UoState
        if (!$found) { break }
        $prior = @(Get-UoSwitches | Where-Object { [string]$_.Id -eq $found.SwitchId -and $_.Name -eq $found.Name })
        if ($found.AdapterId -eq $id.ToString('D') -and $found.Phase -eq 'active' -and
            $prior.Count -eq 1 -and $prior[0].SwitchType -eq 'External' -and $prior[0].AllowManagementOS) {
            if ($found.Owned) { Assert-UoOwnedIdentity $found $prior[0] }
            $prepared = Wait-UoStatus $prior[0] $Peer
            if (([guid]$prepared.Vnic.InterfaceGuid).ToString('D') -ne $found.VnicId) { throw '原宿主网卡身份已变化，未改。' }
            return (Use-UoPreference $found $prior[0] $prepared $Prefer $Peer)
        }
        $null=Undo-Uo $found
        if ($found.VnicId) { $script:WbdRemovedVnics += [string]$found.VnicId }
    }
    if (Get-UoState) { throw '上次 WBD 配置尚未收尾，未创建新交换机。' }
    $adapter=Resolve-UoAdapter $AdapterId
    $switches = @(Get-UoSwitches)
    $s = Find-UoExisting $adapter $switches
    $create = $null -eq $s
    # Explicitly configuring an existing WBD-marked switch can recover
    # ownership even if its old journal was lost. The adapter association
    # was already checked by Find-UoExisting. A name alone is never enough.
    $adopt = Test-UoMarked $s
    if ($create) {
        if ($adapter.Status -ne 'Up') { throw '物理网卡没有接入网络。先连接 Wi-Fi 或有线。' }
        Assert-UoDhcpOnly $adapter
    }
    $name = if ($create) { 'WBD-Uplink-'+[guid]::NewGuid().ToString('N').Substring(0,12) } else { [string]$s.Name }
    if ($create -and @($switches | Where-Object {$_.Name -eq $name}).Count) { throw '已存在同名交换机，未修改。' }
    if ($adopt) {
        # An existing switch is not a failed new creation. Qualify it
        # before adopting; do not tear it down on a failed address lookup.
        $prepared=Wait-UoStatus $s $Peer
        $state=New-UoMarkedRecord $adapter $s
        $state.Phase='configuring'
        $state.VnicId=([guid]$prepared.Vnic.InterfaceGuid).ToString('D')
        Set-UoState $state
        return (Use-UoPreference $state $s $prepared $Prefer $Peer)
    }
    $state = [pscustomobject]@{Version=2;Phase='creating';AdapterId=$id.ToString('D');Owned=[bool]$create;
        Physical=$(if ($create) { Get-UoPhysicalSnapshot $adapter });UplinkKey='';
        Name=$name;SwitchId='';VnicId='';Metrics=@();Marker=('WBD-UPLINK/'+[guid]::NewGuid().ToString('N'))}
    if (!$create) { $state.SwitchId=[string]$s.Id }
    Set-UoState $state
    try {
        if ($create) {
            $s = New-UoSwitch $adapter $name $state.Marker
            if (!$s -or !$s.Id -or $s.Name -ne $name -or $s.SwitchType -ne 'External' -or $s.Notes -cne $state.Marker) {
                throw 'Hyper-V 返回的交换机身份不符，未认领。'
            }
            $state.SwitchId=[string]$s.Id
            $state.UplinkKey=Get-UoSwitchTargetKey $s
            Set-UoState $state
            Assert-UoOwnedIdentity $state $s
            $livePhysical=Resolve-UoAdapter $state.AdapterId
            $state.Physical.DisabledBySwitch=@(foreach ($comp in $state.Physical.Before) {
                $row=@(Get-UoBinding $livePhysical $comp)
                if ($row.Count -eq 1 -and $row[0].Enabled -eq $false) { $comp }
            })
            Set-UoState $state
        }
        if (!$s.AllowManagementOS) { throw '外部交换机未提供宿主共享。' }
        $prepared = Wait-UoStatus $s $Peer
        $state.Phase='configuring'
        $state.VnicId=([guid]$prepared.Vnic.InterfaceGuid).ToString('D')
        Set-UoState $state
        return (Use-UoPreference $state $s $prepared $Prefer $Peer)
    } catch {
        $failure=$_.Exception.Message
        try { $undo = Undo-Uo $state } catch { throw "$failure 自动还原未完成：$($_.Exception.Message)" }
        throw "$failure $undo"
    }
}
function Invoke-WbdUplink {
    param([ValidateSet('List','Check','Apply','Undo','ListExternal','InspectHyperV','InstallHyperV')][string]$Operation,[string]$AdapterId='',[string]$Peer='',
        [bool]$Prefer=$false,[bool]$Local=$false,[bool]$Confirmed=$false)
    $ErrorActionPreference='Stop'
    $status=$null; $message=''; $adapters=@(); $ok=$true; $statePresent=$false; $hv=$null; $resume=''; $external=@(); $removed=''
    $script:WbdRemovedVnics=@()
    $gate = New-Object Threading.Mutex($false,'Global\WBD-Uplink-Setup-v1')
    $locked=$false
    try {
        try { $locked=$gate.WaitOne(0) } catch [Threading.AbandonedMutexException] { $locked=$true }
        if (!$locked) { throw '另一窗口正在配置网络，稍等再检查。' }
        $state = Get-UoState
        $statePresent = $null -ne $state
        $peerIp=Get-UoLiteral $Peer
        switch ($Operation) {
            'List' {
                $adapters=@(Get-UoPhysical | ForEach-Object { [pscustomobject]@{
                    Id=([guid]$_.InterfaceGuid).ToString('D');Name=[string]$_.Name;Description=[string]$_.InterfaceDescription;
                    Status=[string]$_.Status;Index=[int]$_.ifIndex
                } })
                $resume=if ($statePresent) { [string]$state.AdapterId } else { Get-UoResumeAdapter }
                if ($statePresent) { $message="已有记录：$($state.Name)。可以检查或撤销。" }
                else { $message='选择已联网的物理网卡，然后配置。也可先只读检查 Hyper-V／HCN 兼容性。' }
            }
            'InspectHyperV' {
                $hv=Get-UoHvPlan
                $message=$hv.Message
            }
            'InstallHyperV' {
                $hv=Install-UoMinimalHyperV $AdapterId $Local $Confirmed
                $message=$hv.Message
            }
            'Apply' {
                $status=Apply-Uo $AdapterId $peerIp $Prefer $Local $Confirmed
                $statePresent=$true
                $message='已配置宿主外部 vEthernet。以下是实际系统选路。'
            }
            'Check' {
                if (!$state -or !$state.SwitchId) { throw '没有已核实的交换机记录。' }
                $s=@(Get-UoSwitches | Where-Object { [string]$_.Id -eq $state.SwitchId -and $_.Name -eq $state.Name })
                if ($s.Count -ne 1 -or $s[0].SwitchType -ne 'External' -or !$s[0].AllowManagementOS) { throw '原外部交换机不存在或已变化。' }
                $v=Get-UoHost $s[0]
                if (!$v -or ([guid]$v.InterfaceGuid).ToString('D') -ne $state.VnicId) { throw '原宿主 vEthernet 不可用或已变化。' }
                $status=Get-UoStatus $v $peerIp
                $message='已读取实际系统选路；还需 WBD 真连接验证。'
            }
            'ListExternal' {
                if (!(Test-UoHyperVReady)) { throw 'Hyper-V 本机服务未就绪。可先检查兼容性。' }
                $external=@(foreach ($sw in @(Get-UoSwitches | Where-Object {$_.SwitchType -eq 'External' -and $_.AllowManagementOS})) {
                    $v=Get-UoHost $sw
                    if ($v -and $v.Status -eq 'Up') {
                        $q=Get-UoStatus $v ''
                        if ($q.Ready) { [pscustomobject]@{Name=$sw.Name;Guid=$q.Guid;Alias=$q.Alias} }
                    }
                })
                $message='仅列出有宿主出口的外部交换机。选用它不会改动交换机或网卡。'
            }
            'Undo' {
                if ($state -or $AdapterId) { Assert-UoChange $Local $Confirmed }
                if (!$state -and $AdapterId) {
                    $adapter=Resolve-UoAdapter $AdapterId
                    $sw=Find-UoExisting $adapter @(Get-UoSwitches)
                    if (Test-UoMarked $sw) {
                        $state=New-UoMarkedRecord $adapter $sw
                        Set-UoState $state
                    }
                }
                $message=Undo-Uo $state
                if ($state) { $removed=$state.VnicId }
                if ($removed) { $script:WbdRemovedVnics += [string]$removed }
                $statePresent=$null -ne (Get-UoState)
            }
        }
    } catch {
        $ok=$false; $message=$_.Exception.Message
        try { $statePresent = $null -ne (Get-UoState) } catch { $statePresent=$true }
    } finally {
        if ($locked) { $gate.ReleaseMutex() }
        $gate.Dispose()
    }
    [ordered]@{Ok=$ok;Message=$message;State=$statePresent;Adapters=@($adapters);Status=$status;
        HyperVState=$(if ($hv) { $hv.State });Features=@(if ($hv){ $hv.Features });ResumeAdapter=$resume;RemovedVnic=$removed;RemovedVnics=@($script:WbdRemovedVnics);External=@($external)} | ConvertTo-Json -Depth 7 -Compress
}
