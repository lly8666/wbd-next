param([string]$BuildRoot='xdp-build',[string]$LegacyRoot='legacy',[string]$SourceSHA=$env:GITHUB_SHA,[string]$UplinkSdkInclude="",[string]$IntegratedVersion="H3111",[switch]$IncludeWinDivert)
$ErrorActionPreference='Stop'
$build=[IO.Path]::GetFullPath($BuildRoot)
$portable=Join-Path $build 'portable'
New-Item -ItemType Directory -Force $portable,(Join-Path $portable 'drivers/winxdp'),(Join-Path $portable 'licenses') | Out-Null
$m=Get-Content (Join-Path $build 'manifest.json') -Raw | ConvertFrom-Json
if($m.source_sha -ne $SourceSHA){throw 'source identity'}
Copy-Item (Join-Path $build 'wbd-client-embedded.exe') (Join-Path $portable 'wbd-client.exe')
Copy-Item (Join-Path $build 'wbd_engine.dll') $portable
$integrated=![string]::IsNullOrWhiteSpace($UplinkSdkInclude)
$version=if($integrated){$IntegratedVersion}else{'WinXDP-1.4'}
& "$PSScriptRoot/m0_plan028_h1640_win_gui_compile.ps1" -LegacyRoot $LegacyRoot -OutputDirectory $portable -SourceSHA $SourceSHA -Version $version -IncludeUplink:$integrated
if($LASTEXITCODE -ne 0){throw 'GUI build failed'}
if($integrated){
 & "$PSScriptRoot/windows-uplink-configurator/BuildUplink.ps1" -OutputDirectory $portable -SdkInclude $UplinkSdkInclude
 if($LASTEXITCODE -ne 0){throw 'bundled uplink chooser build failed'}
}
# Ship exact Microsoft MIT runtime; omit debug symbols, eBPF tools and PA setup.
nuget install Microsoft.XDP-for-Windows.Runtime.x64 -Version 1.4.0 -OutputDirectory xdp-release-deps -NonInteractive
if($LASTEXITCODE -ne 0){throw 'WinXDP 1.4 runtime unavailable'}
$runtime=(Get-ChildItem xdp-release-deps -Recurse -Filter xdp-setup.ps1 | Select-Object -First 1).Directory.FullName
foreach($name in @('xdp.inf','xdp.cat','xdp.sys','xdpapi.dll','xdppcw.man')){
  Copy-Item (Join-Path $runtime $name) (Join-Path $portable 'drivers/winxdp')
}
foreach($name in @('xdp.sys','xdp.cat')){
  if((Get-AuthenticodeSignature (Join-Path $runtime $name)).Status -ne 'Valid'){throw "official Microsoft driver signature unavailable: $name"}
}
Invoke-WebRequest -UseBasicParsing -Uri 'https://raw.githubusercontent.com/microsoft/xdp-for-windows/v1.4.0/LICENSE' -OutFile (Join-Path $portable 'licenses/WinXDP-MIT.txt')
$wzip=Join-Path $env:RUNNER_TEMP 'wbd-release-wintun.zip'
$wdir=Join-Path $env:RUNNER_TEMP 'wbd-release-wintun'
Invoke-WebRequest -UseBasicParsing -Uri 'https://www.wintun.net/builds/wintun-0.14.1.zip' -OutFile $wzip -TimeoutSec 100
if((Get-FileHash $wzip -Algorithm SHA256).Hash.ToLowerInvariant() -ne '07c256185d6ee3652e09fa55c0b673e2624b565e02c4b9091c79ca7d2f24ef51'){throw 'official Wintun archive hash changed'}
Expand-Archive $wzip $wdir -Force
$dll=Join-Path $wdir 'wintun/bin/amd64/wintun.dll'
if((Get-AuthenticodeSignature $dll).Status -ne 'Valid'){throw 'official Wintun DLL signature unavailable'}
Copy-Item $dll $portable
$license=Get-ChildItem (Join-Path $wdir 'wintun') -File | Where-Object {$_.Name -match '^LICENSE'} | Select-Object -First 1
if(!$license){throw 'Wintun distribution license missing'}
Copy-Item $license.FullName (Join-Path $portable 'licenses/Wintun.txt')
# H3310 optional fixed upstream L3 compatibility backend. The existing
# WinXDP-only package is unchanged when this switch is absent.
$divertManifest=$null
$divertDir=Join-Path $portable 'drivers/windivert'
$divertSource=Join-Path $portable 'licenses/WinDivert-2.2.2-Source.zip'
$divertLicense=Join-Path $portable 'licenses/WinDivert-LICENSE.txt'
$divertNotice=Join-Path $portable 'licenses/WinDivert-NOTICE.txt'
if($IncludeWinDivert){
  $releaseUrl='https://github.com/basil00/WinDivert/releases/download/v2.2.2/WinDivert-2.2.2-A.zip'
  $sourceUrl='https://github.com/basil00/WinDivert/archive/1789526ecfb9ff5397c94f9f54c1a3dc2fb60440.zip'
  $release=Join-Path $env:RUNNER_TEMP 'wbd-windivert-2.2.2-release.zip'
  $source=Join-Path $env:RUNNER_TEMP 'wbd-windivert-2.2.2-source.zip'
  $expanded=Join-Path $env:RUNNER_TEMP 'wbd-windivert-2.2.2-release'
  $sourceExpanded=Join-Path $env:RUNNER_TEMP 'wbd-windivert-2.2.2-source'
  Invoke-WebRequest -UseBasicParsing -Uri $releaseUrl -OutFile $release -TimeoutSec 100
  Invoke-WebRequest -UseBasicParsing -Uri $sourceUrl -OutFile $source -TimeoutSec 100
  $pins=[ordered]@{
    release_zip='63cb41763bb4b20f600b6de04e991a9c2be73279e317d4d82f237b150c5f3f15'
    source_zip='25054821d47ec0ef2227c79f3d6688a3a11d6a128d8f103710d1022e92ea1054'
    dll='c1e060ee19444a259b2162f8af0f3fe8c4428a1c6f694dce20de194ac8d7d9a2'
    sys='8da085332782708d8767bcace5327a6ec7283c17cfb85e40b03cd2323a90ddc2'
    license='14a0cb5214d536e4fdae6aa3f5696f981eeda106cd026e9794bba489ee79d628'
  }
  function AssertDivertHash([string]$path,[string]$digest){
    if(!(Test-Path -LiteralPath $path -PathType Leaf) -or (Get-FileHash -LiteralPath $path -Algorithm SHA256).Hash.ToLowerInvariant() -cne $digest){throw "WinDivert official pinned SHA256 mismatch: $path"}
  }
  AssertDivertHash $release $pins.release_zip
  AssertDivertHash $source $pins.source_zip
  Expand-Archive -LiteralPath $release -DestinationPath $expanded -Force
  Expand-Archive -LiteralPath $source -DestinationPath $sourceExpanded -Force
  $drivers=@(Get-ChildItem $expanded -Recurse -File -Filter WinDivert64.sys | Where-Object {$_.Directory.Name -ceq 'x64'})
  if($drivers.Count -ne 1){throw 'WinDivert official x64 driver missing/ambiguous'}
  $driver=$drivers[0].FullName
  $dllPath=Join-Path $drivers[0].Directory.FullName 'WinDivert.dll'
  AssertDivertHash $driver $pins.sys
  AssertDivertHash $dllPath $pins.dll
  $sysSig=Get-AuthenticodeSignature -FilePath $driver
  $dllSig=Get-AuthenticodeSignature -FilePath $dllPath
  if($sysSig.Status -cne 'Valid' -or $sysSig.SignerCertificate.Thumbprint -cne '043589F75FCE2795E7F2CC3E526D46784D5DDAB3'){throw 'WinDivert official x64 driver signature/identity mismatch'}
  # The exact upstream user-mode DLL is unsigned, as proved by H3310.
  # Do not pretend it is signed or re-sign it; its pinned official bytes above
  # establish identity. Any other Authenticode status is unexpected.
  if($dllSig.Status -cne 'NotSigned'){throw 'WinDivert official x64 DLL signature status changed'}
  $srcRoot=@(Get-ChildItem $sourceExpanded -Directory)
  if($srcRoot.Count -ne 1 -or (Get-Content (Join-Path $srcRoot[0].FullName 'VERSION') -Raw).Trim() -cne '2.2.2'){throw 'WinDivert exact source version missing'}
  $licensePath=Join-Path $srcRoot[0].FullName 'LICENSE'
  AssertDivertHash $licensePath $pins.license
  New-Item -ItemType Directory -Force $divertDir | Out-Null
  Copy-Item -LiteralPath $driver (Join-Path $divertDir 'WinDivert64.sys')
  Copy-Item -LiteralPath $dllPath (Join-Path $divertDir 'WinDivert.dll')
  Copy-Item -LiteralPath $source $divertSource
  Copy-Item -LiteralPath $licensePath $divertLicense
  @'
WinDivert 2.2.2, copyright Basil and contributors.
Official upstream: https://github.com/basil00/WinDivert/tree/1789526ecfb9ff5397c94f9f54c1a3dc2fb60440
Unmodified dynamically loaded x64 binaries from official WinDivert-2.2.2-A.zip.
WinDivert is dual licensed under LGPLv3 or GPLv2; this distribution selects LGPLv3.
The accompanying WinDivert-LICENSE.txt and WinDivert-2.2.2-Source.zip provide
the original license and corresponding upstream source. The DLL is a separate,
replaceable dynamically loaded library. The kernel SYS is signed; the exact
official user-mode DLL is not Authenticode-signed.
'@ | Set-Content -Encoding UTF8 $divertNotice
  $divertManifest=[ordered]@{version='2.2.2';source_commit='1789526ecfb9ff5397c94f9f54c1a3dc2fb60440';release_url=$releaseUrl;source_url=$sourceUrl;sha256=$pins;driver_signature=[ordered]@{status=[string]$sysSig.Status;subject=$sysSig.SignerCertificate.Subject;thumbprint=$sysSig.SignerCertificate.Thumbprint};dll_signature=[string]$dllSig.Status;optional=$true}
  Write-Output ('H3310_PACKAGED_WINDIVERT_EXACT '+($divertManifest | ConvertTo-Json -Depth 5 -Compress))
}else{
  foreach($stale in @($divertDir,$divertSource,$divertLicense,$divertNotice)){
    if(Test-Path -LiteralPath $stale){throw 'stale optional WinDivert package components; use a clean output directory'}
  }
}
# Compile helper output is evidence, not shipped product source.
foreach($f in (Get-ChildItem $portable -File | Where-Object {$_.Extension -eq '.cs' -or $_.Name -eq 'roslyn-path.txt'})){Remove-Item $f.FullName}
@'
WBD Windows x64 / WinXDP 1.4 + Wintun 0.14.1
首次使用：完整解压至可写本地目录，以管理员身份启动 WBD.exe。
在“便携与驱动”页点击 WinXDP 驱动安装及 Wintun 驱动安装，再重新检测。
也可在管理员终端执行 WBD.exe --install-drivers（结果写入 driver-install-result.txt）。
无需 Npcap。现有其他应用的驱动不会由 WBD 卸载。
更新：先断开连接并完成原生网络清理，保留 data 目录，替换程序文件。
删除便携目录前先断开；共享系统驱动不会随便携目录删除而卸载。
WinXDP API 就绪不等于当前物理网卡 Native 模式可用或业务已连通。
微软 WinXDP MIT、Wintun 官方分发许可见 licenses。
'@ | Set-Content -Encoding UTF8 (Join-Path $portable 'README-安装.txt')
if($integrated){
 @'
虚拟交换机出口（可选）：断开 WBD，进「网络 → 虚拟交换机配置／注销」。
可选用已经连通的外部交换机，或选 Wi-Fi / 有线网卡后配置，再按「选用当前出口」。
默认仍由 Windows 自动选路；选择仅影响 WBD 的外层及已有的物理 DNS/直连路径，不调整 Windows 默认路由优先级。
专业版已经具备 Hyper-V 核心服务时，不用装图形管理器。家庭版未证实同等物理出口可用。
断开/退出只清理 WBD 隧道；切回「使用系统自动出口」不会删除交换机。想拆除本客户端创建的配置，请断开后通过「注销／恢复网卡」操作。
此版开始的交换机记录独立保留；旧工具或其他程序创建的交换机可以选用，但不会被本客户端删除。
'@ | Add-Content -Encoding UTF8 (Join-Path $portable 'README-安装.txt')
}
if($IncludeWinDivert){
 @'
WinDivert L3 兼容后端（实验，可选）：默认仍使用 WinXDP。
兼容模式的官方 DLL/SYS 位于 drivers/windivert，按需加载。
若驱动被 Windows 安全策略拒绝，不要关闭系统安全保护；保留默认 WinXDP。
卸载/退出只释放本客户端的句柄，不删除其他程序共享的驱动。
'@ | Add-Content -Encoding UTF8 (Join-Path $portable 'README-安装.txt')
}
$files=[ordered]@{}
Get-ChildItem $portable -File -Recurse | Sort-Object FullName | ForEach-Object {
 $key=[IO.Path]::GetRelativePath($portable,$_.FullName).Replace('\','/')
 $files[$key]=(Get-FileHash $_.FullName -Algorithm SHA256).Hash.ToLowerInvariant()
}
$packageManifest=[ordered]@{source_sha=$SourceSHA;arch='windows-amd64';xdp_runtime='1.4.0';wintun='0.14.1';native_fec_acceleration=$true;files=$files}
if($IncludeWinDivert){$packageManifest['windivert']=$divertManifest}
$packageManifest | ConvertTo-Json -Depth 8 | Set-Content (Join-Path $portable 'package-manifest.json')
Compress-Archive -Path (Join-Path $portable '*') -DestinationPath (Join-Path $build 'WBD-Windows-amd64-WinXDP.zip') -Force
Write-Output 'WBD_WINXDP_PORTABLE_PACKAGE_BUILT'
