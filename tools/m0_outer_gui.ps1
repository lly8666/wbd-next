param(
    [string]$LegacyRoot = 'legacy',
    [string]$BinaryDirectory = 'xdp-build',
    [string]$AssemblyReceipt = 'result/assembly.json',
    [string]$OutputDirectory = 'result/outer-gui',
    [string]$SourceSHA = $env:GITHUB_SHA
)
$ErrorActionPreference = 'Stop'
$harnessRoot = Split-Path -Parent $PSScriptRoot
$harnessSHA = (git -C $harnessRoot rev-parse HEAD).Trim()
if ($env:GITHUB_ACTIONS -ne 'true' -or $env:GITHUB_REF -ne 'refs/heads/experiment/m0-dual-rust-tcp' -or
    $harnessSHA -ne $env:GITHUB_SHA -or $SourceSHA -notmatch '^[0-9a-f]{40}$' -or
    (git rev-parse HEAD).Trim() -ne $SourceSHA) {
    throw 'GUI qualification requires exact experiment source and harness on Actions'
}
$original = 'a7a82db31fe736ffedee330795a3234d358f1984'
$legacy = (Resolve-Path -LiteralPath $LegacyRoot).Path
$bin = (Resolve-Path -LiteralPath $BinaryDirectory).Path
$out = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath($OutputDirectory)
$assembly = Get-Content -LiteralPath $AssemblyReceipt -Raw | ConvertFrom-Json
if ($assembly.overlay_source -ne $SourceSHA -or $assembly.legacy_source -ne $original -or
    $assembly.result -ne 'APPLIED_TO_PINNED_TEMP_CLONE' -or (git -C $legacy rev-parse HEAD).Trim() -ne $original) {
    throw 'GUI qualification requires the same-source assembled original Go and WinForms'
}
foreach ($path in @('windows/gui/MainForm.cs','windows/gui/fields.json','docs/PARAMETERS.json')) {
    $pin = @($assembly.files | Where-Object { $_.path -eq $path })
    $hash = git hash-object --no-filters -- (Join-Path $legacy $path)
    if ($LASTEXITCODE -ne 0 -or $pin.Count -ne 1 -or $hash -ne $pin[0].result_blob) {
        throw "assembled GUI pin mismatch: $path"
    }
}
$go = Get-Content -LiteralPath (Join-Path $bin 'timer-go-manifest.json') -Raw | ConvertFrom-Json
$rust = Get-Content -LiteralPath (Join-Path $bin 'current-dll-manifest.json') -Raw | ConvertFrom-Json
$exe = Join-Path $bin 'wbd-client-embedded.exe'
$dll = Join-Path $bin 'wbd_engine.dll'
$exeHash = (Get-FileHash -LiteralPath $exe -Algorithm SHA256).Hash.ToLowerInvariant()
$dllHash = (Get-FileHash -LiteralPath $dll -Algorithm SHA256).Hash.ToLowerInvariant()
if ($go.source_sha -ne $SourceSHA -or $rust.source_sha -ne $SourceSHA -or $rust.lab -ne $false -or
    $exeHash -ne $go.exe -or $dllHash -ne $rust.dll) {
    throw 'GUI qualification cannot reuse stale or pressure-lab native binaries'
}
if (Test-Path -LiteralPath $out) { throw 'GUI qualification requires a fresh output directory' }
# Use the candidate checkout's H2960 compiler and GUI glue, not a newer harness copy.
$build = (Resolve-Path -LiteralPath 'tools/m0_plan028_h1640_win_gui_compile.ps1').Path
$parameters = @{ LegacyRoot = $legacy; OutputDirectory = $out; SourceSHA = $SourceSHA; Version = 'm0-native-outer' }
& $build @parameters
if ($LASTEXITCODE -ne 0) { throw 'exact-source WinForms compiler failed' }
Copy-Item -LiteralPath $exe -Destination (Join-Path $out 'wbd-client.exe')
Copy-Item -LiteralPath $dll -Destination $out

$csc = (Get-Content -LiteralPath (Join-Path $out 'roslyn-path.txt') -Raw).Trim()
$fw = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Reference Assemblies/Microsoft/Framework/.NETFramework/v4.8'
$refs = @('mscorlib','System','System.Core','System.Drawing','System.Windows.Forms','System.Web.Extensions','System.ServiceProcess') |
    ForEach-Object {'/reference:' + (Join-Path $fw ($_ + '.dll'))}
$gui = Join-Path $out 'WBD.exe'
$harness = Join-Path $out 'M0OuterGui.exe'
$opts = @('/nologo','/noconfig','/nostdlib+','/langversion:latest','/target:exe','/platform:x64','/utf8output','/codepage:65001')
& $csc @opts ('/out:' + $harness) @refs ('/reference:' + $gui) (Join-Path $PSScriptRoot 'm0_outer_gui.cs')
if ($LASTEXITCODE -ne 0) { throw 'WinForms qualification harness compiler failed' }
& $harness $out
if ($LASTEXITCODE -ne 0) { throw 'WinForms profile/Go --check-config verification failed' }
$result = Get-Content -LiteralPath (Join-Path $out 'gui-cases.json') -Raw | ConvertFrom-Json
[ordered]@{
    result = 'PASS'; source_sha = $SourceSHA; harness_sha = $harnessSHA; original_go = $original
    go_sha256 = $exeHash; rust_sha256 = $dllHash
    winforms_sha256 = (Get-FileHash -LiteralPath $gui -Algorithm SHA256).Hash.ToLowerInvariant()
    scope = 'REAL_CURRENT_WINFORMS_PROFILE_AND_NATIVE_GO_RUST_CHECK_CONFIG_ONLY'
    driver_install = 'NOT_RUN'; network = 'NOT_RUN'; os_applied = 'NOT_RUN'
    cases = $result.cases; ipv6_below_1280_rejected = $result.ipv6_below_1280_rejected
    ipv6_profile_reopened = $result.ipv6_profile_reopened
    qos_gui_reload = $result.qos_gui_reload; qos_legacy_defaults = $result.qos_legacy_defaults
    qos_invalid_config_rejected = $result.qos_invalid_config_rejected
} | ConvertTo-Json -Depth 8 | Set-Content -LiteralPath (Join-Path $out 'qualification.json') -Encoding utf8
Write-Output "M0_OUTER_GUI_PASS source=$SourceSHA harness=$harnessSHA"
