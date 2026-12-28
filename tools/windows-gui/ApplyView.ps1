function Set-H3114WindowsView([string]$Text,[bool]$Uplink) {
    function Once([string]$Src,[string]$Old,[string]$New) {
        if(([regex]::Matches($Src,[regex]::Escape($Old))).Count -ne 1){throw "Windows view source anchor changed: $Old"}
        $Src.Replace($Old,$New)
    }
    $Text=$Text.Replace("`r`n","`n")
    if(!$Uplink){$Text=Once $Text 'public sealed class MainForm : Form' 'public sealed partial class MainForm : Form'}
    $Text=Once $Text 'ClientSize = new Size(1180, 830); MinimumSize = new Size(1040, 720);' 'Wbd.Presentation.UiDpi.Begin(this, typeof(MainForm), new Size(1080, 710));'
    $Text=Once $Text 'Icon = SystemIcons.Application; AutoScaleMode = AutoScaleMode.Dpi;' 'Wbd.Presentation.UiDpi.FitScreen(this, new Size(650, 410));'
    $Text=Once $Text 'Padding = new Padding(22, 16, 22, 14)' 'Padding = new Padding(15, 10, 15, 10)'
    $Text=Once $Text 'Controls.Add(root);' 'root.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100)); Controls.Add(root);'
    $Text=Once $Text 'root.RowStyles.Add(new RowStyle(SizeType.Absolute, 109))' 'root.RowStyles.Add(new RowStyle(SizeType.Absolute, 92))'
    $Text=Once $Text 'root.RowStyles.Add(new RowStyle(SizeType.Absolute, 144))' 'root.RowStyles.Add(new RowStyle(SizeType.Absolute, 100))'
    $Text=Once $Text 'ColumnCount = 2, RowCount = 3 };' 'ColumnCount = 2, RowCount = 3, AutoSize = false };'
    $Text=Once $Text 'header.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100)); header.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 420));' 'header.ColumnStyles.Add(new ColumnStyle(SizeType.Absolute, 166)); header.ColumnStyles.Add(new ColumnStyle(SizeType.Percent, 100));'
    $Text=Once $Text 'header.Controls.Add(new Label { Text = "WBD", Font = new Font(Font.FontFamily, 23F, FontStyle.Bold), AutoSize = true, ForeColor = Color.FromArgb(30, 41, 59) }, 0, 0);' 'var brand=new Label { Name="MainBrand", Text="WBD", Font=new Font(Font.FontFamily,20F,FontStyle.Bold), Dock=DockStyle.Fill, Margin=Padding.Empty, ForeColor=Color.FromArgb(30,41,59) }; header.Controls.Add(brand,0,0);'
    $Text=Once $Text 'header.Controls.Add(new Label { Text = "弱网连接 · 简单配置 · 文件夹即客户端", AutoSize = true, ForeColor = Color.FromArgb(100, 116, 139) }, 0, 1);' 'var subtitle=new Label { Name="MainTitle", Text="Windows 隧道客户端", Dock=DockStyle.Fill, Margin=Padding.Empty, ForeColor=Color.FromArgb(100,116,139) }; header.Controls.Add(subtitle,0,1);'
    $Text=Once $Text 'header.Controls.Add(state, 0, 2);' 'for(int row=0;row<3;row++)header.RowStyles.Add(new RowStyle(SizeType.Absolute)); state.Name="LiveConnectionState"; state.AutoSize=false; state.Dock=DockStyle.Fill; state.UseMnemonic=false; state.Margin=Padding.Empty; header.Controls.Add(state,0,2); header.SetColumnSpan(state,2);'
    $Text=Once $Text 'header.SetRowSpan(actions, 3);' 'header.SetRowSpan(actions, 2);'
    $Text=Once $Text 'root.Controls.Add(header, 0, 0);' 'root.Controls.Add(header,0,0); FitWorkspace(header,root,this);'
    $Text=Once $Text 'var actions = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.RightToLeft, Padding = new Padding(0, 13, 0, 0) };' 'var actions = new Panel { Dock=DockStyle.Fill, Margin=Padding.Empty };'
    $Text=Once $Text 'actions.Controls.Add(Button("校验配置", async () => await RunAsync(ValidateSelectedAsync)));' 'var mainCheck=Button("校验配置", async () => await RunAsync(ValidateSelectedAsync)); mainCheck.Name="MainCheckConfig"; actions.Controls.Add(mainCheck);'
    $Text=Once $Text 'ColumnStyle(SizeType.Absolute, 233)' 'ColumnStyle(SizeType.Absolute, 183)'
    $Text=Once $Text 'root.Controls.Add(body, 0, 1);' 'body.RowStyles.Add(new RowStyle(SizeType.Percent,100)); root.Controls.Add(body, 0, 1); FitWorkspace(body,root,this);'
    $Text=Once $Text 'left.RowStyles.Add(new RowStyle(SizeType.Absolute, 83)); left.RowStyles.Add(new RowStyle(SizeType.Absolute, 61));' 'left.RowStyles.Add(new RowStyle(SizeType.Absolute, 38)); left.RowStyles.Add(new RowStyle(SizeType.AutoSize));'
    $Text=Once $Text 'left.RowStyles.Add(new RowStyle(SizeType.Absolute, 37));' 'left.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100)); left.RowStyles.Add(new RowStyle(SizeType.Absolute,30));'
    $Text=Once $Text 'left.Controls.Add(new Label { Text = "服务器", Font = new Font(Font.FontFamily, 12F, FontStyle.Bold), AutoSize = true, Padding = new Padding(3, 6, 0, 0) }, 0, 0);' 'var sidebarTitle=new Label { Name="ServerListHeading", Text="服务器", Font=new Font(Font.FontFamily,12F,FontStyle.Bold), Dock=DockStyle.Fill, Margin=Padding.Empty, Padding=new Padding(3,2,0,0), UseMnemonic=false }; left.Controls.Add(sidebarTitle,0,0); BindServerHeading(left,sidebarTitle);'
    $Text=Once $Text 'left.Controls.Add(new Label { Text = "选择服务器后点击“连接 / 切换”。\n修改配置不会打断当前连接。", Dock = DockStyle.Fill, ForeColor = Color.DimGray }, 0, 3); body.Controls.Add(left, 0, 0);' 'body.Controls.Add(left, 0, 0);'
    $Text=Once $Text 'Padding = new Padding(12), Margin = new Padding(0, 0, 16, 8)' 'Padding = new Padding(9), Margin = new Padding(0, 0, 16, 8)'
    $Text=Once $Text 'var profileActions = new FlowLayoutPanel { Dock = DockStyle.Fill };' 'var profileActions = new Panel { Dock=DockStyle.Fill, Margin=Padding.Empty };'
    $Text=Once $Text 'left.Controls.Add(profileActions, 0, 2);' 'left.Controls.Add(profileActions, 0, 2); ArrangeProfileButtons(profileActions,left);'
    $Text=Once $Text 'ShowState("配置校验通过 · 尚未建立网络连接（FEC2 applied：未知）");' 'ShowState(session.Active ? "配置检查通过 · 当前连接不变" : "配置检查通过 · 未连接");'
    $Text=Once $Text 'Padding = new Point(16, 9)' 'Padding = new Point(9, 7), Multiline=true'
    $Text=Once $Text '"服务器", "传输", "网络", "生命周期", "诊断"' '"服务器", "传输", "网络", "DNS", "生命周期", "诊断"'
    $Text=Once $Text 'var fields = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 2, Padding = new Padding(0, 0, 16, 12) };' 'var fields = new TableLayoutPanel { Dock = DockStyle.Top, AutoSize = true, ColumnCount = 2, Padding = new Padding(0, 0, 4, 10) };'
    $Text=Once $Text 'ColumnStyle(SizeType.Absolute, 155)' 'ColumnStyle(SizeType.Absolute, 126)'
    $begin='                foreach (Field f in store.Fields.Where(f => f.Section == section && !PortableStore.IsNativeCarrierField(f.Key))) {'
    $uplinkExpr=if($Uplink){'BuildWindowsUplinkPanel()'}else{'null'}
    $Text=Once $Text $begin ("                if (section == `"网络`") BuildIpPage(fields,$uplinkExpr);`n"+'                else if (section == "DNS") BuildDnsPage(fields);'+"`n"+$begin.Replace('foreach','else foreach'))
    $mixed='(?ms)^                if \(section == "网络"\) \{.*?^ {16}\}\n(?=            \})'
    if([regex]::Matches($Text,$mixed).Count -ne 1){throw 'Windows network page donor changed'}
    $Text=[regex]::Replace($Text,$mixed,"                FitPage(fields,scroll);`n")
    $about='var details = new FlowLayoutPanel { Dock = DockStyle.Fill, FlowDirection = FlowDirection.TopDown, WrapContents = false, AutoScroll = true };'+
          "`n"+'            about.Controls.Add(details);'
    $Text=Once $Text $about @'
var aboutScroll = new Panel { Dock=DockStyle.Fill, AutoScroll=true };
            var details = new TableLayoutPanel { Dock=DockStyle.Top, AutoSize=true, ColumnCount=1 };
            details.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100));
            aboutScroll.Controls.Add(details);
            about.Controls.Add(aboutScroll);
'@
    $Text=Once $Text 'var driverBar = new FlowLayoutPanel { AutoSize = true };' 'var driverBar = new FlowLayoutPanel { AutoSize = true, Dock=DockStyle.Fill };'
    $Text=Once $Text 'activity.Dock = DockStyle.Fill;' 'FitPage(details,aboutScroll); activity.Dock = DockStyle.Fill;'
    $Text=Once $Text 'logPanel.Controls.Add(new Label { Text="运行信息", AutoSize=true, ForeColor=Color.FromArgb(100,116,139) },0,0); logPanel.Controls.Add(activity,0,1); root.Controls.Add(logPanel,0,2);' 'var logTitle=new Label { Name="LiveLogTitle", Text="运行信息", Dock=DockStyle.Fill, Margin=Padding.Empty, ForeColor=Color.FromArgb(100,116,139) }; activity.Name="LiveActivity"; activity.WordWrap=true; activity.ScrollBars=RichTextBoxScrollBars.Vertical; logPanel.ColumnStyles.Add(new ColumnStyle(SizeType.Percent,100)); logPanel.Controls.Add(logTitle,0,0); logPanel.Controls.Add(activity,0,1); root.Controls.Add(logPanel,0,2); FitWorkspace(logPanel,root,this); FitWorkspace(logTitle,logPanel,this); FitWorkspace(activity,logPanel,this); ArrangeMainActions(actions,header,root,brand,subtitle,logPanel,logTitle);'
    $Text=Once $Text 'if (!ClientSession.HasNetworkResidue(store)) { Enqueue("没有残留网络状态。"); return; }' ''
    $Text=Once $Text 'string stderr = await error; await output;' 'string stderr = await error; string recoveryOutput=await output; if(recoveryOutput.Contains("WBD_WINDOWS_RECOVERY_RETIRED_STATE")) Enqueue("已备份不能核实的旧记录；未改动不明路由或规则。");'
    $Text=Once $Text 'Height = 34, MinimumSize = new Size(68, 32)' 'Height = 31, MinimumSize = new Size(50, 29)'
    $Text=Once $Text 'new Padding(9, 3, 9, 3)' 'new Padding(7, 3, 7, 3)'
    $Text=Once $Text 'c.MinimumSize = new Size(120, 28);' 'c.MinimumSize = new Size(0, 27);'
    $Text=Once $Text 'Margin = new Padding(155, 4, 6, 13)' 'Margin = new Padding(0, 3, 6, 9)'
    $Text=Once $Text 'table.Controls.Add(c, 1, row); AddWide(table, help);' 'table.Controls.Add(c, 1, row); table.Controls.Add(help,1,table.RowCount++);'
    $Text=Once $Text 'RefreshProfiles(); RefreshDependencies(); Enqueue(' 'WireNetworkEditors(); RefreshProfiles(); RefreshDependencies(); Enqueue('
    $Text=Once $Text ('            UpdateNativeFecFields();'+"`n"+'        }'+"`n"+'        public void SetEditor') ('            UpdateNativeFecFields(); RefreshNetworkEditors();'+"`n"+'        }'+"`n"+'        public void SetEditor')
    $overwrite='            PortableStore.NormalizeRealIPSplit(editing.Values);'+"`n"+'            SetEditor("split-enable", editing.Values["split-enable"]);'+"`n"+'            SetEditor("route-mode", editing.Values["route-mode"]);'
    $Text=Once $Text $overwrite '            // Domain DNS overrides IP policy in Effective(), not in the saved profile.'
    $Text=Once $Text 'servers.DrawMode = DrawMode.OwnerDrawFixed;' 'servers.DrawMode = DrawMode.OwnerDrawVariable;'
    $Text=Once $Text 'left.Controls.Add(servers, 0, 1);' 'var serverViewport=new Panel { Name="ServerViewport", Dock=DockStyle.Fill, AutoScroll=true, Margin=new Padding(0,4,0,0) }; servers.Dock=DockStyle.None; servers.Location=Point.Empty; servers.Margin=Padding.Empty; serverViewport.Controls.Add(servers); left.Controls.Add(serverViewport,0,1); FitWorkspace(serverViewport,left,this); BindServerRowHeight(serverViewport);'
    $Text=Once $Text 'if (e.Index < 0) return; e.DrawBackground(); var p = (Profile)servers.Items[e.Index];' 'DrawWrappedServer(e);'
    $Text=Once $Text '            string text = (p.Id == connectedId ? "●  " : "   ") + p.Name;' ''
    $Text=Once $Text '            TextRenderer.DrawText(e.Graphics, text, Font, e.Bounds, e.ForeColor, TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis); e.DrawFocusRectangle();' ''
    $Text=Once $Text 'store.Book.SelectedId = editing.Id; updating = false; LoadEditor();' 'store.Book.SelectedId = editing.Id; updating = false; SizeServerRows(); LoadEditor();'
    $Text=Once $Text 'editing.Name = name.Text.Trim();' 'if(editing.Name!=name.Text.Trim()){editing.Name=name.Text.Trim();SizeServerRows();}'
    $copy=[ordered]@{
      'WBD · 便携客户端' = 'WBD 客户端'
      '弱网连接 · 简单配置 · 文件夹即客户端' = 'Windows 隧道客户端'
      '选择服务器后点击“连接 / 切换”。\n修改配置不会打断当前连接。' = '重连后生效。'
      '方便识别，例如 香港 · 主用；不影响协议。' = '例如：香港 · 主用。'
      '质量状态每 2 秒轻量刷新；无可信新样本显示“未知”，不把缺数据当成零丢包。FEC 上行显示本端原生应用档位，下行仅显示已协商档位或未知；协商不代表实时收包实测。' = '上行是实际档位；下行是协商档位。'
      '纠错仅使用原生 V4：默认关闭；固定档是源数据比例 r/k（按实际块大小向上取整且受上限约束），不是总带宽占比或丢包恢复保证。Normal 可选自动；Game2/4 仅关闭或固定。旧载体参数由程序内部推导。' = 'Normal 支持自动纠错；Game 只支持固定或关闭。'
      'Game2/4 不支持自动 FEC，请明确改为关闭或固定，保存后校验会拒绝该组合。' = 'Game 不支持自动纠错，请选固定或关闭。'
      '固定档只控制 Rust FEC2 的 r/k 冗余比例，档位需要认证后实际应用；不代表必能恢复相同比例的丢包。' = '固定档决定额外发送多少纠错数据。'
      '自动策略与起步档仅 Normal 有效；已保存/本地校验不等于已应用，真实发送档以会话回执为准。' = '自动模式会根据线路调整档位。'
      'FEC 关闭（默认）。不会发送 FEC 冗余；外层机会重传不负责业务可靠性。' = '纠错已关闭。'
      '应用文件全部在此文件夹\n配置 data/ · 日志 logs/ · 临时文件 data/tmp/\n不写 AppData，不添加开机启动，不安装应用服务。' = '配置在 data，日志在 logs。'
      '驱动是例外\nWinXDP 1.4：随包提供微软原版驱动；首次使用点击本页安装，随后重新检测。无需另行下载抓包驱动。\n本包附带原版 Wintun DLL；首次创建网卡会注册 Windows 驱动。\n系统驱动库 / 网卡 / 路由 / DNS 的修改，不等于应用便携文件。' = 'WinXDP 需安装随包驱动；WinDivert 兼容模式连接时按需加载。两者都使用 Wintun。'
      '新系统：安装 WinXDP 与 Wintun → 重新检测 → 填入服务端信息 → 校验 → 连接。\n使用管理员权限运行本程序。\n切换服务器会等待旧客户端完成 owned-only 清理；不会强杀抢接。\n若异常关机留下路由，可断开后点击“恢复残留网络状态”。' = '意外退出后网络没恢复？断开再点「恢复残留网络状态」。'
      '\n依赖 Windows 10/11 x64 自带的 .NET Framework 4.8。\n实际物理网卡与驱动收口仍需最终物理验收。' = '\nWindows 10/11 x64 · .NET Framework 4.8'
      '原生系统预检（只读）' = '检查驱动与权限'
      '只读检查网络状态' = '查看网络记录'
      '欢迎使用 WBD。请先填写服务器信息并校验配置。' = '先填写服务器，再点「校验配置」。'
      '检测到上次运行残留网络状态，下次连接会先尝试恢复，也可手动恢复。' = '发现上次的网络记录。下次连接前会尝试恢复。'
      '即将用随包的官方签名 Wintun 0.14.1 创建临时 WBD-Setup 网卡，以便注册驱动。' = '用随包的 Wintun 注册驱动？'
      '操作后仅撤销这张临时网卡，不使用或删除现有网卡，不更改 DNS 和路由。\n' = '\n临时网卡会在安装后删除。'
      '正常业务的 WBD 网卡仍只在你点击“连接”后由原生客户端创建。' = ''
      '安装随包微软 WinXDP 1.4 驱动；安装后重新检测原生 API。' = '安装随包的微软 WinXDP 驱动？'
      '导出的配置包含密码和路由密钥，请妥善保管。\n配置将写入本程序 data/exports/，可自行复制。' = '导出到 data/exports？文件包含密码和密钥。'
      '已导入服务器配置，文件路径已转换为便携目录内路径。' = '服务器已导入。'
      '请完整解压到可写的本地文件夹；不要直接在压缩包里运行。' = '先完整解压，再运行 WBD.exe。'
    }
    foreach($old in $copy.Keys){$Text=$Text.Replace([string]$old,[string]$copy[$old])}
    $Text
}
