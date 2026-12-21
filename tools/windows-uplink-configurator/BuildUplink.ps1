param([Parameter(Mandatory=$true)][string]$OutputDirectory,[Parameter(Mandatory=$true)][string]$SdkInclude)
$ErrorActionPreference='Stop'
$out=[IO.Path]::GetFullPath($OutputDirectory)
$sdk=(Resolve-Path -LiteralPath $SdkInclude).Path
$src=$PSScriptRoot
if(!(Test-Path (Join-Path $sdk 'xdpapi.h'))){throw 'Microsoft WinXDP SDK 1.4 headers unavailable'}
$null=New-Item -ItemType Directory -Force $out
$temp=Join-Path $env:RUNNER_TEMP ('wbd-uplink-build-'+[Guid]::NewGuid().ToString('N'))
$null=New-Item -ItemType Directory -Force $temp
try {
    $vswhere=Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
    $vs=& $vswhere -latest -products '*' -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath
    if(!$vs){throw 'MSVC x64 unavailable'}
    $probe=Join-Path $out 'WBD-XDP-Bind.exe'
    $cmd='call "'+$vs+'\VC\Auxiliary\Build\vcvars64.bat" && cl /nologo /EHsc /std:c++17 /O2 /MT /W4 /I"'+$sdk+'" /Fo"'+$temp+'\BindProbe.obj" /Fe"'+$probe+'" "'+(Join-Path $src 'BindProbe.cpp')+'" ntdll.lib onecore.lib ws2_32.lib'
    & cmd.exe /d /s /c $cmd
    if($LASTEXITCODE -ne 0){throw 'Microsoft WinXDP bind probe compilation failed'}
    $hash=Join-Path $temp 'probe-sha.txt'
    (Get-FileHash -LiteralPath $probe -Algorithm SHA256).Hash.ToLowerInvariant() | Set-Content -LiteralPath $hash -Encoding ascii
    $csc=Join-Path $env:WINDIR 'Microsoft.NET\Framework64\v4.0.30319\csc.exe'
    $ps51=Join-Path $env:WINDIR 'System32\WindowsPowerShell\v1.0\powershell.exe'
    $sma=(& $ps51 -NoLogo -NoProfile -NonInteractive -Command '[System.Management.Automation.PowerShell].Assembly.Location' | Select-Object -Last 1).Trim()
    if(!(Test-Path -LiteralPath $csc) -or !(Test-Path -LiteralPath $sma)){throw 'inbox .NET Framework or Windows PowerShell not found'}
    $exe=Join-Path $out 'WBD-Uplink-Setup.exe'
    $man=Join-Path $src 'UplinkSetup.manifest'
    $back=Join-Path $src 'Backend.ps1'
    $view=Join-Path $src '../windows-gui'
    $icon=Join-Path $view 'wbd.ico'
    $args=@('/nologo','/codepage:65001','/target:winexe','/platform:x64','/optimize+','/define:WBD_CLIENT_UPLINK',
        "/win32manifest:$man","/win32icon:$icon","/resource:$back,Wbd.Uplink.Backend","/resource:$hash,Wbd.Uplink.ProbeSha",
        "/r:$sma",'/r:System.Drawing.dll','/r:System.Windows.Forms.dll','/r:System.Web.Extensions.dll',"/out:$exe",
        (Join-Path $src 'UplinkSetup.cs'),(Join-Path $src 'HcnRead.cs'),(Join-Path $view 'UiDpi.cs'))
    & $csc @args
    if($LASTEXITCODE -ne 0){throw 'uplink configuration client compile failed'}
    Copy-Item -LiteralPath (Join-Path $view 'winforms.config') -Destination ($exe+'.config')
} finally {
    Remove-Item -LiteralPath $temp -Recurse -Force
}
