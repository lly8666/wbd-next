$ErrorActionPreference='Stop'
if($env:GITHUB_ACTIONS -ne 'true' -or $env:GITHUB_REF -ne 'refs/heads/experiment/m0-browser-upload-h3058' -or
   $env:WBD_H3072_IPV6_PERF -ne '1' -or $env:WBD_H3072_PERF_ORDER -notin @('AB','BA') -or
   $env:WIN_PRODUCT_SOURCE -ne '98d218939b8551631504777bf8966bc7ad86d361' -or $env:WIN_PRODUCT_SOURCE -ne $env:LINUX_BINARY_SRC){
  throw 'H3072 requires the exact isolated paired experiment'
}
$control='ea3ec716a3e4d1fa88220af363a9ae5468a71359'
$path='h3070-control/payload'
Expand-Archive h3070-control/WBD-Windows-amd64-WinXDP.zip $path
$manifest=Get-Content "$path/package-manifest.json" -Raw | ConvertFrom-Json -AsHashtable
if($manifest.source_sha -ne $control){throw 'old control manifest SHA mismatch'}
$oldHash=(Get-FileHash "$path/wbd-client.exe").Hash.ToLowerInvariant()
if($oldHash -ne $manifest.files['wbd-client.exe']){throw 'old control exact executable mismatch'}
$newHash=(Get-FileHash current-win/wbd-client-embedded.exe).Hash.ToLowerInvariant()
if($oldHash -eq $newHash){throw 'H3072 before/after must include the actual Go change'}
$fileHash=(Get-FileHash current-win/wbd_engine.dll).Hash.ToLowerInvariant()
$peerHash=(Get-FileHash linux-product/wbd-v4-server).Hash.ToLowerInvariant()
$mode=$env:WBD_WL_PUBLIC_MODE
if($env:WBD_OUTER_STRESS -eq 'ge20'){
  $root=(Resolve-Path -LiteralPath '.').Path
  $guest='/mnt/'+$root.Substring(0,1).ToLowerInvariant()+$root.Substring(2).Replace('\','/')
  & python tools/m0_wl_windows_bounded_cmd.py 425 wsl.exe -d Ubuntu -u root -- bash "$guest/tools/m0_h3069_prepare_seeded_tc.sh"
  if($LASTEXITCODE -ne 0){throw 'no exact kernel seed support'}
  $env:WBD_H3069_GET_SEEDED='1'
  $env:WBD_H3069_TC_PATH='/tmp/wbd-h3069-seeded-tc'
  $env:WBD_H3069_NETEM_SEED=if($env:WBD_H3072_PERF_ORDER -eq 'AB'){'306901'}else{'306902'}
}
$out='result/wl-public'
$armed='result/h3072-perf'
$scratch='result/h3072-scratch'
New-Item -ItemType Directory -Force $armed,$scratch | Out-Null
Copy-Item -Recurse $out "$scratch/template"
$ordinal=$null
foreach($arm in $env:WBD_H3072_PERF_ORDER.ToCharArray()){
  $dest=Join-Path $armed $arm
  New-Item -ItemType Directory -Force $dest | Out-Null
  $exe=if($arm -eq 'A'){"$path/wbd-client.exe"}else{'current-win/wbd-client-embedded.exe'}
  $env:WBD_H3072_PERF_ARM=[string]$arm
  $env:WBD_H3072_PERF_WINDOWS_SOURCE=if($arm -eq 'A'){$control}else{$env:WIN_PRODUCT_SOURCE}
  Copy-Item $exe "$out/wbd-client.exe" -Force
  Copy-Item $exe "$out/wbd-client-embedded.exe" -Force
  if($ordinal){Copy-Item $ordinal "$out/.wbd-next-cold-tuple-ordinal.json" -Force}
  if((Get-FileHash "$out/wbd_engine.dll").Hash.ToLowerInvariant() -ne $fileHash -or
     (Get-FileHash linux-product/wbd-v4-server).Hash.ToLowerInvariant() -ne $peerHash){throw 'same-runner DLL or Linux peer changed'}
  [ordered]@{arm=[string]$arm;win_go_source=$env:WBD_H3072_PERF_WINDOWS_SOURCE;win_go_sha256=(Get-FileHash $exe).Hash.ToLowerInvariant();
    win_rust_sha256=$fileHash;linux_exe_sha256=$peerHash;order=$env:WBD_H3072_PERF_ORDER;seed=$env:WBD_H3069_NETEM_SEED} |
      ConvertTo-Json | Set-Content "$dest/provenance.json"
  try{
    ./tools/m0_outer_windows.ps1
    $row=Get-Content "$out/outer-stress.json" -Raw | ConvertFrom-Json
    if($row.status -ne 'MEASURED' -or $row.arm -ne [string]$arm -or
       $row.windows_go_source -ne $env:WBD_H3072_PERF_WINDOWS_SOURCE -or !$row.runner_resources){
      throw 'missing exact CPU/throughput performance arm receipt'
    }
  }finally{
    foreach($f in @('outer-stress.json','outer-wire.json','outer-router.log',"$mode-report.json")){
      if(Test-Path "$out/$f"){Copy-Item "$out/$f" $dest}
    }
    Move-Item $out "$scratch/$arm"
  }
  $ordinal="$scratch/$arm/.wbd-next-cold-tuple-ordinal.json"
  if(!(Test-Path -LiteralPath $ordinal -PathType Leaf)){throw 'owned cold tuple progression was not preserved'}
  Copy-Item -Recurse "$scratch/template" $out
}
