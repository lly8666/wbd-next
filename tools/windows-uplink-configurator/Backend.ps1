# Windows PowerShell 5.1. No driver installation, probes to third parties, or WBD changes.
$script:WbdUpKey = 'HKLM:\SOFTWARE\WBD-Uplink-Setup'
function Get-UoState {
    if (-not (Test-Path -LiteralPath $script:WbdUpKey)) { return }
    $rec = Get-ItemProperty -LiteralPath $script:WbdUpKey -Name Transaction -ErrorAction SilentlyContinue
    if ($null -eq $rec) { return }
    $state = $rec.Transaction | ConvertFrom-Json -ErrorAction Stop
    $good = $state.Version -eq 1 -and [string]$state.AdapterId -match '^[0-9a-f-]{36}$' -and
        $state.Phase -in @('creating','configuring','active') -and $state.Owned -is [bool]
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
    return $state
}
function Set-UoState($State) {
    $null = New-Item -Path $script:WbdUpKey -Force
    $value = $State | ConvertTo-Json -Depth 5 -Compress
    $null = New-ItemProperty -LiteralPath $script:WbdUpKey -Name Transaction -PropertyType String -Value $value -Force
}
function Clear-UoState { Remove-ItemProperty -LiteralPath $script:WbdUpKey -Name Transaction -ErrorAction Stop }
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
function Assert-UoChange([bool]$Local,[bool]$Confirmed) {
    if (!$Local -or !$Confirmed) { throw '配置与撤销可能使网络中断。请在这台电脑本机确认后操作。' }
    $p = [Security.Principal.WindowsPrincipal]::new([Security.Principal.WindowsIdentity]::GetCurrent())
    if (!$p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { throw '需要 Windows 管理员权限。' }
    if (!(Get-UoHyperV)) { throw 'Hyper-V 管理模块不可用。请先启用 Windows 的 Hyper-V 功能与管理工具；本工具不会自动重启。' }
    if (Get-Process -Name wbd-client,wbd-client-embedded -ErrorAction SilentlyContinue) {
        throw 'WBD 客户端正在使用网络。请先在 WBD 里断开，让它完成原有 Stop。'
    }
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
    return [pscustomobject]@{Alias=[string]$Vnic.Name;Index=[int]$Vnic.ifIndex;Families=@($families);Peer=$Peer;PeerOk=[bool]$okPeer;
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
            Set-UoState $State
            $mt = @($candidate[0])
        }
    }
    if (!$mt.Count) {
        if (@($swAll | Where-Object { $_.Name -eq $State.Name }).Count) {
            throw '交换机 ID 未记录或已变化；不会删除同名交换机。请在 Hyper-V 管理器核对。'
        }
        if (!$State.Owned -and @($State.Metrics).Count) { throw '以前的交换机已消失，保留跃点恢复记录。' }
        Clear-UoState
        return '未发现该工具的交换机或需要恢复的配置。'
    }
    if ($mt.Count -ne 1 -or $mt[0].Name -ne $State.Name -or $mt[0].SwitchType -ne 'External') {
        throw '交换机身份与记录不符，未修改。'
    }
    $sw = $mt[0]
    if ($State.Owned) {
        if (@(Get-UoOwnedGuests $sw).Count) { throw '此交换机已经接入虚拟机；为避免中断，未删除。' }
        if (@(Get-UoExtraHosts $sw).Count) { throw '此交换机已有额外宿主网卡，未删除。' }
        Remove-UoSwitch $sw
        if (@(Get-UoSwitches | Where-Object { [string]$_.Id -eq $State.SwitchId }).Count) { throw '删除后仍能看到该交换机，恢复记录已保留。' }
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
    if ($State.Owned) { return '已删除自己的外部交换机。Windows 正在重新取得原网卡连通性。' }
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
function Apply-Uo([string]$AdapterId,[string]$Peer,[bool]$Prefer,[bool]$Local,[bool]$Confirmed) {
    Assert-UoChange $Local $Confirmed
    [guid]$id = [guid]::Empty
    if (![guid]::TryParse($AdapterId,[ref]$id) -or $id -eq [guid]::Empty) { throw '请先选择一块真实上游网卡。' }
    $list = @(Get-UoPhysical | Where-Object { ([guid]$_.InterfaceGuid) -eq $id })
    if ($list.Count -ne 1) { throw '未找到原来选择的物理网卡，刷新后再试。' }
    $adapter = $list[0]
    $found = Get-UoState
    if ($found) {
        if ($found.AdapterId -ne $id.ToString('D') -or $found.Phase -ne 'active') { throw '有上一条配置，先核对或撤销，再切换上游。' }
        $s = @(Get-UoSwitches | Where-Object { [string]$_.Id -eq $found.SwitchId -and $_.Name -eq $found.Name })
        if ($s.Count -ne 1 -or $s[0].SwitchType -ne 'External' -or !$s[0].AllowManagementOS) { throw '上一条外部交换机已变化。先检查或撤销。' }
        $prepared = Wait-UoStatus $s[0] $Peer
        if (([guid]$prepared.Vnic.InterfaceGuid).ToString('D') -ne $found.VnicId) { throw '原宿主网卡身份已变化，未改。' }
        return (Use-UoPreference $found $s[0] $prepared $Prefer $Peer)
    }
    $switches = @(Get-UoSwitches)
    $s = Find-UoExisting $adapter $switches
    $owned = $null -eq $s
    if ($owned) {
        if ($adapter.Status -ne 'Up') { throw '物理网卡没有接入网络。先连接 Wi-Fi 或有线。' }
        Assert-UoDhcpOnly $adapter
    }
    $name = if ($owned) { 'WBD-Uplink-'+[guid]::NewGuid().ToString('N').Substring(0,12) } else { [string]$s.Name }
    if ($owned -and @($switches | Where-Object {$_.Name -eq $name}).Count) { throw '已存在同名交换机，未修改。' }
    $state = [pscustomobject]@{Version=1;Phase='creating';AdapterId=$id.ToString('D');Owned=[bool]$owned;
        Name=$name;SwitchId='';VnicId='';Metrics=@();Marker=('WBD-UPLINK/'+[guid]::NewGuid().ToString('N'))}
    if (!$owned) { $state.SwitchId=[string]$s.Id }
    Set-UoState $state
    try {
        if ($owned) {
            $s = New-UoSwitch $adapter $name $state.Marker
            if (!$s -or !$s.Id -or $s.Name -ne $name -or $s.SwitchType -ne 'External') {
                throw 'Hyper-V 返回的交换机身份不符，未认领。'
            }
            $state.SwitchId=[string]$s.Id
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
    param([ValidateSet('List','Check','Apply','Undo')][string]$Operation,[string]$AdapterId='',[string]$Peer='',
        [bool]$Prefer=$false,[bool]$Local=$false,[bool]$Confirmed=$false)
    $ErrorActionPreference='Stop'
    $status=$null; $message=''; $adapters=@(); $ok=$true; $statePresent=$false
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
                if (!(Get-UoHyperV)) { $message='未检测到 Hyper-V 管理模块。启用 Windows Hyper-V 和管理工具后再配置。' }
                elseif ($statePresent) { $message="已有记录：$($state.Name)。可以检查或撤销。" }
                else { $message='选择已联网的物理网卡，然后配置。' }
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
            'Undo' {
                if ($state) { Assert-UoChange $Local $Confirmed }
                $message=Undo-Uo $state
                $statePresent=$false
            }
        }
    } catch {
        $ok=$false; $message=$_.Exception.Message
        try { $statePresent = $null -ne (Get-UoState) } catch { $statePresent=$true }
    } finally {
        if ($locked) { $gate.ReleaseMutex() }
        $gate.Dispose()
    }
    [ordered]@{Ok=$ok;Message=$message;State=$statePresent;Adapters=@($adapters);Status=$status} | ConvertTo-Json -Depth 7 -Compress
}
