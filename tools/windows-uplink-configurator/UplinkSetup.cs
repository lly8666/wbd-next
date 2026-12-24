using System;
using System.Collections;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Management.Automation;
using System.Reflection;
using System.Text;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Forms;

internal static class UplinkProgram
{
    internal static readonly JavaScriptSerializer Json = new JavaScriptSerializer();
    internal static readonly string Base = AppDomain.CurrentDomain.BaseDirectory;
    static string ReadResource(string key)
    {
        using (var input = Assembly.GetExecutingAssembly().GetManifestResourceStream(key))
        using (var reader = new StreamReader(input, Encoding.UTF8)) return reader.ReadToEnd();
    }

    internal static Dictionary<string,object> Call(string operation, string id, string peer, bool prefer, bool local, bool confirmed)
    {
        using (var ps = PowerShell.Create())
        {
            string backend=ReadResource("Wbd.Uplink.Backend");
#if WBD_CLIENT_UPLINK
            // Current transactions take priority; an older standalone WBD
            // transaction can be explicitly finished in its own namespace.
            backend+="\r\n$script:WbdLegacyUpKey = $script:WbdUpKey\r\n$script:WbdUpKey = 'HKLM:\\SOFTWARE\\WBD-Windows-Client-Uplink'\r\n";
#endif
            ps.AddScript(backend, false).Invoke();
            if (ps.Streams.Error.Count != 0) throw new InvalidOperationException(ps.Streams.Error[0].ToString());
            ps.Commands.Clear();
            ps.Streams.ClearStreams();
            ps.AddCommand("Invoke-WbdUplink").AddParameter("Operation",operation).AddParameter("AdapterId",id)
              .AddParameter("Peer",peer).AddParameter("Prefer",prefer).AddParameter("Local",local)
              .AddParameter("Confirmed",confirmed);
            var output=ps.Invoke();
            // The backend owns the operation and returns its final receipt,
            // including caught errors. HadErrors can be true even with an
            // empty error stream after a normal optional/caught lookup.
            if (output.Count!=1)
                throw new InvalidOperationException(ps.Streams.Error.Count!=0
                    ? ps.Streams.Error[0].ToString() : "未取得唯一的配置回执。");
            var receipt=Json.Deserialize<Dictionary<string,object>>(output[0].ToString());
            if (!(Get(receipt,"Ok") is bool) || !(Get(receipt,"State") is bool)
                || !(Get(receipt,"Message") is string))
                throw new InvalidOperationException("配置回执格式不正确。");
            return receipt;
        }
    }

    internal static object Get(Dictionary<string,object> data,string key)
    {
        object value; return data!=null && data.TryGetValue(key,out value) ? value : null;
    }
    internal static string S(Dictionary<string,object> data,string key) { return Convert.ToString(Get(data,key),CultureInfo.InvariantCulture) ?? ""; }
    internal static bool B(Dictionary<string,object> data,string key) { return Get(data,key) is bool && (bool)Get(data,key); }
    internal static IEnumerable<Dictionary<string,object>> Rows(object item)
    {
        var list=item as IEnumerable;
        if(list==null) yield break;
        foreach(var value in list) { var d=value as Dictionary<string,object>; if(d!=null)yield return d; }
    }

    internal static string Probe(int index)
    {
        string exe=Path.Combine(Base,"WBD-XDP-Bind.exe");
        if(index <= 0 || !File.Exists(exe))return "未运行 WinXDP 绑定探针。";
        try
        {
            using(var witness=new FileStream(exe,FileMode.Open,FileAccess.Read,FileShare.Read))
            using(var hash=System.Security.Cryptography.SHA256.Create())
            {
                string digest=BitConverter.ToString(hash.ComputeHash(witness)).Replace("-","").ToLowerInvariant();
                if(!String.Equals(digest,ReadResource("Wbd.Uplink.ProbeSha").Trim(),StringComparison.Ordinal))
                    return "WinXDP 探针与本包记录不符，未运行。请重新解压原包。";
                var start=new ProcessStartInfo(exe,index.ToString(CultureInfo.InvariantCulture));
            start.WorkingDirectory=Base;start.UseShellExecute=false;start.CreateNoWindow=true;
            start.RedirectStandardOutput=true;start.RedirectStandardError=true;
            using(var p=Process.Start(start))
            {
                var output=p.StandardOutput.ReadToEndAsync();
                var error=p.StandardError.ReadToEndAsync();
                if(!p.WaitForExit(8000)) { p.Kill(); return "WinXDP 绑定探针超时；未认定可用。"; }
                Task.WaitAll(output,error);
                string receipt=output.Result.Trim();
                if(p.ExitCode==0 && receipt=="GENERIC_BOUND_RX_TX IFINDEX="+index+" QUEUE=0")
                    return "WinXDP Generic queue 0：RX/TX 绑定并激活通过；未发送或拦截数据包。";
                var detail=(receipt+" "+error.Result).Trim();
                if(detail.Length>240)detail=detail.Substring(0,240);
                return "WinXDP 未通过绑定（请确认已安装 WBD 自带的官方驱动）："+detail;
            }
            }
        }
        catch(Exception ex){return "WinXDP 探针未运行："+ex.Message;}
    }

    internal static string HcnSummary()
    {
        // An optional local HNS service may hang. Query in a disposable
        // copy of this same packaged entry point, not the UI process.
        const string scope="\r\nHCN 只读结果不能证明家庭版能创建或使用共享给宿主的外部交换机。";
        try
        {
            var start=new ProcessStartInfo(Application.ExecutablePath,"--hcn-check");
            start.UseShellExecute=false;start.CreateNoWindow=true;start.RedirectStandardOutput=true;
            using(var child=Process.Start(start))
            {
                var stdout=child.StandardOutput.ReadToEndAsync();
                if(!child.WaitForExit(5000)) {try {child.Kill();} catch(InvalidOperationException) {}
                    return "HCN 状态读取超时；没有改动。"+scope;}
                if(child.ExitCode!=0 || !stdout.Wait(1000))return "未读到 HCN 回执。"+scope;
                var d=Json.Deserialize<Dictionary<string,object>>(stdout.Result);
                if(S(d,"hcn")!="Read" || B(d,"configuration_changed"))
                    return "HCN 当前不可读 "+S(d,"hresult")+"；没有改动。"+scope;
                return "HCN 读到 "+S(d,"count")+" 个网络：内部/NAT "+S(d,"internal_or_nat")+
                    "，容器二层 "+S(d,"container_l2_only")+"，其它 "+S(d,"other")+"，未分类 "+S(d,"unread")+"。"+scope;
            }
        }
        catch(Exception){return "HCN 当前不可读；没有改动。"+scope;}
    }

    [STAThread]
    static int Main(string[] args)
    {
        Application.EnableVisualStyles();
        Application.SetCompatibleTextRenderingDefault(false);
        if(args.Length==1 && args[0]=="--hcn-check")
        {
            using(var output=new StreamWriter(Console.OpenStandardOutput(),new UTF8Encoding(false)))
                output.WriteLine(new JavaScriptSerializer().Serialize(HcnRead.Run()));
            return 0;
        }
        if(args.Length==1 && args[0]=="--self-test")
        {
            try
            {
                var preview=Call("List","","",false,false,false);
                if(!B(preview,"Ok"))throw new InvalidOperationException(S(preview,"Message"));
                using(var form=new UplinkForm())
                {
                    foreach(string name in new[]{"PhysicalAdapters","PeerIPAddress","PreferDefaultRoute","ApplyUplink","UndoUplink","StatusUplink"})
                        if(form.Controls.Find(name,true).Length!=1) throw new InvalidOperationException(name);
                    if(!form.AskForPreferenceIsInitiallyOff)throw new InvalidOperationException("preference default");
                    if(!form.IdleInspectionIsAvailable || !HcnRead.SelfTest())
                        throw new InvalidOperationException("read-only HCN capability or classifier");
                }
                using (var output=new StreamWriter(Console.OpenStandardOutput(),new UTF8Encoding(false)))
                    output.WriteLine("{\"result\":\"PASS\",\"winforms_controls\":6,\"windows_adapter_inventory\":\"PASS\",\"hcn_classifier\":\"PASS\",\"configuration_changed\":false}");
                return 0;
            }
            catch(Exception e){using (var output=new StreamWriter(Console.OpenStandardOutput(),new UTF8Encoding(false)))
                output.WriteLine(Json.Serialize(new{result="FAIL",error=e.Message}));return 1;}
        }
        if(args.Length==1 && args[0]=="--choose-for-wbd")
        {
            using(var chooser=new UplinkForm(true))
            {
                Application.Run(chooser);
                using(var output=new StreamWriter(Console.OpenStandardOutput(),new UTF8Encoding(false)))
                    output.WriteLine(Json.Serialize(new{
                        Guid=chooser.SelectedGuid, Alias=chooser.SelectedAlias, Removed=chooser.RemovedVnics.ToArray()
                    }));
            }
            return 0;
        }
        if(args.Length!=0)return 2;
        Application.Run(new UplinkForm());
        return 0;
    }
}

internal sealed class UplinkForm : Form
{
    sealed class Adapter
    {
        public string Id, Name, Description, Status;
        public override string ToString(){return Name+"  |  "+Description+(Status=="Up"?"":"（未连接）");}
    }

    readonly ComboBox nic=new ComboBox();
    readonly TextBox peer=new TextBox(), report=new TextBox();
    readonly CheckBox prefer=new CheckBox();
    readonly Button refresh = new Button(), apply = new Button(), check = new Button(), undo = new Button();
    readonly Button use = new Button(), existing = new Button();
    readonly bool pickForWbd;
    string readyGuid="", readyAlias="";
    internal string SelectedGuid="", SelectedAlias="";
    internal readonly List<string> RemovedVnics=new List<string>();
    bool busy, hasState, closingApproved;
    internal bool AskForPreferenceIsInitiallyOff { get { return !prefer.Checked; } }
    internal bool IdleInspectionIsAvailable { get { return check.Enabled; } }

    internal UplinkForm(bool pickForWbd=false)
    {
        this.pickForWbd=pickForWbd;
        Text=pickForWbd?"WBD · 虚拟交换机出口":"WBD 上游网卡配置";
        Font=new Font("Microsoft YaHei UI",9);
        Wbd.Presentation.UiDpi.Begin(this,typeof(UplinkForm),new Size(724,460));
        Wbd.Presentation.UiDpi.FitScreen(this,new Size(450,340));
        StartPosition=FormStartPosition.CenterScreen;
        var grid=new TableLayoutPanel{Dock=DockStyle.Fill,Padding=new Padding(17,13,17,16),ColumnCount=1,RowCount=8};
        for(int i=0;i<7;i++)grid.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        grid.RowStyles.Add(new RowStyle(SizeType.Percent,100));
        grid.Controls.Add(new Label{AutoSize=true,Text=pickForWbd?
            "选用已有交换机，或用联网网卡新建。":
            "选一张联网的物理网卡。",Padding=new Padding(0,0,0,8)},0,0);
        grid.Controls.Add(new Label{AutoSize=true,Text="上游网卡"},0,1);
        nic.Name="PhysicalAdapters";nic.DropDownStyle=ComboBoxStyle.DropDownList;nic.Width=600;nic.Dock=DockStyle.Fill;
        grid.Controls.Add(nic,0,2);
        grid.Controls.Add(new Label{AutoSize=true,Text="服务器 IP（可选，留空检查默认出口）",
            Padding=new Padding(0,5,0,1)},0,3);
        peer.Name="PeerIPAddress";peer.MaxLength=64;peer.Dock=DockStyle.Fill;
        grid.Controls.Add(peer,0,4);
        prefer.Name="PreferDefaultRoute";prefer.AutoSize=true;
        prefer.Text="设为 Windows 默认出口（影响其他程序）";
        if(!pickForWbd)grid.Controls.Add(prefer,0,5);
        else grid.Controls.Add(new Label{AutoSize=true,Text="出口只用于 WBD。"},0,5);
        var buttons=new FlowLayoutPanel{Dock=DockStyle.Fill,AutoSize=true,WrapContents=true,Margin=new Padding(0,5,0,9)};
        Setup(refresh,"RefreshUplink","刷新网卡");Setup(apply,"ApplyUplink","配置所选网卡");
        Setup(check,"StatusUplink","检查配置／兼容性");Setup(undo,"UndoUplink","撤销工具改动");
        buttons.Controls.AddRange(new Control[]{refresh,apply,check,undo});
        if(pickForWbd) {
            Setup(existing,"ChooseExistingUplink","选用已有外部交换机");Setup(use,"UseCurrentUplink","选用当前出口");
            buttons.Controls.AddRange(new Control[]{existing,use});
        }
        grid.Controls.Add(buttons,0,6);
        report.Dock=DockStyle.Fill;report.Multiline=true;report.ReadOnly=true;report.ScrollBars=ScrollBars.Vertical;
        report.AccessibleName="检查和配置结果";grid.Controls.Add(report,0,7);Controls.Add(grid);
        nic.SelectedIndexChanged+=(s,e)=>{readyGuid=""; readyAlias=""; UpdateButtons();};
        refresh.Click+=async(s,e)=>await Invoke("List",false);
        apply.Click+=async(s,e)=>await Invoke("Apply",true);
        check.Click+=async(s,e)=>await Invoke(hasState?"Check":"Compatibility",false);
        undo.Click+=async(s,e)=>await Invoke("Undo",true);
        existing.Click+=async(s,e)=>await PickExisting();
        use.Click+=(s,e)=>SaveChoice(readyGuid,readyAlias);
        Shown+=async(s,e)=>await Invoke("List",false);
        FormClosing+=RequestClose;
        UpdateButtons();
    }

    void Setup(Button b,string name,string text)
    {
        b.Name=name;b.Text=text;b.AutoSize=true;b.Padding=new Padding(10,2,10,2);
    }

    void UpdateButtons()
    {
        bool local=!SystemInformation.TerminalServerSession && Process.GetCurrentProcess().SessionId>0;
        refresh.Enabled=!busy;nic.Enabled=!busy;peer.Enabled=!busy;prefer.Enabled=!busy;
        apply.Enabled=!busy&&local&&nic.SelectedItem!=null;
        check.Enabled=!busy;undo.Enabled=!busy&&local&&(hasState||nic.SelectedItem!=null);undo.Text="注销／恢复网卡";
        use.Enabled=!busy&&readyGuid.Length!=0; existing.Enabled=!busy;
    }

    void CloseApproved()
    {
        closingApproved=true;
        BeginInvoke(new Action(Close));
    }

    async void RequestClose(object sender,FormClosingEventArgs e)
    {
        if(closingApproved || e.CloseReason!=CloseReason.UserClosing)return;
        if(busy){e.Cancel=true;report.AppendText("\r\n请等当前检查或配置完成。");return;}
        bool local=!SystemInformation.TerminalServerSession&&Process.GetCurrentProcess().SessionId>0;
        if(pickForWbd || !hasState || !local)return;
        e.Cancel=true;
        var decision=MessageBox.Show(this,
            "先撤销再退出？撤销可能短暂断网，请先断开 WBD。"+
            "\r\n选「否」会保留当前配置。",
            "退出上游配置工具",MessageBoxButtons.YesNoCancel,MessageBoxIcon.Question,MessageBoxDefaultButton.Button2);
        if(decision==DialogResult.No)CloseApproved();
        else if(decision==DialogResult.Yes)await Invoke("Undo",true,true);
    }

    void SaveChoice(string value,string alias)
    {
        Guid id;
        if(!Guid.TryParse(value,out id)||id==Guid.Empty||String.IsNullOrWhiteSpace(alias))return;
        SelectedGuid=id.ToString("D");SelectedAlias=alias;CloseApproved();
    }

    internal static Form BuildPicker(string caption,IEnumerable<string> labels,Font font)
    {
        var dialog=new Form{Text=caption,StartPosition=FormStartPosition.CenterParent,
            FormBorderStyle=FormBorderStyle.FixedDialog,MinimizeBox=false,MaximizeBox=false,
            ShowInTaskbar=false,Font=font};
        Wbd.Presentation.UiDpi.Begin(dialog,typeof(UplinkForm),new Size(465,104));
        Wbd.Presentation.UiDpi.FitScreen(dialog,new Size(300,145));
        var grid=new TableLayoutPanel{Dock=DockStyle.Fill,ColumnCount=1,RowCount=2,Padding=new Padding(12)};
        grid.RowStyles.Add(new RowStyle(SizeType.Percent,100));
        grid.RowStyles.Add(new RowStyle(SizeType.AutoSize));
        var list=new ComboBox{Name="UplinkChoices",DropDownStyle=ComboBoxStyle.DropDownList,Dock=DockStyle.Top};
        list.Items.AddRange(labels.Cast<object>().ToArray());
        var go=new Button{Name="ConfirmUplinkChoice",Text="确认选择",AutoSize=true,Enabled=false,DialogResult=DialogResult.OK};
        var cancel=new Button{Name="CancelUplinkChoice",Text="取消",AutoSize=true,DialogResult=DialogResult.Cancel};
        var actions=new FlowLayoutPanel{AutoSize=true,Dock=DockStyle.Fill,FlowDirection=FlowDirection.RightToLeft};
        actions.Controls.Add(cancel);actions.Controls.Add(go);
        list.SelectedIndexChanged+=(sender,e)=>go.Enabled=list.SelectedIndex>=0;
        grid.Controls.Add(list,0,0);grid.Controls.Add(actions,0,1);dialog.Controls.Add(grid);
        dialog.AcceptButton=go;dialog.CancelButton=cancel;
        return dialog;
    }

    Dictionary<string,object> ChooseRow(string caption,IEnumerable<Dictionary<string,object>> rows,Func<Dictionary<string,object>,string> label)
    {
        var items=rows.ToList();
        if(items.Count==0)return null;
        using(var dialog=BuildPicker(caption,items.Select(label),Font))
        {
            var list=(ComboBox)dialog.Controls.Find("UplinkChoices",true).Single();
            return dialog.ShowDialog(this)==DialogResult.OK&&list.SelectedIndex>=0?items[list.SelectedIndex]:null;
        }
    }

    async Task PickExisting()
    {
        if(busy)return;
        busy=true;UpdateButtons();
        try{
            var d=await Task.Run(()=>UplinkProgram.Call("ListExternal","","",false,false,false));
            report.Text=UplinkProgram.S(d,"Message");
            if(!UplinkProgram.B(d,"Ok"))return;
            var result=ChooseRow("选用已有外部交换机",UplinkProgram.Rows(UplinkProgram.Get(d,"External")),
                x=>UplinkProgram.S(x,"Name")+"  |  "+UplinkProgram.S(x,"Alias"));
            if(result!=null)SaveChoice(UplinkProgram.S(result,"Guid"),UplinkProgram.S(result,"Alias"));
        }catch(Exception e){report.Text=e.Message;}
        finally{busy=false;UpdateButtons();}
    }

    void NoteRemoval(Dictionary<string,object> result)
    {
        string id=UplinkProgram.S(result,"RemovedVnic");
        if(id.Length!=0&&!RemovedVnics.Contains(id,StringComparer.OrdinalIgnoreCase))RemovedVnics.Add(id);
        var ids=UplinkProgram.Get(result,"RemovedVnics") as IEnumerable;
        if(ids!=null)foreach(var item in ids){
            string removed=Convert.ToString(item,CultureInfo.InvariantCulture);
            if(!String.IsNullOrEmpty(removed)&&!RemovedVnics.Contains(removed,StringComparer.OrdinalIgnoreCase))RemovedVnics.Add(removed);
        }
        readyGuid="";readyAlias="";
    }

    async Task Invoke(string operation,bool change,bool undoOnExit=false)
    {
        if(busy)return;
        bool local=!SystemInformation.TerminalServerSession&&Process.GetCurrentProcess().SessionId>0;
        var a=nic.SelectedItem as Adapter;
        string id=a==null?"":a.Id, remote=operation=="List"||operation=="Undo"||operation=="Compatibility"?"":peer.Text.Trim();
        bool want=!pickForWbd&&prefer.Checked;
        if(change&&!local){report.Text="远程桌面或非交互会话只能检查。请在电脑旁操作。";return;}
        if(operation=="List"||operation=="Check"||operation=="Apply"){readyGuid=""; readyAlias="";}
        busy=true;UpdateButtons();
        try
        {
            if(operation=="Compatibility" || operation=="Apply")
            {
                report.Text="正在检查 Windows 的 Hyper-V 组件和交换机服务…";
                var plan=await Task.Run(()=>UplinkProgram.Call("InspectHyperV",id,remote,false,local,false));
                string stage=UplinkProgram.S(plan,"HyperVState");
                if(operation=="Compatibility" || !UplinkProgram.B(plan,"Ok") || (stage!="Ready" && stage!="CanInstall"))
                {
                    report.Text=UplinkProgram.S(plan,"Message");
                    report.AppendText("\r\n"+await Task.Run(()=>UplinkProgram.HcnSummary()));
                    return;
                }
                if(stage=="CanInstall")
                {
                    var features=UplinkProgram.Get(plan,"Features") as IEnumerable;
                    var names=new List<string>();
                    if(features!=null)
                        foreach(var item in features)
                        {
                            string f=Convert.ToString(item,CultureInfo.InvariantCulture);
                            if(f=="Microsoft-Hyper-V-Hypervisor")names.Add("虚拟化平台");
                            if(f=="Microsoft-Hyper-V-Services")names.Add("Hyper-V 服务");
                            if(f=="Microsoft-Hyper-V-Management-PowerShell")names.Add("PowerShell 管理组件");
                        }
                    if(names.Count==0){report.Text="未取得所需组件清单，未修改 Windows。";return;}
                    string offer="Windows 需要启用："+String.Join("、",names)+
                        "。只启用虚拟化平台、Hyper-V 服务、PowerShell 管理组件中的缺项及必要依赖。"+        "\r\n不装 Hyper-V 管理器、虚拟机或 WinXDP 驱动。"+
                        "\r\n\r\nWindows 可能需要重启；工具不会自动重启。启用 Hyper-V 可能影响其它虚拟化软件。"+
                        "\r\n请确认 WBD 已断开，是否现在启用？";
                    if(MessageBox.Show(this,offer,"启用最小 Hyper-V 环境",MessageBoxButtons.YesNo,
                        MessageBoxIcon.Warning,MessageBoxDefaultButton.Button2)!=DialogResult.Yes)
                    {report.Text="未启用 Hyper-V，未修改网卡。";return;}
                    report.Text="正在由 Windows 启用缺少的组件，可能需要几分钟。请不要退出。";
                    var installed=await Task.Run(()=>UplinkProgram.Call("InstallHyperV",id,remote,false,local,true));
                    report.Text=UplinkProgram.S(installed,"Message");
                    if(!UplinkProgram.B(installed,"Ok") || UplinkProgram.S(installed,"HyperVState")!="Ready")return;
                }
            }
            if(change && !undoOnExit)
            {
                string text=(operation=="Undo"?
                    "注销 WBD 已记录的交换机，或所选网卡上带 WBD 标记的交换机？只借用的其它交换机和 Hyper-V 组件会保留。":
                    "准备配置 "+(a==null?"":a.Name)+"。如需切换，会先撤销上一条 WBD 配置；可能短暂断网。")
                    +"\r\n\r\n请确认你在这台电脑旁，且 WBD 已断开。";
                if(operation=="Apply"&&want)text+="\r\n其他程序的默认出口也可能切换。";
                if(MessageBox.Show(this,text,"确认网络设置",MessageBoxButtons.YesNo,
                    MessageBoxIcon.Warning,MessageBoxDefaultButton.Button2)!=DialogResult.Yes)
                {report.AppendText("\r\n没有改动网卡。");return;}
            }
            report.Text=operation=="Apply"?"正在配置并等待宿主网卡取得地址，最多约一分钟。请不要退出。":
                operation=="Undo"?"正在按记录撤销；网络可能暂时断开。":"正在读取 Windows 网络状态…";
            var result=await Task.Run(()=>UplinkProgram.Call(operation,id,remote,want,local,change));
            hasState=UplinkProgram.B(result,"State");
            if(operation=="Undo" || operation=="Apply")NoteRemoval(result);
            if(operation=="List")
            {
                nic.BeginUpdate();nic.Items.Clear();
                foreach(var row in UplinkProgram.Rows(UplinkProgram.Get(result,"Adapters")))
                {
                    nic.Items.Add(new Adapter { Id=UplinkProgram.S(row,"Id"),Name=UplinkProgram.S(row,"Name"),
                        Description=UplinkProgram.S(row,"Description"),Status=UplinkProgram.S(row,"Status") });
                }
                var selection=id.Length==0?UplinkProgram.S(result,"ResumeAdapter"):id;
                for(int i=0;i<nic.Items.Count;i++)if(((Adapter)nic.Items[i]).Id==selection){nic.SelectedIndex=i;break;}
                if(nic.SelectedIndex<0 && nic.Items.Count==1)nic.SelectedIndex=0;
                nic.EndUpdate();
            }
            var words=new StringBuilder(UplinkProgram.S(result,"Message"));
            if(!local)words.AppendLine().Append("当前是远程桌面或非交互会话，配置/撤销按钮不会启用。");
            var state=UplinkProgram.Get(result,"Status") as Dictionary<string,object>;
            if(state!=null&&UplinkProgram.B(result,"Ok"))
            {
                var index=Convert.ToInt32(UplinkProgram.Get(state,"Index"),CultureInfo.InvariantCulture);
                if(UplinkProgram.B(state,"Ready")){
                    readyGuid=UplinkProgram.S(state,"Guid");readyAlias=UplinkProgram.S(state,"Alias");
                }
                words.Append("\r\n宿主接口：").Append(UplinkProgram.S(state,"Alias")).Append("（ifIndex ").Append(index).Append("）");
                foreach(var family in UplinkProgram.Rows(UplinkProgram.Get(state,"Families")))
                {
                    words.Append("\r\n").Append(UplinkProgram.S(family,"Family")).Append("：")
                      .Append(UplinkProgram.B(family,"Address")?"有可用地址":"未读取到可用地址")
                      .Append(UplinkProgram.B(family,"Gateway")?"；有默认网关":"；没有默认网关")
                      .Append(UplinkProgram.B(family,"Best")?"；Windows 默认首选是此 vEthernet":"；未确认是唯一默认首选");
                }
                if(remote.Length!=0)words.Append("\r\n服务器 ").Append(remote).Append(UplinkProgram.B(state,"PeerOk")?
                    "：当前实际路由走该 vEthernet。":"：Windows 默认选路未走该 vEthernet；WBD 可单独重查所选接口。");
                else words.Append("\r\n未填写服务器 IP：仅核验默认出口，未证明某个服务器的路由。");
                report.Text=words.ToString()+"\r\n正在尝试 WinXDP 绑定…";
                words.Append("\r\n").Append(await Task.Run(()=>UplinkProgram.Probe(index)));
                words.Append("\r\n本工具没有建立 WBD 隧道；请回 WBD 做真实连接与双向业务验证。");
            }
            report.Text=words.ToString();
            if(undoOnExit && UplinkProgram.B(result,"Ok") && !hasState)CloseApproved();
        }
        catch(Exception e){report.Text="没有拿到完成回执："+e.Message+"\r\n如刚才配置中断，可重新打开工具检查并撤销。";}
        finally{busy=false;UpdateButtons();}
    }
}
