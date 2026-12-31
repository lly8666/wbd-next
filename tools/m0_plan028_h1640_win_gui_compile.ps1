param([string]$LegacyRoot,[string]$OutputDirectory,[string]$SourceSHA,[string]$Version,[switch]$IncludeUplink)
$ErrorActionPreference='Stop'
if($SourceSHA -notmatch '^[0-9a-f]{40}$' -or $Version -notmatch '^[A-Za-z0-9.-]+$'){throw 'invalid exact GUI build source/version'}
$root=[IO.Path]::GetFullPath($LegacyRoot)
$out=[IO.Path]::GetFullPath($OutputDirectory)
New-Item -ItemType Directory -Force $out|Out-Null
$pf86=[Environment]::GetFolderPath('ProgramFilesX86')
$vswhere=Join-Path $pf86 'Microsoft Visual Studio/Installer/vswhere.exe'
if(-not(Test-Path $vswhere)){throw 'VM Visual Studio installer discovery missing'}
$vsroot=@(& $vswhere -latest -products '*' -property installationPath | Where-Object {$_ -and (Test-Path $_)}) | Select-Object -First 1
if(-not $vsroot){throw 'VM no installed Visual Studio'}
$cscCandidates=@((Join-Path $vsroot 'MSBuild/Current/Bin/Roslyn/csc.exe'),(Join-Path $vsroot 'MSBuild/15.0/Bin/Roslyn/csc.exe'))
$csc=@($cscCandidates|Where-Object {Test-Path $_}|Select-Object -First 1)
if(-not $csc){$csc=@(Get-ChildItem -Path $vsroot -Filter csc.exe -Recurse -File -ErrorAction SilentlyContinue |Where-Object {$_.FullName -match 'MSBuild.*Roslyn'}|Select-Object -First 1 -ExpandProperty FullName)}
if(-not $csc){throw 'VM no Roslyn csc.exe; no fake GUI pass'}
$csc=[IO.Path]::GetFullPath($csc[0])
$fx=Join-Path $pf86 'Reference Assemblies/Microsoft/Framework/.NETFramework/v4.8'
if(-not(Test-Path (Join-Path $fx 'System.Windows.Forms.dll'))){throw 'VM missing .NET Framework 4.8 assemblies'}
$gen=Join-Path $out 'SourceInfo.cs'
$info='namespace Wbd.Gui {{ static class SourceInfo {{ public const string SHA = "{0}"; public const string Version = "{1}"; }} }}' -f $SourceSHA,$Version
[IO.File]::WriteAllText($gen,$info,[Text.UTF8Encoding]::new($false))
$refs=@('mscorlib','System','System.Core','System.Drawing','System.Windows.Forms','System.Web.Extensions','System.ServiceProcess')|ForEach-Object {'/reference:'+(Join-Path $fx ($_.ToString()+'.dll'))}
$source=@('Portable.cs','MainForm.cs','GuiTests.cs')|ForEach-Object {Join-Path $root ('windows/gui/'+$_)}
$driverSetup=Join-Path $PSScriptRoot 'm0_winxdp_driver_setup.cs'
if(-not(Test-Path $driverSetup)){throw 'H2204 driver source missing; no stub'}
$source+= $driverSetup
foreach($f in $source){if(-not(Test-Path $f)){throw "GUI source missing $f"}}
# PLAN029 own-source deterministic GUI presentation overlay. Never
# mutate the pinned original donor. Derived source is compiled once from
# the exact donor MainForm and source-locked updated Chinese CN semantics.
$originalMain=[IO.File]::ReadAllText($source[1],[Text.Encoding]::UTF8)
$oldChoice='new Choice("bypass-lan-cn", "局域网与中国 IPv4 直连")'
$newChoice='new Choice("bypass-lan-cn", "局域网与中国 IPv4 直连")'
if(([regex]::Matches($originalMain,[regex]::Escape($oldChoice))).Count -ne 1){
  throw 'PLAN029 original GUI route-mode CN choice donor drift, no arbitrary patch'
}
$derivedMain=Join-Path $out 'MainForm-plan029-cn-domain.cs'
[IO.File]::WriteAllText($derivedMain,$originalMain.Replace($oldChoice,$newChoice),[Text.UTF8Encoding]::new($false))
$source[1]=$derivedMain
# The original GUI cold eligibility guard was correct before PLAN029 H2202
# but is stale: the authenticated v2 extension now supports Normal Fixed/
# Auto and Game2/Game4 as well as Normal/off. Retain strict mode grammar and
# all other per-mode validation; remove ONLY this obsolete extra prohibition.
$portableText=[IO.File]::ReadAllText($source[0],[Text.Encoding]::UTF8)
# H3310 GUI-only machine choice: no new Go protocol/profile key.
$carrierSetting='        public bool DriverNoticeAccepted { get; set; }'
$carrierChild='            info.EnvironmentVariables.Remove("WBD_QUALIFICATION_CPU_PROFILE");'
foreach($anchor in @($carrierSetting,$carrierChild)){
 if(([regex]::Matches($portableText,[regex]::Escape($anchor))).Count -ne 1){throw 'H3310 carrier GUI donor anchor drift'}
}
$portableText=$portableText.Replace($carrierSetting,$carrierSetting+"`n"+'        public string WindowsCarrier { get; set; }')
$portableText=$portableText.Replace($carrierChild,$carrierChild+"`n"+'            WindowsCarrierSelection.Configure(store,info);')
$legacyPadGuard='(?m)^\s*if\(mode!=""&&mode!="off"&&\(nativeMode!="off"\|\|lanes!=1\)\)\r?\n\s*throw new InvalidDataException\("新流启动填充当前仅支持 Normal \+ FEC关闭。"\);'
if(([regex]::Matches($portableText,$legacyPadGuard)).Count -ne 1){
 throw 'H2204 GUI obsolete single-mode padding gate donor drift'
}
$portableText=[regex]::Replace($portableText,$legacyPadGuard,
 '                // H2202 strict TLS v2: the authenticated session owns padding mode.')
# Replace driver detection; no obsolete NPF DLL or service readback.
$portableText=$portableText.Replace('public bool Npcap, Wintun, Admin, ClientBusy;', 'public bool WinXdp, WinDivertPackaged, Wintun, Admin, ClientBusy;').Replace('public string NpcapVersion;', 'public string WinXdpVersion;').Replace('"Npcap：" + (Npcap ? NpcapVersion : "未安装或不可加载")','"WinXDP：" + (WinXdp ? WinXdpVersion : "未安装或 API 不可用")')
$portableText=[regex]::Replace($portableText,'(?m)^\s*\[UnmanagedFunctionPointer\(CallingConvention.Cdecl\)\] delegate IntPtr PcapVersion\(\);\r?\n\s*public const string Download = "https://npcap.com/#download";\r?\n','')
$portableText=[regex]::Replace($portableText,'(?s)            string dll = Path.Combine\(Environment.GetFolderPath\(Environment.SpecialFolder.System\), "Npcap", "wpcap.dll"\);.*?            return d;',@'
            int status=DriverSetup.WinXdpStatus(store.Root);
            d.WinXdp=status==0;
            d.WinXdpVersion="1.4 API 就绪";
            d.WinDivertPackaged=WindowsCarrierSelection.HasDivertFiles(store);
            return d;
'@)
$carrierDescription='"  ·  Wintun DLL："'
if(([regex]::Matches($portableText,[regex]::Escape($carrierDescription))).Count -ne 1){throw 'H3310 driver status description anchor drift'}
$portableText=$portableText.Replace($carrierDescription,'"  ·  WinDivert：" + (WinDivertPackaged ? "随包组件存在，连接时加载" : "组件缺失") + "  ·  Wintun DLL："')
$portableText=[regex]::Replace($portableText,'(?m)^\s*public static void OpenDownload\(\) \{.*?\}\s*$','')
$portableText=[regex]::Replace($portableText,'(?m)^\s*\[DllImport\("kernel32.dll"[^\r\n]*\)\] static extern (?:IntPtr LoadLibraryEx|bool FreeLibrary|IntPtr GetProcAddress)\([^\r\n]*\);\r?\n','')
# H2960 exact current native Normal/Game owned Stop receipts.
$stopAnchor='if (e.Data == "WBD_WINDOWS_NATIVE_DISCONNECTED_V1 wal_restored=1 rust_stopped=1") nativeStopped = true;'
if(([regex]::Matches($portableText,[regex]::Escape($stopAnchor))).Count -ne 1){throw 'current GUI native Stop receipt anchor drift'}
$portableText=$portableText.Replace($stopAnchor,'if (IsOwnedNativeStop(e.Data)) nativeStopped = true;')
$stopHelperAnchor='        public static bool HasNetworkResidue(PortableStore store) {'
if(([regex]::Matches($portableText,[regex]::Escape($stopHelperAnchor))).Count -ne 1){throw 'current GUI WAL helper anchor drift'}
$stopHelper=@'
        public static bool IsOwnedNativeStop(string line) {
            return line=="WBD_WINDOWS_NATIVE_DISCONNECTED_V1 wal_restored=1 rust_stopped=1" ||
                   line=="WBD_WINDOWS_GAME_NATIVE_DISCONNECTED lanes=2 wal_restored=1 rust_stopped=1" ||
                   line=="WBD_WINDOWS_GAME_NATIVE_DISCONNECTED lanes=4 wal_restored=1 rust_stopped=1";
        }
'@
$portableText=$portableText.Replace($stopHelperAnchor,$stopHelper+[Environment]::NewLine+$stopHelperAnchor)
if($IncludeUplink) {
 $start='"--native-v4-product --control-stdin --config " + Quote(config)'
 $validate='"--check-config --config " + Quote(config)'
 foreach($anchor in @($start,$validate)) {
  if(([regex]::Matches($portableText,[regex]::Escape($anchor))).Count -ne 1){throw 'Windows uplink launch anchor drift'}
  $portableText=$portableText.Replace($anchor,$anchor+' + WindowsUplinkSelection.NativeArgs(store)')
 }
}
# H3359 The cap is a public persisted JSON integer; private resume count is CLI-only.
$reconnectInt='else if (f.Kind == "Int") value = Convert.ToInt32(value);'
if(([regex]::Matches($portableText,[regex]::Escape($reconnectInt))).Count -ne 1){throw 'H3359 integer conversion anchor drift'}
$portableText=$portableText.Replace($reconnectInt,'else if (f.Key == ReconnectView.Key) value = ReconnectView.ParseLimit(value); '+$reconnectInt)
$portableDerived=Join-Path $out 'Portable-winxdp.cs'
[IO.File]::WriteAllText($portableDerived,$portableText,[Text.UTF8Encoding]::new($false))
$source[0]=$portableDerived
# H2204 GUI: the immutable donor predates encrypted V4 control v2.
# Derive a standalone presentation file; do not edit the pinned Go donor.
# Current original-Go assembly already registers these native V4v2
# selectors; adding another ComboBox list creates duplicate user choices.
$sourceText=[IO.File]::ReadAllText($derivedMain,[Text.Encoding]::UTF8)
foreach($key in @('startup-padding','fec.mode','fec.profile','fec.auto_policy','fec.auto_start_profile','outer-repair')){
 if(-not $sourceText.Contains('f.Key == "'+$key+'"')){
  throw "H2204 assembled WinForms selector missing: $key"
 }
}
$sourceText=$sourceText.Replace('仅TLS启动 · Normal','仅TLS启动 · 双端').Replace('所有TCP/UDP新流 · Normal','所有TCP/UDP新流 · 双端')

# Wire explicit user-requested driver controls into the SOURCE-DERIVED
# original WinForms tab. No post-build patch, no duplicate GUI class.
$driverBarAnchor='driverBar.Controls.Add(Button("Npcap 官方下载", () => Try(Dependencies.OpenDownload)));'
if(([regex]::Matches($sourceText,[regex]::Escape($driverBarAnchor))).Count -ne 1){
 throw 'H2204 driver toolbar source drift'
}
$driverButtons=@'
driverBar.Controls.Add(Button("WinXDP 驱动安装", async () => await RunAsync(InstallWinXdpAsync)));
            driverBar.Controls.Add(Button("Wintun 驱动安装", async () => await RunAsync(InstallWintunOwnedAsync)));
'@
$sourceText=$sourceText.Replace($driverBarAnchor,$driverButtons.Trim())
$methodAnchor='        void RefreshDependencies() { dependencies.Text = detect().Description; }'
if(([regex]::Matches($sourceText,[regex]::Escape($methodAnchor))).Count -ne 1){
 throw 'H2204 driver action methods source drift'
}
$driverMethods=@'
        async Task InstallWinXdpAsync() {
            var d=detect();
            DriverSetup.RequireIdleAdmin(d.Admin,session.Active,d.ClientBusy);
            if(MessageBox.Show(this,"安装随包微软 WinXDP 1.4 驱动；安装后重新检测原生 API。","WinXDP 驱动安装",MessageBoxButtons.YesNo,MessageBoxIcon.Question)!=DialogResult.Yes)return;
            string message=await Task.Run(()=>DriverSetup.InstallWinXdp(store.Root));
            RefreshDependencies();
            Enqueue(message);
        }
        async Task InstallWintunOwnedAsync() {
            var d = detect();
            DriverSetup.RequireIdleAdmin(d.Admin, session.Active, d.ClientBusy);
            string dll = store.InRoot("wintun.dll");
            await Task.Run(() => DriverSetup.VerifyPinnedWintunDll(dll));
            if (MessageBox.Show(this,
                "即将用随包的官方签名 Wintun 0.14.1 创建临时 WBD-Setup 网卡，以便注册驱动。"+
                "操作后仅撤销这张临时网卡，不使用或删除现有网卡，不更改 DNS 和路由。\n"+
                "正常业务的 WBD 网卡仍只在你点击“连接”后由原生客户端创建。",
                "Wintun 驱动安装", MessageBoxButtons.YesNo, MessageBoxIcon.Warning) != DialogResult.Yes)
                return;
            // Recheck ownership after human approval; never race another
            // original native owner/cleanup while doing PnP work.
            d = detect();
            DriverSetup.RequireIdleAdmin(d.Admin, session.Active, d.ClientBusy);
            string message = await Task.Run(() => DriverSetup.InstallWintunWithTemporaryAdapter(dll));
            RefreshDependencies();
            Enqueue(message);
        }
'@
$sourceText=$sourceText.Replace($methodAnchor,$driverMethods+$methodAnchor)
$oldDriverNote='Npcap 需用户从官网安装，免费版不能随包分发或静默安装。'
$newDriverNote='WinXDP 1.4：随包提供微软原版驱动；首次使用点击本页安装，随后重新检测。无需另行下载抓包驱动。'
if(([regex]::Matches($sourceText,[regex]::Escape($oldDriverNote))).Count -ne 1){
 throw 'H2204 original driver help note drift'
}
$sourceText=$sourceText.Replace($oldDriverNote,$newDriverNote)
$sourceText=$sourceText.Replace('安装 Npcap → 重新检测','安装 WinXDP 与 Wintun → 重新检测').Replace('无需安装无线监听支持；','')
$carrierGate='if (!d.Npcap) throw new InvalidOperationException("Npcap 未就绪。请到“便携与驱动”页打开官网下载并安装，再点击重新检测。");'
if(([regex]::Matches($sourceText,[regex]::Escape($carrierGate))).Count -ne 1){throw 'H3310 carrier-specific readiness gate donor drift'}
$sourceText=$sourceText.Replace($carrierGate,'WindowsCarrierSelection.RequireReady(store,d);')
$entryAnchor='                if (args.Length > 0 && args[0] == "--self-test") return GuiTests.Run(root);'
$entry=@'
                if(args.Length==1&&args[0]=="--install-drivers"){
                    try{
                        string message=DriverSetup.InstallAll(root);
                        File.WriteAllText(Path.Combine(root,"driver-install-result.txt"),message);
                        return 0;
                    }catch(Exception e){
                        File.WriteAllText(Path.Combine(root,"driver-install-result.txt"),e.ToString());
                        return 1;
                    }
                }
'@
$sourceText=$sourceText.Replace($entryAnchor,$entry+$entryAnchor)




# Read the new Rust owner quality event on the existing stderr/stdout
# Line queue. Keep FEC V2 semantics without mixing old TX/RX units into loss.
function Replace-OuterQualityAnchor([string]$Text,[string]$Old,[string]$New,[int]$Count=1) {
 if(([regex]::Matches($Text,[regex]::Escape($Old))).Count -ne $Count){throw ('Outer quality donor drift: '+$Old.Substring(0,[Math]::Min(100,$Old.Length)))}
 return $Text.Replace($Old,$New)
}
$sourceText=Replace-OuterQualityAnchor $sourceText 'readonly Label quality = new Label();' @'
readonly Label quality = new Label();
        readonly OuterQualityView outerQuality = new OuterQualityView();
'@
$oldQuality='quality.Text = "运行质量（当前连接）  ·  RTT：未知  ·  首发损失上界：未知  ·  FEC 上行：未知  ·  FEC 下行：未知";'
$newQuality='quality.Text = "FEC 上行：未知  ·  FEC 下行：未知";'
$sourceText=Replace-OuterQualityAnchor $sourceText $oldQuality $newQuality 2
$sourceText=Replace-OuterQualityAnchor $sourceText 'AddWide(fields, quality);' 'AddWide(fields, outerQuality); AddWide(fields, quality);'
$sourceText=Replace-OuterQualityAnchor $sourceText '质量状态每 2 秒轻量刷新；无可信新样本显示“未知”，不把缺数据当成零丢包。FEC 上行显示本端原生应用档位，下行仅显示已协商档位或未知；协商不代表实时收包实测。' '外层真实包损失与往返延迟为粗估（含本地收发），不是业务丢包；括号为未满窗口的实际覆盖时间。样本不足显示未知。FEC 下行只显示已协商档位。'
$sourceText=Replace-OuterQualityAnchor $sourceText 'public string QualityText { get { return quality.Text; } }' @'
public string QualityText { get { return quality.Text; } }
        public string OuterQualityText { get { return outerQuality.TextReceipt; } }
'@
$sourceText=Replace-OuterQualityAnchor $sourceText 'void ClearQuality() {' @'
void ClearQuality() {
            outerQuality.Reset(false);
'@
$sourceText=Replace-OuterQualityAnchor $sourceText 'public bool ApplyQualityLine(string line) {' @'
public bool ApplyQualityLine(string line) {
            if (outerQuality.ApplyLine(line)) return true;
'@
$oldV2=@'
quality.Text = "运行质量（原生统计）  ·  FEC 上行(C→S)：" + QualityFecText(kv2["fec_c2s"]) +
                    "  ·  FEC 下行(S→C)：" + QualityFecText(kv2["fec_s2c"]) +
                    "  ·  原生发送：" + tx.ToString(CultureInfo.InvariantCulture) +
                    "  ·  回注：" + rx.ToString(CultureInfo.InvariantCulture) +
                    "  ·  RTT：未知  ·  首发损失上界：未知";
'@
$newV2=@'
quality.Text = "FEC 上行(C→S)：" + QualityFecText(kv2["fec_c2s"]) +
                    "  ·  FEC 下行(S→C)：" + QualityFecText(kv2["fec_s2c"]);
'@
$sourceText=Replace-OuterQualityAnchor $sourceText ($oldV2.TrimEnd()) ($newV2.TrimEnd())
$oldV1=@'
quality.Text = "运行质量（当前连接）  ·  RTT：" + rttText +
                "  ·  首发损失上界：" + lossText + "  ·  实际发送 FEC：" + fecText;
'@
$sourceText=Replace-OuterQualityAnchor $sourceText ($oldV1.TrimEnd()) 'quality.Text = "FEC 上行：" + fecText + "  ·  FEC 下行：未知";'
$sourceText=Replace-OuterQualityAnchor $sourceText 'if (lastQuality != DateTime.MinValue && (DateTime.UtcNow-lastQuality).TotalSeconds > 8) ClearQuality();' @'
outerQuality.Tick();
            if (lastQuality != DateTime.MinValue && (DateTime.UtcNow-lastQuality).TotalSeconds > 8) {
                lastQuality=DateTime.MinValue;
                quality.Text="FEC 上行：未知  ·  FEC 下行：未知";
            }
'@
$sourceText=Replace-OuterQualityAnchor $sourceText 'await session.StartAsync(store.InRoot("data/active.json"));' @'
outerQuality.Reset(true);
            await session.StartAsync(store.InRoot("data/active.json"));
'@
$sourceText=Replace-OuterQualityAnchor $sourceText 'await session.StartAsync(config);' @'
outerQuality.Reset(true);
            await session.StartAsync(config);
'@
# The lease-change restart remains in the same process; Stop joins the
# redirected streams. Drain queued old events before resetting.
$restartMatch='(?m)(string config=store\.InRoot\("data/active\.json"\);\r?\n[ \t]*await session\.StopAsync\(\);)'
if(([regex]::Matches($sourceText,$restartMatch)).Count -ne 1){throw 'Outer quality lease restart donor drift'}
$sourceText=[regex]::Replace($sourceText,$restartMatch,('$1'+[Environment]::NewLine+'            Drain(); leaseRestart=false; ClearQuality();'))

if($IncludeUplink) {
 $class='public sealed class MainForm : Form'
 $panel='AddWide(fields, bar); AddWide(fields, Note("外层支持 IPv4 和 IPv6'
 foreach($anchor in @($class,$panel)) {
  if(([regex]::Matches($sourceText,[regex]::Escape($anchor))).Count -ne 1){throw 'Windows uplink network panel anchor drift'}
 }
 $sourceText=$sourceText.Replace($class,'public sealed partial class MainForm : Form').Replace($panel,'AddWide(fields, BuildWindowsUplinkPanel()); '+$panel)
 $source+=(Join-Path $PSScriptRoot 'm0_h3111_windows_uplink_ui.cs')
}
# H3359 native owns every ordinary reconnect. GUI never starts a replacement
# child for old lease-change events or native terminal reasons. After a true
# child exit it joins stdout/stderr, then performs only exact owned WAL cleanup.
$sourceText=Replace-OuterQualityAnchor $sourceText 'bool leaseRestart;' 'bool reconnectSuppress, reconnectRecovering; string reconnectTerminal;'
$sourceText=Replace-OuterQualityAnchor $sourceText 'leaseRestart = false;' 'reconnectSuppress = true; reconnectRecovering=false; reconnectTerminal=null;' 2
$sourceText=Replace-OuterQualityAnchor $sourceText 'connectedId = editing.Id; osAppliedReceipt = false; clientReadyReceipt = false;' @'
connectedId = editing.Id; osAppliedReceipt = false; clientReadyReceipt = false;
            reconnectSuppress=false; reconnectRecovering=false; reconnectTerminal=null;
'@
$sourceText=Replace-OuterQualityAnchor $sourceText 'editing.Name = name.Text.Trim();' @'
ReconnectView.ParseLimit(editors[ReconnectView.Key].Text.Trim());
            editing.Name = name.Text.Trim();
'@
$sourceText=Replace-OuterQualityAnchor $sourceText 'if (connectedId == null || !session.Active) return true;' 'if (connectedId == null || !session.Active || reconnectSuppress || reconnectTerminal!=null) return true;'
$sourceText=Replace-OuterQualityAnchor $sourceText 'if (line.Contains("WBD_CLIENT_LEASE_CHANGED")) leaseRestart = true;' 'ApplyReconnectLine(line);'
$sourceText=Replace-OuterQualityAnchor $sourceText 'for (int i = 0; i < 32; i++) {' 'for (int i = 0; i < (session.Active ? 32 : 256); i++) {'
$endPattern='(?s)if \(!busy && connectedId != null && !session\.Active\) \{.*?async Task RestartAssignedLeaseAsync\(\) \{.*?\}\s*(?=void ShowState\(string text\))'
if(([regex]::Matches($sourceText,$endPattern)).Count -ne 1){throw 'H3359 obsolete lease restart/exit anchor drift'}
$endReplacement=@'
if (!busy && connectedId != null && !session.Active && !exiting && !reconnectSuppress)
                _ = RunAsync(FinishEndedChildAsync);
        }
        public bool ApplyReconnectLine(string line) {
            string caption;
            bool retry=ReconnectView.Retry(line,out caption);
            string terminal=ReconnectView.Terminal(line);
            bool ready=line=="WBD_RECONNECT_READY";
            if(!retry && terminal==null && !ready) return false;
            if(connectedId==null || reconnectSuppress) return true;
            if(terminal!=null) {
                // Exhaustion includes its exact count. The following generic
                // terminal must not erase that more useful receipt.
                if(reconnectTerminal==null || line!="WBD_RECONNECT_TERMINAL reason=exhausted")
                    reconnectTerminal=terminal;
                reconnectRecovering=false; osAppliedReceipt=clientReadyReceipt=false; ClearQuality();
                ShowState(reconnectTerminal);
            } else if(reconnectTerminal==null && retry) {
                reconnectRecovering=true; osAppliedReceipt=clientReadyReceipt=false; ClearQuality();
                ShowState(caption);
            } else if(reconnectTerminal==null && ready && reconnectRecovering) {
                reconnectRecovering=false;
                outerQuality.Reset(true);
                // Existing native exact Applied and READY receipts above,
                // never the retry marker itself, authorize connected state.
            }
            return true;
        }
        async Task FinishEndedChildAsync() {
            // Active=false alone is not the end-of-stream proof.
            await session.StopAsync();
            Drain();
            string finalState=reconnectTerminal ?? "客户端已退出 · 请查看运行信息";
            connectedId=null; reconnectSuppress=true; reconnectRecovering=false;
            osAppliedReceipt=clientReadyReceipt=false; ClearQuality(); servers.Invalidate();
            if(ClientSession.HasNetworkResidue(store)) {
                ShowState(finalState+" · 正在恢复网络");
                try {
                    await RecoverAsync();
                    ShowState(finalState+" · 网络已恢复");
                } catch(Exception e) {
                    ShowState(finalState+" · 网络恢复未完成");
                    Enqueue("网络恢复： " + Redact(e.Message));
                }
            } else ShowState(finalState);
        }
'@
$sourceText=[regex]::Replace($sourceText,$endPattern,$endReplacement+[Environment]::NewLine+'        ')
$view=Join-Path $PSScriptRoot 'windows-gui'
. (Join-Path $view 'ApplyView.ps1')
$sourceText=Set-H3114WindowsView $sourceText $IncludeUplink.IsPresent
$source+=@('UiDpi.cs','MainView.cs','OuterQualityView.cs','ReconnectView.cs'|ForEach-Object {Join-Path $view $_})
[IO.File]::WriteAllText($derivedMain,$sourceText,[Text.UTF8Encoding]::new($false))
# Run the source-donor GUI field-by-field / actual Go --check-config regression
# with the 029B/H2202 additions: stale test fixture must not be mistaken for
# a native product failure or be silently skipped.
$tests=[IO.File]::ReadAllText($source[2],[Text.Encoding]::UTF8)
$tests=$tests.Replace("NpcapVersion","WinXdpVersion").Replace("Npcap","WinXdp")
# Native DNS off was accepted by the legacy GUI fixture but never runnable
# with the one-IPv4-resolver owner. Keep the positive controls launchable.
$tests=$tests.Replace('{"dns-hijack",false}','{"dns-hijack",true}')
$mutator='{"diagnostic-interval","2s"}'
if(([regex]::Matches($tests,[regex]::Escape($mutator))).Count -ne 1){throw 'H2204 GUI test mutator donor drift'}
# The assembled H2204 donor already has FEC2, outer-repair and TLS CA
# fields. The original GUI fixture should be enriched ONLY with absent
# parameters: duplicating a key in Dictionary<> is a real GUI self-test FAIL.
$mutStart=$tests.IndexOf('var mutations = new Dictionary<string, object> {')
if($mutStart -lt 0){throw 'H2204 GUI mutation dictionary donor drift'}
$mutEnd=$tests.IndexOf('};',$mutStart)
if($mutEnd -lt 0){throw 'H2204 GUI mutation dictionary terminator missing'}
$existingMutations=$tests.Substring($mutStart,$mutEnd-$mutStart)
$additional=@(
 @('route-key','"Abcde12345RandomRouteKey2026"'),@('startup-padding','"flows"'),@('fec.mode','"off"'),
 @('fec.profile','"strong"'),@('fec.auto_policy','"normal"'),
 @('fec.auto_start_profile','"strong"'),@('outer-repair','"on"'),
 @('dns.direct','"223.5.5.5"'),@('dns.tunnel','"1.1.1.1"'),@('dns.capture4','"192.0.2.53"'),
 @('direct-flow-hard','16384'),@('split-enable','false'),
 @('cn-domain-direct','false'),@('cn-domain-system-dns','false'),@('cn-rules-file','""'),
 @('reconnect-max-attempts','3'),@('health.keepalive_seconds','15'),@('health.dead_after_seconds','90'),
 @('health.idle_dormant_seconds','0'),@('tls-ca-pem','""'),
  @('tls-verify-server','true')
)
$additions=@()
foreach($entry in $additional){
 $key=[string]$entry[0]
 $signature='{"'+$key+'",'
 if(-not $existingMutations.Contains($signature)){
  $additions+=('{"'+$key+'",'+[string]$entry[1]+'}')
 }
}
if($additions.Count -gt 0){
 $tests=$tests.Replace($mutator,$mutator+','+[string]::Join(',', $additions))
}

# GUI's deliberately retired legacy fields live in a hidden Compat
# section (no WinForms tab). Test only visible fields in the editor loop;
# admission compatibility and negative cases are exercised separately.
$visibleTest='foreach (Field f in store.Fields.Where(f => !f.Managed && !PortableStore.IsNativeCarrierField(f.Key)))'
if(([regex]::Matches($tests,[regex]::Escape($visibleTest))).Count -ne 1){throw 'H2204 actual GUI visible field fixture drift'}
$tests=$tests.Replace($visibleTest,
 'foreach (Field f in store.Fields.Where(f => !f.Managed && !PortableStore.IsNativeCarrierField(f.Key) && f.Section!="兼容"))')
# H2213 donor now exposes an independent short route-key field. The QA
# field-by-field mutation must choose short OR legacy hex, never both.
# This only enriches the derived GUI TEST fixture; original donor and
# production Windows GUI/Go/Rust sources remain untouched.
$shortMutation='var saved = new Dictionary<string, object>(p.Values); p.Values[f.Key] = mutations[f.Key];'
if(([regex]::Matches($tests,[regex]::Escape($shortMutation))).Count -ne 1){throw 'H2213 short route-key GUI mutation source drift'}
$tests=$tests.Replace($shortMutation,
 'var saved = new Dictionary<string, object>(p.Values); p.Values[f.Key] = mutations[f.Key]; if(f.Key=="route-key") p.Values["route-key-hex"]="";')
$oldSecret='Assert(Convert.ToString(actual["password"])=="configured" && Convert.ToString(actual["route-key-hex"])=="configured", "validator credentials redacted: " + f.Key);'
if(([regex]::Matches($tests,[regex]::Escape($oldSecret))).Count -ne 1){throw 'H2213 GUI credential assertion donor drift'}
$tests=$tests.Replace($oldSecret,
 'Assert(Convert.ToString(actual["password"])=="configured" && actual.ContainsKey(f.Key=="route-key" ? "route-key" : "route-key-hex") && Convert.ToString(actual[f.Key=="route-key" ? "route-key" : "route-key-hex"])=="configured", "validator credentials redacted: " + f.Key);')

# Regression: Normal FEC2 Fixed/Auto + Game2/4 must accept the authenticated
# v2 selector through the ACTUAL GUI portable config and original Go CLI.
# Source/current CLI admission is tested, never a fabricated OS Applied.
$nativePadAnchor='                    // Every 028 native supported GUI mode is checked by the'
if(([regex]::Matches($tests,[regex]::Escape($nativePadAnchor))).Count -ne 1){throw 'H2204 GUI native pad positive-test anchor drift'}
$nativePadTests=@'
                    foreach (var pad in new[] {
                        new object[]{"fixed",1,"tls"},
                        new object[]{"auto",1,"flows"},
                        new object[]{"off",2,"flows"},
                        new object[]{"fixed",4,"tls"}
                    }) {
                        p.Values["fec.mode"]=(string)pad[0];
                        p.Values["lanes"]=(int)pad[1];
                        p.Values["startup-padding"]=(string)pad[2];
                        var legal=store.Effective(p);
                        store.WriteAtomic("data/v2-padding.json",store.Json.Serialize(legal));
                        var checkedV2=Wait(real.ValidateAsync(store.InRoot("data/v2-padding.json")));
                        Assert(Convert.ToString(checkedV2["startup-padding"])==(string)pad[2] &&
                               Convert.ToInt32(checkedV2["lanes"])==(int)pad[1] &&
                               Convert.ToString(checkedV2["fec.mode"])==(string)pad[0],
                               "strict V4v2 GUI/Go startup padding cross-mode admissible");
                    }
                    p.Values["fec.mode"]="off";p.Values["lanes"]=1;p.Values["startup-padding"]="off";
'@
$tests=$tests.Replace($nativePadAnchor,$nativePadTests+$nativePadAnchor)
# The original GUI no longer persists the retired dns4 key after native
# single-DNS migration. Keep the malformed IPv6 DNS negative test but send
# it through the actual new dns.tunnel key, not a nonexistent dictionary key.
$oldDnsNegative='{"dns4","::1"}'
if(([regex]::Matches($tests,[regex]::Escape($oldDnsNegative))).Count -ne 1){
 throw 'H2204 GUI obsolete DNS negative test donor drift'
}
$tests=$tests.Replace($oldDnsNegative,'{"dns.tunnel","::1"}')

# A separate legacy checkbox was retired by the native V4v2 GUI.
# Exercise the real canonical startup-padding ComboBox instead of trying
# to set a hidden/nonexistent tls-startup-padding editor.
$oldWidget='{"mtu",1280},{"tls-startup-padding",true}'
$oldExpect='Convert.ToBoolean(p.Values["tls-startup-padding"])'
if(([regex]::Matches($tests,[regex]::Escape($oldWidget))).Count -ne 1 -or
   ([regex]::Matches($tests,[regex]::Escape($oldExpect))).Count -ne 1){
 throw 'H2204 obsolete WinForms startup checkbox test donor drift'
}
$tests=$tests.Replace($oldWidget,'{"mtu",1280},{"startup-padding","tls"}')
$tests=$tests.Replace($oldExpect,'Convert.ToString(p.Values["startup-padding"])=="tls"')

# No automatic driver install in CI. Exercise the real toolbar and dangerous
# boundary decisions through in-memory WinForms tests + negative signatures.
$testStart='                var store = new PortableStore(root);'
if(([regex]::Matches($tests,[regex]::Escape($testStart))).Count -ne 1){throw 'H2204 driver test setup drift'}
$driverNegatives=@'
                // Explicit compatible carrier is a host UI preference; default
                // XDP survives old profile migration and environment overrides.
                string savedCarrier=store.Book.WindowsCarrier;
                try {
                    store.Book.WindowsCarrier=null;
                    Assert(WindowsCarrierSelection.Read(store)=="xdp","H3310 missing legacy carrier defaults XDP");
                    var inherited=new ProcessStartInfo(store.InRoot("wbd-client.exe")){UseShellExecute=false};
                    inherited.EnvironmentVariables["WBD_WINDOWS_CARRIER"]="divert";
                    WindowsCarrierSelection.Configure(store,inherited);
                    Assert(inherited.EnvironmentVariables["WBD_WINDOWS_CARRIER"]=="xdp","H3310 explicit XDP overrides inherited compatible backend");
                    using(var carrierForm=new MainForm(store,new FakeSession(),()=>new DependencyState())){
                        var selector=carrierForm.Controls.Find("WindowsCarrierSelector",true).Single() as ComboBox;
                        Assert(selector!=null&&selector.Items.Count==2&&selector.SelectedIndex==0,"H3310 visible dual carrier selector defaults XDP");
                        selector.SelectedIndex=1;
                        var carrierReopened=new PortableStore(store.Root);
                        Assert(WindowsCarrierSelection.Read(carrierReopened)=="divert","H3310 WinDivert choice persisted");
                        using(var carrierSession=new ClientSession(carrierReopened)){
                            var infoMethod=typeof(ClientSession).GetMethod("Info",System.Reflection.BindingFlags.Instance|System.Reflection.BindingFlags.NonPublic);
                            var child=(ProcessStartInfo)infoMethod.Invoke(carrierSession,new object[]{"--native-v4-product"});
                            Assert(child.EnvironmentVariables["WBD_WINDOWS_CARRIER"]=="divert","H3310 actual child launch gets explicit WinDivert env");
                        }
                        WindowsCarrierSelection.RequireReady(store,new DependencyState{WinXdp=false,WinDivertPackaged=true});
                        Assert(true,"H3310 WinDivert choice independent of unavailable XDP");
                        bool missingDivert=false;
                        try{WindowsCarrierSelection.RequireReady(store,new DependencyState{WinXdp=true,WinDivertPackaged=false});}catch(InvalidOperationException){missingDivert=true;}
                        Assert(missingDivert,"H3310 missing WinDivert components fail without XDP fallback");
                        selector.SelectedIndex=0;
                        bool missingXdp=false;
                        try{WindowsCarrierSelection.RequireReady(store,new DependencyState{WinXdp=false,WinDivertPackaged=true});}catch(InvalidOperationException){missingXdp=true;}
                        Assert(missingXdp,"H3310 explicit XDP retains its existing driver readiness gate");
                    }
                    store.Book.WindowsCarrier="unknown";
                    bool badCarrier=false;
                    try{WindowsCarrierSelection.Read(store);}catch(InvalidDataException){badCarrier=true;}
                    Assert(badCarrier,"H3310 invalid saved carrier refused");
                }finally{store.Book.WindowsCarrier=savedCarrier;store.Save();}
                Assert(ClientSession.IsOwnedNativeStop("WBD_WINDOWS_NATIVE_DISCONNECTED_V1 wal_restored=1 rust_stopped=1"),"H2960 Normal owned Stop receipt");
                foreach(int lanes in new[]{2,4}) {
                    Assert(ClientSession.IsOwnedNativeStop("WBD_WINDOWS_GAME_NATIVE_DISCONNECTED lanes="+lanes+" wal_restored=1 rust_stopped=1"),"H2960 Game owned Stop receipt "+lanes);
                    Assert(!ClientSession.IsOwnedNativeStop("WBD_WINDOWS_GAME_NATIVE_DISCONNECTED lanes="+lanes+" wal_restored=0 rust_stopped=1"),"H2960 incomplete Game WAL not Stop "+lanes);
                }
                Assert(!ClientSession.IsOwnedNativeStop("WBD_WINDOWS_GAME_NATIVE_DISCONNECTED lanes=3 wal_restored=1 rust_stopped=1"),"H2960 unsupported lanes not Stop");
                Assert(DriverSetup.XdpVersion=="1.4.0","WinXDP release driver version");
                foreach (var state in new[] {
                    new [] {false,false,false}, new [] {true,true,false}, new [] {true,false,true}
                }) {
                    bool rejected=false;
                    try { DriverSetup.RequireIdleAdmin(state[0],state[1],state[2]); }
                    catch(InvalidOperationException){rejected=true;}
                    Assert(rejected, "driver install denies non-admin or active native owner");
                }
                DriverSetup.RequireIdleAdmin(true,false,false);
                Assert(DriverSetup.WinXdpStatus(Path.Combine(root,"missing-driver-root"))!=0,"missing XDP DLL is not ready");
                bool forgedWintunDenied=false;
                try {DriverSetup.VerifyPinnedWintunDll(Path.Combine(root,"wintun-forged.dll"));}
                catch(Exception){forgedWintunDenied=true;}
                Assert(forgedWintunDenied,"Wintun missing/unpinned DLL rejects before driver PnP");
'@
$tests=$tests.Replace($testStart,$testStart+"`r`n"+$driverNegatives)
$tabsAnchor='                    Assert(actualTabs != null,"native WinForms main tabs exist");'
if(([regex]::Matches($tests,[regex]::Escape($tabsAnchor))).Count -ne 1){throw 'H2204 driver buttons test tab drift'}
$testButtons=@'
                    var driverPage=actualTabs.TabPages.Cast<TabPage>().FirstOrDefault(x=>x.Text=="便携与驱动");
                    Assert(driverPage!=null,"WinForms has dedicated driver setup page");
                    var driverButtonNames=new List<string>();
                    Action<Control> inspectDriverButtons=null;
                    inspectDriverButtons=c=>{
                        if(c is Button)driverButtonNames.Add(c.Text);
                        foreach(Control child in c.Controls)inspectDriverButtons(child);
                    };
                    inspectDriverButtons(driverPage);
                    Assert(driverButtonNames.Contains("WinXDP 驱动安装"),"visible bundled WinXDP install");
                    Assert(!driverButtonNames.Any(x=>x.Contains("Npcap")),"obsolete Npcap controls absent");
                    Assert(driverButtonNames.Contains("Wintun 驱动安装"),"visible native owned Wintun PnP bootstrap button");
                    Assert(driverButtonNames.Contains("重新检测"),"visible native driver readback button");
'@
$tests=$tests.Replace($tabsAnchor,$tabsAnchor+"`r`n"+$testButtons)


# Exercise the same actual WinForms controls and Line->Drain parser used by
# Rust stderr. Old V1/V2 remain recognized but only their FEC is presented.
$tests=Replace-OuterQualityAnchor $tests 'form.QualityText.Contains("RTT：未知") && form.QualityText.Contains("FEC 上行：未知")' 'form.OuterQualityText.Contains("未连接") && form.QualityText.Contains("FEC 上行：未知")'
$tests=Replace-OuterQualityAnchor $tests 'form.QualityText.Contains("83ms") && form.QualityText.Contains("1.3%") && form.QualityText.Contains("R8")' 'form.QualityText.Contains("R8") && form.OuterQualityText.Contains("未连接")'
$oldCounts=@'
form.QualityText.Contains("原生发送：27") && form.QualityText.Contains("回注：8")
'@
$tests=Replace-OuterQualityAnchor $tests ($oldCounts.TrimEnd()) '!form.QualityText.Contains("原生发送") && !form.QualityText.Contains("回注")'
$tests=Replace-OuterQualityAnchor $tests 'form.QualityText.Contains("RTT：未知")' 'form.OuterQualityText.Contains("未连接")'
$tests=Replace-OuterQualityAnchor $tests 'public bool FailStop;' @'
public bool FailStop;
            public void PublishQuality(string line) { if(Line!=null)Line(line); }
'@
# The fake Start queues READY; do not pump the GUI message loop until the
# existing explicit Applied-only/READY-only readiness assertions have run.
$qaAnchor='Assert(form.StateText.StartsWith("已连接"),"duplicate READY cannot downgrade");'
$qa=@'
                    Assert(form.OuterQualityText.Contains("正在采样") &&
                           form.Controls.Find("OuterQualityPanel",true).Length==1 &&
                           form.Controls.Find("OuterQuality5_1",true).Length==1 &&
                           form.Controls.Find("OuterQuality30_1",true).Length==1 &&
                           form.Controls.Find("OuterQuality60_1",true).Length==1,
                           "native rolling quality panel starts empty with all three windows");
                    string sample=@"WBD_CLIENT_OUTER_QUALITY_V1 {""session"":7,""mono_ms"":15000,""age_ms"":0,""windows"":[{""minutes"":5,""coverage_ms"":15000,""partial"":true,""up_loss_bp"":0,""down_loss_bp"":1234,""up_sent"":80,""down_sent"":120,""rtt_samples"":10,""rtt_p50_ms"":121,""rtt_p95_ms"":145},{""minutes"":30,""coverage_ms"":15000,""partial"":true,""up_loss_bp"":null,""down_loss_bp"":null,""up_sent"":0,""down_sent"":0,""rtt_samples"":0,""rtt_p50_ms"":null,""rtt_p95_ms"":null},{""minutes"":60,""coverage_ms"":15000,""partial"":true,""up_loss_bp"":0,""down_loss_bp"":0,""up_sent"":1,""down_sent"":1,""rtt_samples"":1,""rtt_p50_ms"":0,""rtt_p95_ms"":0}]}";
                    fake.PublishQuality(sample);
                    DateTime untilQuality=DateTime.UtcNow.AddSeconds(3);
                    while(!form.OuterQualityText.Contains("12.34%") && DateTime.UtcNow<untilQuality){Application.DoEvents();System.Threading.Thread.Sleep(10);}
                    Assert(form.Controls.Find("OuterQuality5_1",true)[0].Text=="0.00%（样本少）" &&
                           form.Controls.Find("OuterQuality5_2",true)[0].Text=="12.34%" &&
                           form.Controls.Find("OuterQuality5_3",true)[0].Text=="121ms（样本少）" &&
                           form.Controls.Find("OuterQuality5_4",true)[0].Text=="145ms（样本少）" &&
                           form.Controls.Find("OuterQuality30_1",true)[0].Text=="未知" &&
                           form.Controls.Find("OuterQuality60_1",true)[0].Text=="未知" &&
                           form.Controls.Find("OuterQuality60_3",true)[0].Text=="<1ms（样本少）" &&
                           form.OuterQualityText.Contains("5分钟（15秒）"),
                           "owner event shows observed zero, directional loss, RTT p50/p95, partial coverage and unknown small samples");
                    Assert(form.ApplyQualityLine("WBD_CLIENT_QUALITY_V2 rtt_ms=120 loss_pct=10.0 tx_ipv4=200 rx_ipv4=300 fec_c2s=applied-strong fec_s2c=unknown quality_source=authenticated-lowrate-quality") &&
                           form.QualityText.Contains("已应用 · strong") &&
                           form.OuterQualityText.Contains("12.34%"),
                           "legacy FEC updates do not overwrite rolling quality");
                    string aged=sample.Replace("\"mono_ms\":15000","\"mono_ms\":60000").Replace("\"age_ms\":0","\"age_ms\":45000");
                    Assert(form.ApplyQualityLine(aged) && form.OuterQualityText.Contains("12.34%") && form.OuterQualityText.Contains("45 秒前"),
                           "missing three expected reports retains the last known measurement with age");
                    string broken=sample.Replace("\"mono_ms\":15000","\"mono_ms\":61000").Replace("\"down_loss_bp\":1234","\"down_loss_bp\":10001");
                    Assert(form.ApplyQualityLine(broken) && form.OuterQualityText.Contains("12.34%"),"invalid new frame cannot overwrite qualified data");
                    string stale=aged.Replace("\"mono_ms\":60000","\"mono_ms\":120000").Replace("\"age_ms\":45000","\"age_ms\":90001");
                    Assert(form.ApplyQualityLine(stale) && form.OuterQualityText.Contains("数据较旧") &&
                           form.OuterQualityText.Contains("90 秒未更新") && form.OuterQualityText.Contains("12.34%"),
                           "older historical values remain visible with explicit update age");
                    string fresh=sample.Replace("\"session\":7","\"session\":8").Replace("\"mono_ms\":15000","\"mono_ms\":30000").Replace("\"down_loss_bp\":1234","\"down_loss_bp\":4321");
                    Assert(form.ApplyQualityLine(fresh) && form.OuterQualityText.Contains("43.21%") &&
                           form.ApplyQualityLine(stale) && form.OuterQualityText.Contains("43.21%"),
                           "new native generation replaces all windows and retired generation cannot reappear");
                    // Simulate multiple native same-process rotations; no retired-ID
                    // eviction can let an old frame supersede the current generation.
                    for(int id=9;id<=18;id++)
                        Assert(form.ApplyQualityLine(fresh.Replace("\"session\":8","\"session\":"+id)),"generation accepted");
                    Assert(form.ApplyQualityLine(stale) && form.OuterQualityText.Contains("43.21%"),
                           "old generation remains retired after more than eight renewals");
'@
$tests=Replace-OuterQualityAnchor $tests $qaAnchor ($qaAnchor+[Environment]::NewLine+$qa)
$tests=Replace-OuterQualityAnchor $tests 'int before = fake.Events.Count; Wait(form.ConnectSelectedAsync());' @'
int before = fake.Events.Count; Wait(form.ConnectSelectedAsync());
                    Assert(form.OuterQualityText.Contains("正在采样")&&!form.OuterQualityText.Contains("43.21%"),"server switch clears old quality immediately");
'@
$tests=Replace-OuterQualityAnchor $tests 'Assert(form.QualityText.Contains("FEC 下行：未知"),"disconnected Transport quality is UNKNOWN");' @'
Assert(form.QualityText.Contains("FEC 下行：未知") && form.OuterQualityText.Contains("未连接") && !form.OuterQualityText.Contains("43.21%"),"disconnected transport quality is UNKNOWN");
'@

# H3359 actual WinForms and native config regression; obsolete donor lease
# restart is no longer a GUI authority. Test the native event contract.
$leaseTest='(?s)int priorStarts=fake\.Events\.Count\(x=>x\.StartsWith\("start:"\)\);.*?Assert\(fake\.Events\.Last\(\)\.Contains\("203\.0\.113\.19"\),"lease rebuild uses last active server configuration"\);'
if(([regex]::Matches($tests,$leaseTest)).Count -ne 1){throw 'H3359 old lease GUI test drift'}
$reconnectTests=@'
int priorStarts=fake.Events.Count(x=>x.StartsWith("start:"));
                    Assert(form.ApplyReconnectLine("WBD_RECONNECT_RETRY attempt=1 limit=3 delay_ms=1000") &&
                        form.StateText.Contains("第 1 次 / 3") && !form.StateText.StartsWith("已连接"),"H3359 native retry invalidates old readiness");
                    Assert(form.ApplyActivationReceiptLine("WBD_WINDOWS_OS_APPLIED") &&
                        !form.StateText.StartsWith("已连接"),"H3359 retry does not fake actual ready");
                    Assert(form.ApplyActivationReceiptLine("WBD_WINDOWS_CLIENT_READY") &&
                        form.StateText.StartsWith("已连接"),"H3359 true restored owner has both receipts");
                    Assert(form.ApplyReconnectLine("WBD_RECONNECT_READY") &&
                        form.StateText.StartsWith("已连接"),"H3359 actual connection clears retry episode");
                    Assert(form.ApplyReconnectLine("WBD_RECONNECT_RETRY attempt=1 limit=3 delay_ms=1000") &&
                        form.StateText.Contains("第 1 次 / 3"),"H3359 new native failure restarts counter");
                    Assert(form.ApplyReconnectLine("WBD_RECONNECT_EXHAUSTED limit=3 attempts=3") &&
                        form.StateText.Contains("已用完（3 次）"),"H3359 finite native exhaustion visible");
                    Assert(form.ApplyReconnectLine("WBD_RECONNECT_TERMINAL reason=exhausted") &&
                        form.StateText.Contains("已用完（3 次）"),"H3359 generic terminal preserves counted exhaustion");
                    fake.ChangeLease();
                    DateTime leaseDeadline=DateTime.UtcNow.AddSeconds(3);
                    while(DateTime.UtcNow<leaseDeadline){Application.DoEvents();System.Threading.Thread.Sleep(10);}
                    Assert(!fake.Active && fake.Events.Count(x=>x.StartsWith("start:"))==priorStarts &&
                        form.StateText.Contains("已用完（3 次）"),"H3359 terminal child exit and obsolete lease event cannot reset budget or respawn");
                    foreach(string invalid in new[]{"-1","1.5","", "2147483648"}) {
                        bool bad=false;try{ReconnectView.ParseLimit(invalid);}catch(InvalidDataException){bad=true;}
                        Assert(bad,"H3359 invalid reconnect limit rejected");
                    }
                    Assert(ReconnectView.ParseLimit("0")==0 && ReconnectView.ParseLimit("3")==3,"H3359 public cap exact");
                    form.SetEditor(ReconnectView.Key,3); form.SaveEditor();
                    Assert(Convert.ToInt32(store.Effective(store.Book.Profiles.Single(profile=>profile.Id==store.Book.SelectedId))[ReconnectView.Key])==3,"H3359 saved profile carries configured cap");
                    Wait(form.ConnectSelectedAsync());
                    Assert(fake.Active && fake.Events.Count(x=>x.StartsWith("start:"))==priorStarts+1 &&
                        fake.Events.Last().Contains("\"reconnect-max-attempts\":3") &&
                        !fake.Events.Last().Contains("reconnect-attempts-used"),"H3359 explicit new Start passes cap only");
'@
$tests=[regex]::Replace($tests,$leaseTest,$reconnectTests)
if($IncludeUplink) {
 $anchor='                Assert(DriverSetup.XdpVersion=="1.4.0","WinXDP release driver version");'
 if(([regex]::Matches($tests,[regex]::Escape($anchor))).Count -ne 1){throw 'Windows uplink GUI QA anchor drift'}
 $more=@'
                var originalUplink=WindowsUplinkSelection.Read(store);
                var uplinkGuid=new Guid("27b22923-8dba-42b6-a047-27a88c78daf2");
                try {
                    WindowsUplinkSelection.Save(store,null);
                    Assert(WindowsUplinkSelection.NativeArgs(store)=="","legacy/default profiles add no uplink constraint");
                    Assert(WindowsUplinkSelection.ApplyReceipt(store,new WindowsUplinkSelection{
                        Guid=uplinkGuid.ToString("D"),Alias="vEthernet (测试)" }),"host interface receipt saved");
                    Assert(WindowsUplinkSelection.NativeArgs(store)==" --uplink-guid "+uplinkGuid.ToString("D"),"same saved GUID reaches native launch and validate");
                    Assert(!WindowsUplinkSelection.ApplyReceipt(store,new WindowsUplinkSelection{Removed=new[]{Guid.NewGuid().ToString("D")}}),"unrelated cleanup does not clear uplink");
                    Assert(WindowsUplinkSelection.ApplyReceipt(store,new WindowsUplinkSelection{Removed=new[]{uplinkGuid.ToString("D")}})&&
                        WindowsUplinkSelection.NativeArgs(store)=="","owned rollback restores system automatic");
                    using(var uplinkForm=new MainForm(store,new FakeSession(),()=>new DependencyState())){
                        Assert(uplinkForm.Controls.Find("ConfigureWindowsUplink",true).Length==1&&
                            uplinkForm.Controls.Find("AutoWindowsUplink",true).Length==1,"uplink choices visible in Windows network page");
                    }
                } finally { WindowsUplinkSelection.Save(store,originalUplink); }
'@
 $tests=$tests.Replace($anchor,$more+[Environment]::NewLine+$anchor)
}
if($IncludeUplink) {
 # The ownership guard is still tested with no admin access. An unreadable
 # stopped journal is now archived, not a fake example of failed repair.
 $tests=$tests.Replace('stoppedForm=new MainForm(store,new FakeSession(),()=>new DependencyState{Admin=true','stoppedForm=new MainForm(store,new FakeSession(),()=>new DependencyState{Admin=false')
 $start='(?ms)                    bool uiDenied = false;?
.*?File.Delete\(sidecar\);(?=?
                    Wait\(form.DisconnectAsync\(\)\))'
 if([regex]::Matches($tests,$start).Count -ne 1){throw 'Windows repair test donor changed'}
 $tests=[regex]::Replace($tests,$start,@'
                    Wait(form.DisconnectAsync());
                    Assert(!fake.Active && !File.Exists(sidecar) && File.Exists(sidecar+".recovery.bak"),
                        "GUI native stopped-network repair archives an unusable journal and retires the startup block");
'@)
}
$derivedTests=Join-Path $out 'GuiTests-h2204-control-v2.cs'
[IO.File]::WriteAllText($derivedTests,$tests,[Text.UTF8Encoding]::new($false))
$source[2]=$derivedTests
$originalFields=[IO.File]::ReadAllText((Join-Path $root 'windows/gui/fields.json'),[Text.Encoding]::UTF8)
$labelOld='"IPv4 分流"'
$labelNew='"中国 IP 分流"'
$hintOld='"默认局域网与中国 IPv4 直连；DNS 劫持优先于分流"'
$hintNew='"按真实目的 IPv4 分流；开启中国域名分流时自动启用中国 IP 分流；中国域名使用直连 DNS 返回真实 IP；更改仅下次连接生效"'
foreach($old in @($labelOld,$hintOld)){
 if(([regex]::Matches($originalFields,[regex]::Escape($old))).Count -ne 1){
  throw 'PLAN029 original GUI route-mode field donor drift'
 }
}
$derivedFields=Join-Path $out 'gui-fields.json'
# The old donor's 44-name catalogue is not the current original-Go native V4
# product. Every exposed GUI key MUST exist in actual --check-config; keep
# original legacy keys for safe migration and give new ones explicit defaults.
$fields=ConvertFrom-Json -InputObject ($originalFields.Replace($labelOld,$labelNew).Replace($hintOld,$hintNew)) -AsHashtable
$add=[ordered]@{
 'startup-padding'=@('传输','启动随机填充','off / tls / flows；客户端加密提出，服务端逐会话同步；与旧版 TLS 填充不要同时启用','String','"off"')
 'fec.mode'=@('传输','原生 FEC2 模式','off / fixed / auto（auto 只支持 Normal）','String','"off"')
 'fec.profile'=@('传输','原生固定 FEC2 档位','固定档：light、mild、medium、balanced、high、strong、maximum','String','"strong"')
 'fec.auto_policy'=@('传输','原生自动 FEC2 策略','normal 或 aggressive；仅 Normal','String','"normal"')
 'fec.auto_start_profile'=@('传输','原生自动起始 FEC2','默认 strong；重连才生效','String','"strong"')
 'outer-repair'=@('传输','外层重传','on / off；不改 FEC 与 Health','String','"on"')
 'dns.direct'=@('网络','物理网卡 DNS','一个 IPv4；只用于服务器启动和所选直连域名，隧道 DNS 不向它回退','String','"223.5.5.5"')
 'dns.tunnel'=@('网络','隧道 DNS','一个 IPv4；受管普通 TCP/UDP 53 经隧道，不包含自带加密 DNS','String','"1.1.1.1"')
 'direct-flow-hard'=@('网络','直连流数上限','直连独立保护阈值；默认 16384','Int','16384')
 'split-enable'=@('网络','真实 IP 分流开关','关闭时业务走隧道；DNS 与启动填充仍按原配置；不使用 FakeIP','Bool','false')
 'cn-domain-direct'=@('网络','中国域名分流','开启自动启用中国 IPv4 分流；中国域名用直连 DNS 返回真实地址，境外 IP 经隧道','Bool','false')
 'cn-domain-system-dns'=@('DNS','分流域名用系统 DNS','仅用于匹配的域名；读取连接前网卡的普通 IPv4 DNS','Bool','false')
 'cn-rules-file'=@('网络','CN 域名规则路径','留空使用内置；可导入或手动更新，重连生效','String','""')
 'reconnect-max-attempts'=@('生命周期','自动重连次数上限','0 不限次数；正整数为首次失败后的最多额外尝试；真实连通后重新计数，下次连接生效','Int','0')
 'health.keepalive_seconds'=@('生命周期','原生 Health 心跳秒','默认 15，受保护的原生 Rust 计时','Uint','15')
 'health.dead_after_seconds'=@('生命周期','原生 Health 失活秒','默认 90；不得小于三倍心跳','Uint','90')
 'health.idle_dormant_seconds'=@('生命周期','原生 Health 闲置秒','默认 0 禁用；原生业务闲置','Uint','0')
 'tls-ca-pem'=@('服务器','TLS 服务端证书/CA','启用验证时可选本地 PEM 绝对路径；未配置时使用系统可信根','String','""')
  'tls-verify-server'=@('服务器','验证服务器证书','默认不校验（不安全；兼容旧版）；勾选后校验证书信任链、域名和有效期','Bool','false')
}
foreach($key in $add.Keys){
  if($fields.Contains($key) -and @($fields[$key]).Count -ne 3){throw "H2204 current GUI field metadata malformed: $key"}
  $fields[$key]=@($add[$key][0],$add[$key][1],$add[$key][2])
}
$labels=Get-Content -LiteralPath (Join-Path $view 'copy.json') -Raw -Encoding UTF8 | ConvertFrom-Json -AsHashtable
foreach($key in $labels.Keys){
    if(!$fields.Contains($key)){throw "Unknown field copy key: $key"}
    $fields[$key]=@($labels[$key][0],$labels[$key][1],$labels[$key][2])
}
$fieldsJson=ConvertTo-Json -InputObject $fields -Depth 6
[IO.File]::WriteAllText($derivedFields,$fieldsJson,[Text.UTF8Encoding]::new($false))
$srcHash=(Get-FileHash $derivedMain -Algorithm SHA256).Hash.ToLowerInvariant()
$fieldsHash=(Get-FileHash $derivedFields -Algorithm SHA256).Hash.ToLowerInvariant()
[ordered]@{schema_version=1;source_sha=$SourceSHA;mode='H3114_DPI_AND_NETWORK_EDITOR';
  derived_mainform_sha256=$srcHash;derived_fields_sha256=$fieldsHash;
  original_go_donor_mutated=$false;os_applied='NOT_RUN'}|
  ConvertTo-Json|Set-Content -Encoding UTF8 (Join-Path $out 'gui-overlay-source.json')
$manifest=Join-Path $root 'windows/gui/app.manifest'
if(-not(Test-Path $manifest)){throw 'GUI app.manifest absent'}
$manifestText=[IO.File]::ReadAllText($manifest,[Text.Encoding]::UTF8)
$dpiFallback='<dpiAware xmlns="http://schemas.microsoft.com/SMI/2005/WindowsSettings">true/pm</dpiAware>'
if(([regex]::Matches($manifestText,[regex]::Escape($dpiFallback))).Count -ne 1){throw 'GUI Windows DPI manifest donor changed'}
$manifestText=$manifestText.Replace($dpiFallback,$dpiFallback+
  '<dpiAwareness xmlns="http://schemas.microsoft.com/SMI/2016/WindowsSettings">PerMonitorV2,PerMonitor</dpiAwareness>')
$manifest=Join-Path $out 'WBD-DPI.manifest'
[IO.File]::WriteAllText($manifest,$manifestText,[Text.UTF8Encoding]::new($false))
$icon=Join-Path $view 'wbd.ico'
& $csc /nologo /noconfig /nostdlib+ /langversion:latest /target:winexe /platform:x64 /optimize+ /deterministic+ /utf8output /codepage:65001 ('/out:'+(Join-Path $out 'WBD.exe')) ('/win32manifest:'+$manifest) ('/win32icon:'+$icon) @refs @source $gen
if($LASTEXITCODE -ne 0){throw "source-locked WinForms C# compilation failed exit=$LASTEXITCODE"}
Remove-Item -LiteralPath $gen
Remove-Item -LiteralPath $manifest
Copy-Item -LiteralPath (Join-Path $view 'winforms.config') -Destination (Join-Path $out 'WBD.exe.config')
# Exact derived field catalog has already been written with the immutable
# source fingerprint; do NOT copy donor fields back over the 029 hints.
if(-not(Test-Path $derivedFields)){throw 'PLAN029 derived GUI fields absent'}
$catalog=Get-Content -LiteralPath (Join-Path $root 'docs/PARAMETERS.json') -Raw | ConvertFrom-Json -AsHashtable
$cli=$catalog['targets']['client-windows']
# Real Go --check-config is authoritative; this catalogue extends only the
# independent WinForms UI to the currently installed native V4 flags.
$cli['dns4']['default_expression']='""'
$cli['mtu']['default_expression']='1460'
foreach($key in $add.Keys){
  if($cli.Contains($key) -and [string]$cli[$key]["type"] -ne [string]$add[$key][3]){throw "H2204 original catalogue key type drift: $key"}
  $cli[$key]=[ordered]@{
    type=$add[$key][3];default_expression=$add[$key][4];help=$add[$key][2];
    source='H2204 original-Go native V4 overlay';json=$true
  }
}
[IO.File]::WriteAllText((Join-Path $out 'PARAMETERS.json'),
  (ConvertTo-Json -InputObject $catalog -Depth 12),[Text.UTF8Encoding]::new($false))
[IO.File]::WriteAllText((Join-Path $out 'roslyn-path.txt'),$csc,[Text.UTF8Encoding]::new($false))
Write-Output "H1640_WIN_GUI_REAL_COMPILED_VS_DISCOVERED exact_source=$SourceSHA"
