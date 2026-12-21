# Two temporary internal host vNICs. No touch to the runner uplink, default route or role.
$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -ne 'true' -or $env:RUNNER_ENVIRONMENT -ne 'github-hosted' -or $env:RUNNER_OS -ne 'Windows'){
    throw 'only for a disposable Windows Actions job'
}
if((Get-Service vmms).Status -ne 'Running'){throw 'qualified hosted Hyper-V fixture not ready'}
$id=[Guid]::NewGuid().ToString('N').Substring(0,14)
$names=@("WBD-H3111-A-$id","WBD-H3111-B-$id")
$owned=@()
function Default-Key {
    @('0.0.0.0/0','::/0' | ForEach-Object { Get-NetRoute -DestinationPrefix $_ -ErrorAction SilentlyContinue } |
        ForEach-Object { "$($_.AddressFamily)|$($_.InterfaceIndex)|$($_.NextHop)|$($_.RouteMetric)" } | Sort-Object)
}
$original=@(Default-Key)
if(!$original.Count){throw 'could not witness actual runner default route'}
try{
    for($i=0;$i -lt 2;$i++){
        $s=New-VMSwitch -Name $names[$i] -Notes $id -SwitchType Internal -ErrorAction Stop
        $owned+=@($s)
        $a=$null
        for($wait=0;$wait -lt 30;$wait++){
            $rows=@(Get-NetAdapter -Name ('vEthernet ('+$s.Name+')') -ErrorAction SilentlyContinue | Where-Object {$_.Status -eq 'Up'})
            if($rows.Count -eq 1){$a=$rows[0];break}
            Start-Sleep -Milliseconds 300
        }
        if(!$a -or $a.HardwareInterface -or @($original|Where-Object {($_ -split '\|')[1] -eq $a.ifIndex}).Count){
           throw 'not an owned isolated Windows vNIC'
        }
        $addr4=if($i -eq 0){'198.18.111.1'}else{'198.18.111.9'}
        $addr6="fd52:5742:3111:$($i+1)::1"
        $metric=if($i -eq 0){5}else{600}
        New-NetIPAddress -InterfaceIndex $a.ifIndex -IPAddress $addr4 -PrefixLength 30 -PolicyStore ActiveStore | Out-Null
        New-NetIPAddress -InterfaceIndex $a.ifIndex -IPAddress $addr6 -PrefixLength 64 -PolicyStore ActiveStore | Out-Null
        New-NetRoute -InterfaceIndex $a.ifIndex -DestinationPrefix '198.18.111.90/32' -NextHop '0.0.0.0' -RouteMetric $metric -PolicyStore ActiveStore | Out-Null
        New-NetRoute -InterfaceIndex $a.ifIndex -DestinationPrefix 'fd52:5742:3111:90::9/128' -NextHop '::' -RouteMetric $metric -PolicyStore ActiveStore | Out-Null
        for($wait=0;$wait -lt 20;$wait++){
            $addresses=@(Get-NetIPAddress -InterfaceIndex $a.ifIndex | Where-Object {$_.IPAddress -in @($addr4,$addr6) -and $_.AddressState -eq 'Preferred'})
            if($addresses.Count -eq 2){break}
            Start-Sleep -Milliseconds 350
        }
        if($addresses.Count -ne 2){throw 'isolated adapter addresses not ready'}
        $g=([Guid]$a.InterfaceGuid).ToString('D')
        if($i -eq 0){$env:WBD_H3111_NIC_A=$g}else{$env:WBD_H3111_NIC_B=$g}
    }
    Push-Location legacy
    try{
        go test -v -count=1 -tags wbd_v4_embedded_go -run 'TestH3111WindowsSelectedUplink' ./internal/windowsclient
        if($LASTEXITCODE -ne 0){throw 'scoped Windows route test failed'}
    }finally{Pop-Location}
}finally{
    foreach($sw in $owned){
        $a=@(Get-VMSwitch | Where-Object {$_.Id -eq $sw.Id -and $_.Name -eq $sw.Name -and $_.Notes -ceq $id -and $_.SwitchType -eq 'Internal'})
        if($a.Count -ne 1){throw 'could not confirm owned test switch; no remove'}
        Remove-VMSwitch -VMSwitch $a[0] -Force -Confirm:$false -ErrorAction Stop
        if(@(Get-VMSwitch | Where-Object {$_.Id -eq $sw.Id}).Count){throw 'owned test switch not removed'}
    }
    if(($original -join ';') -cne ((Default-Key) -join ';')){throw 'default route differed after fixture'}
}
Write-Output 'H3111_ISOLATED_ROUTE_CLEANUP_PASS'
