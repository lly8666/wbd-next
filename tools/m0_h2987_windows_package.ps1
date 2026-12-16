$ErrorActionPreference='Stop'
$native='59d40c4a53c6a7c0cf75033eb71a3eda14a9a74d'
$gui=$env:GITHUB_SHA
if((git rev-parse HEAD).Trim() -ne $gui){throw 'fixture source mismatch'}
git diff --exit-code $native $gui -- crates r0 Cargo.toml Cargo.lock openwrt deploy
if($LASTEXITCODE -ne 0){throw 'native source drift; frozen binaries cannot be reused'}
$b=Get-Content current-win/current-dll-manifest.json -Raw|ConvertFrom-Json
$g=Get-Content current-win/timer-go-manifest.json -Raw|ConvertFrom-Json
if($b.source_sha -ne $native -or $g.source_sha -ne $native -or $b.lab -ne $false){throw 'frozen native manifest mismatch'}
if((Get-FileHash current-win/wbd_engine.dll).Hash.ToLowerInvariant() -ne $b.dll -or (Get-FileHash current-win/wbd-client-embedded.exe).Hash.ToLowerInvariant() -ne $g.exe){throw 'native file hash mismatch'}
Expand-Archive xdp-build/WBD-Windows-amd64-WinXDP.zip driver-only -Force
$old=Get-Content driver-only/package-manifest.json -Raw|ConvertFrom-Json -AsHashtable
if($old.source_sha -ne 'f6f84a873ec97eb70c9122acb99f6b379c030879'){throw 'driver fixture source mismatch'}
$dir=Join-Path $PWD 'delivery/windows'
New-Item -ItemType Directory -Force $dir | Out-Null
foreach($key in $old.files.Keys){
 if((Get-FileHash (Join-Path 'driver-only' $key)).Hash.ToLowerInvariant() -ne $old.files[$key]){throw "driver fixture hash: $key"}
}
Copy-Item driver-only/drivers $dir -Recurse
Copy-Item driver-only/licenses $dir -Recurse
Copy-Item driver-only/wintun.dll $dir
foreach($name in @('wintun.dll','drivers/winxdp/xdp.sys','drivers/winxdp/xdp.cat')){
 if((Get-AuthenticodeSignature (Join-Path $dir $name)).Status -ne 'Valid'){throw "official signature not valid: $name"}
}
Copy-Item current-win/wbd-client-embedded.exe "$dir/wbd-client.exe"
Copy-Item current-win/wbd_engine.dll $dir
python tools/prepare_windows_wiring.py
if($LASTEXITCODE -ne 0){throw 'current donor assembly failed'}
& ./tools/m0_plan028_h1640_win_gui_compile.ps1 -LegacyRoot legacy -OutputDirectory $dir -SourceSHA $gui -Version 'H2987'
if($LASTEXITCODE -ne 0){throw 'GUI compilation failed'}
Get-ChildItem $dir -File | Where-Object {$_.Extension -eq '.cs' -or $_.Name -eq 'roslyn-path.txt'} | Remove-Item
Copy-Item current-win/current-dll-manifest.json $dir
Copy-Item current-win/timer-go-manifest.json $dir
@'
WBD Windows x64 H2987 candidate
完整解压至可写目录，管理员运行 WBD.exe，便携与驱动页安装 WinXDP / Wintun。
首次测试请勿覆盖原配置；先断开旧客户端并备份 data。无需 Npcap。
H2963 原版：P2 默认、FEC block 150ms、Game PN 窗口1024；4096 候选未验收推广。内部 Middle TCP 激进恢复及共享公平调度默认启用；外层重传开关是独立功能。
native SOURCE H2963；GUI SOURCE H2987；具体SHA见 package-manifest.json。
物理网络未验证。
'@ | Set-Content -Encoding UTF8 "$dir/README-安装.txt"
$hash=[ordered]@{}
Get-ChildItem $dir -File -Recurse | Sort-Object FullName | ForEach-Object{
 $key=[IO.Path]::GetRelativePath($dir,$_.FullName).Replace('\','/')
 $hash[$key]=(Get-FileHash $_.FullName).Hash.ToLowerInvariant()
}
[ordered]@{source_sha=$native;native_source_sha=$native;gui_source_sha=$gui;binary_run=49745702143;driver_run=49112378640;arch='windows-amd64';xdp_runtime='1.4.0';wintun='0.14.1';files=$hash}|ConvertTo-Json -Depth 8|Set-Content "$dir/package-manifest.json"
Compress-Archive -Path "$dir/*" -DestinationPath delivery/WBD-Windows-amd64-H2987.zip -Force
Expand-Archive delivery/WBD-Windows-amd64-H2987.zip package-test -Force
$m=Get-Content package-test/package-manifest.json -Raw|ConvertFrom-Json -AsHashtable
foreach($key in $m.files.Keys){if((Get-FileHash (Join-Path 'package-test' $key)).Hash.ToLowerInvariant() -ne $m.files[$key]){throw "archive mismatch $key"}}
if(Get-Service npcap -ErrorAction SilentlyContinue){throw 'unexpected Npcap'}
$p=Start-Process (Join-Path $PWD 'package-test/WBD.exe') -ArgumentList '--self-test' -WorkingDirectory (Join-Path $PWD 'package-test') -Wait -PassThru
New-Item -ItemType Directory -Force delivery/receipts | Out-Null
Copy-Item package-test/gui-test-result.json delivery/receipts/
$v=Get-Content package-test/gui-test-result.json -Raw|ConvertFrom-Json
if($p.ExitCode -ne 0 -or $v.source_sha -ne $gui -or $v.result -ne 'PASS' -or @($v.checks).Count -lt 350){throw 'actual current GUI selftest failed'}
Copy-Item package-test/gui-fields.json,package-test/PARAMETERS.json,package-test/package-manifest.json delivery/receipts/
Write-Output ('H2987_GUI_SELFTEST_PASS checks='+@($v.checks).Count)
