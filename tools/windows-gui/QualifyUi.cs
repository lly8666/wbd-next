using System;
using System.Collections.Generic;
using System.Drawing;
using System.Diagnostics;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Forms;
using Wbd.Gui;

[assembly: System.Runtime.Versioning.TargetFramework(".NETFramework,Version=v4.8")]

static class QualifyUi {
    [StructLayout(LayoutKind.Sequential)]
    struct Rect { public int Left,Top,Right,Bottom; }
    [DllImport("user32.dll")] static extern IntPtr SendMessage(IntPtr handle,int message,IntPtr wp,ref Rect lp);
    [DllImport("user32.dll")] static extern IntPtr GetWindowDpiAwarenessContext(IntPtr handle);
    [DllImport("user32.dll")] static extern bool AreDpiAwarenessContextsEqual(IntPtr left,IntPtr right);

    static void Need(bool yes,string detail) { if(!yes)throw new InvalidOperationException(detail); }
    static IEnumerable<Control> All(Control c) {
        yield return c;
        foreach(Control child in c.Controls) foreach(Control inner in All(child)) yield return inner;
    }
    static Control Named(Control root,string name) { return All(root).Single(c=>c.Name==name); }
    static TabControl Tabs(Control root) { return All(root).OfType<TabControl>().Single(); }
    static void Pump() { for(int i=0;i<3;i++){Application.DoEvents();Thread.Sleep(8);} }
    static void Wait(Task task) {
        DateTime limit=DateTime.UtcNow.AddSeconds(28);
        while(!task.IsCompleted&&DateTime.UtcNow<limit)Pump();
        Need(task.IsCompleted,"real config check did not return");
        task.GetAwaiter().GetResult();
    }
    static void CheckPackagedDpi(string root) {
        using(var child=Process.Start(new ProcessStartInfo(Path.Combine(root,"WBD.exe")){
            WorkingDirectory=root,UseShellExecute=false
        })){
            DateTime limit=DateTime.UtcNow.AddSeconds(16);
            IntPtr hwnd=IntPtr.Zero;
            try {
                while(hwnd==IntPtr.Zero&&!child.HasExited&&DateTime.UtcNow<limit){
                    child.Refresh();hwnd=child.MainWindowHandle;Pump();
                }
                Need(hwnd!=IntPtr.Zero,"packaged WBD.exe did not open the main window");
                Need(AreDpiAwarenessContextsEqual(GetWindowDpiAwarenessContext(hwnd),new IntPtr(-4)),
                    "actual packaged WBD.exe process is not PerMonitorV2");
            } finally {
                if(!child.HasExited) {
                    child.CloseMainWindow();
                    if(!child.WaitForExit(8000)){child.Kill();child.WaitForExit();}
                }
            }
        }
    }
    static void Scale(Form form,int dpi,Size logical) {
        Need(AreDpiAwarenessContextsEqual(GetWindowDpiAwarenessContext(form.Handle),new IntPtr(-4)),
            "window is not PerMonitorV2");
        if(form.DeviceDpi!=dpi) {
            Rectangle b=form.Bounds;
            var target=new Rect{Left=b.Left,Top=b.Top,Right=b.Left+logical.Width*dpi/96,
                Bottom=b.Top+logical.Height*dpi/96};
            SendMessage(form.Handle,0x02e0,new IntPtr(dpi|(dpi<<16)),ref target);
            Pump();
        }
        Need(form.DeviceDpi==dpi,"WinForms didn't consume DPI "+dpi+", actual "+form.DeviceDpi);
        var work=Screen.FromControl(form).WorkingArea;
        form.Size=new Size(Math.Min(work.Width,logical.Width*dpi/96),Math.Min(work.Height,logical.Height*dpi/96));
        Pump();
    }
    static void VisibleWithin(Form form,Control child) {
        Rectangle win=form.RectangleToScreen(form.ClientRectangle);
        Rectangle at=child.RectangleToScreen(child.ClientRectangle);
        var overlap=Rectangle.Intersect(win,at);
        var ancestors=new List<string>();
        for(Control c=child.Parent;c!=null&&c!=form;c=c.Parent){
            var bounds=c.RectangleToScreen(c.ClientRectangle);
            overlap.Intersect(bounds);
            ancestors.Add(c.GetType().Name+"="+bounds);
        }
        Need(child.Visible&&at.Width>0&&at.Height>0&&overlap.Width>=at.Width-2&&overlap.Height>=at.Height-2,
             "unreachable at "+form.DeviceDpi+" DPI: "+child.Text+" / "+child.Name+" "+at+" window "+win+
             " ancestors: "+String.Join(", ",ancestors));
        var button=child as Button;
        if(button!=null){
            var text=TextRenderer.MeasureText(button.Text,button.Font,Size.Empty,TextFormatFlags.SingleLine);
            Need(text.Width<=button.Width+2&&text.Height<=button.Height+2,"clipped button "+button.Text);
        }
    }
    static void BottomField(MainForm form,TabPage tab,string field) {
        Tabs(form).SelectedTab=tab;Pump();
        var widget=Named(tab,"field:"+field);
        var scroll=All(tab).OfType<Panel>().First(p=>p.GetType()==typeof(Panel)&&p.AutoScroll);
        scroll.ScrollControlIntoView(widget);Pump();
        VisibleWithin(form,widget);
        Need(!scroll.HorizontalScroll.Visible,"horizontal scrolling on "+tab.Text+" at DPI "+form.DeviceDpi);
        scroll.AutoScrollPosition=Point.Empty;Pump();
    }
    static void CheckNetwork(MainForm form,PortableStore store) {
        var p=store.Book.Profiles.First();
        foreach(var pair in new Dictionary<string,object>{
            {"server-ip","192.0.2.90"},{"server-name","wbd.example.test"},{"username","example"},
            {"password","local-fixture-only"},{"route-key","TestFixtureKey2026NotProduction"},
            {"route-key-hex",""},{"account",""},{"tunnel-id",""},{"lease4",""},{"lanes",1},{"fec.mode","off"},
            {"dns.direct","9.9.9.9"},{"dns.tunnel","1.1.1.1"},{"dns.capture4","192.0.2.53,203.0.113.53"},
            {"route-mode","bypass-lan"},{"split-enable",false},{"cn-domain-direct",false},{"dns-hijack",true},
        })form.SetEditor(pair.Key,pair.Value);
        p.Values.Remove("cn-domain-system-dns");
        store.Save();
        var migrated=new PortableStore(store.Root);
        Need(!(bool)migrated.Effective(migrated.Book.Profiles.First())["cn-domain-system-dns"],
            "old profile should default to manual split DNS");
        form.SaveEditor();
        Wait(form.ValidateSelectedAsync());
        Need(!Named(form,"field:cn-domain-system-dns").Enabled,"system DNS active without domain splitting");
        Need(!Named(form,"field:route-mode").Enabled&&!Named(form,"field:china-ip-file").Enabled&&
            Named(form,"IpPolicyPreview").Text.Contains("全走隧道"),"all-tunnel does not grey unused selections");
        form.SetEditor("split-enable",true);
        Wait(form.ValidateSelectedAsync());
        Need(Named(form,"field:route-mode").Enabled&&!Named(form,"field:china-ip-file").Enabled&&
            Named(form,"IpPolicyPreview").Text=="下次连接：局域网直连","LAN-only preview");
        form.SetEditor("route-mode","bypass-lan-cn");
        Need(Named(form,"field:china-ip-file").Enabled,"IP-only China range uses table");
        form.SetEditor("route-mode","bypass-lan");
        form.SetEditor("cn-domain-direct",true);
        Need(Named(form,"field:cn-domain-system-dns").Enabled,"system DNS unavailable in domain split");
        form.SetEditor("cn-domain-system-dns",true);
        Wait(form.ValidateSelectedAsync());
        var draft=store.Effective(p);
        Need((bool)p.Values["split-enable"]&&(string)p.Values["route-mode"]=="bypass-lan"&&
            (bool)draft["split-enable"]&&(string)draft["route-mode"]=="bypass-lan-cn","domain override overwrote saved IP choice");
        Need(!Named(form,"field:route-mode").Enabled&&Named(form,"field:china-ip-file").Enabled&&
            Named(form,"field:cn-rules-file").Enabled&&Named(form,"IpPolicyPreview").Text.Contains("域名 DNS"),"domain override visibility");
        var reloaded=new PortableStore(store.Root);
        Need((string)reloaded.Book.Profiles.First().Values["route-mode"]=="bypass-lan","old IP selection not saved on disk");
        Need((bool)reloaded.Book.Profiles.First().Values["cn-domain-system-dns"],"system DNS not saved");
        form.SetEditor("cn-domain-direct",false);
        Wait(form.ValidateSelectedAsync());
        Need(Named(form,"field:route-mode").Enabled&&Named(form,"IpPolicyPreview").Text=="下次连接：局域网直连","IP preference didn't return");
        Need(!Named(form,"field:cn-domain-system-dns").Enabled&&
            (bool)p.Values["cn-domain-system-dns"],"disabled domain split discarded saved DNS selection");
        form.SetEditor("dns-hijack",false);
        form.SaveEditor();
        Need(!(bool)p.Values["dns-hijack"]&&Named(form,"field:dns-hijack").Enabled,"invalid legacy DNS was silently rewritten");
        try { Wait(form.ValidateSelectedAsync());throw new InvalidOperationException("legacy disabled DNS reached original native validation"); }
        catch(Exception e){Need(e.Message.Contains("dns-hijack=true"),"legacy DNS error differs: "+e.Message);}
        ((CheckBox)Named(form,"field:dns-hijack")).Checked=true;
        Wait(form.ValidateSelectedAsync());
        Need(!Named(form,"field:dns-hijack").Enabled,"fixed DNS still appears optional");
        draft=store.Effective(p);
        Need((string)draft["dns.tunnel"]=="1.1.1.1"&&(string)draft["dns.direct"]=="9.9.9.9"&&
            (string)draft["dns.capture4"]=="192.0.2.53,203.0.113.53","dedicated and upstream DNS conflated");
        form.SetEditor("cn-domain-direct",true);
        form.SaveEditor();
    }
    static int SidebarHeadingGap(MainForm form,Panel viewport) {
        var heading=Named(form,"ServerListHeading");
        VisibleWithin(form,heading);
        var title=heading.RectangleToScreen(heading.ClientRectangle);
        var list=viewport.RectangleToScreen(viewport.ClientRectangle);
        int glyphs=TextRenderer.MeasureText(heading.Text,heading.Font,Size.Empty,
            TextFormatFlags.SingleLine|TextFormatFlags.NoPrefix).Height;
        int gap=list.Top-title.Top-heading.Padding.Top-glyphs;
        Need(title.Bottom+Math.Max(2,form.DeviceDpi/48)<=list.Top && gap>=Math.Max(6,form.DeviceDpi/16),
            "server heading overlaps or crowds the list at "+form.DeviceDpi+" DPI; title="+title+
            ", list="+list+", measured text="+glyphs+", clear pixels="+gap);
        return gap;
    }

    static int CheckLiveLayout(MainForm form,ListBox servers) {
        var title=Named(form,"MainTitle");
        var status=Named(form,"LiveConnectionState");
        var log=(RichTextBox)Named(form,"LiveActivity");
        var logTitle=Named(form,"LiveLogTitle");
        var viewport=(Panel)Named(form,"ServerViewport");
        viewport.AutoScrollPosition=Point.Empty;Pump();
        foreach(var control in new[]{title,status,logTitle,(Control)log,viewport})VisibleWithin(form,control);
        int headingGap=SidebarHeadingGap(form,viewport);
        Need(TextRenderer.MeasureText(title.Text,title.Font).Width<=title.Width,"Windows title cropped");
        var nameSize=TextRenderer.MeasureText(Convert.ToString(servers.SelectedItem),servers.Font,
            new Size(Math.Max(1,servers.Width-23*form.DeviceDpi/96),int.MaxValue),
            TextFormatFlags.WordBreak|TextFormatFlags.TextBoxControl|TextFormatFlags.NoPrefix);
        var row=servers.GetItemRectangle(servers.SelectedIndex);
        Need(nameSize.Height>servers.Font.Height&&row.Height>=nameSize.Height&&servers.Width<=viewport.ClientSize.Width+1,
            "long server row clipped: "+row+" measure="+nameSize+" viewport="+viewport.ClientSize+" dpi="+form.DeviceDpi);
        if(row.Bottom>viewport.ClientSize.Height){
            Need(viewport.VerticalScroll.Visible&&!viewport.HorizontalScroll.Visible,"full server name cannot be scrolled");
            viewport.AutoScrollPosition=new Point(0,row.Bottom-viewport.ClientSize.Height+1);Pump();
            int bottom=servers.PointToScreen(new Point(0,row.Bottom)).Y;
            Need(bottom<=viewport.PointToScreen(new Point(0,viewport.ClientSize.Height)).Y+1,
                "cannot reach the last line of a long server name");
            Need(headingGap==SidebarHeadingGap(form,viewport),"scrolling moved the sidebar heading");
            viewport.AutoScrollPosition=Point.Empty;Pump();
        }
        var measures=TextRenderer.MeasureText(status.Text,status.Font,new Size(status.ClientSize.Width,int.MaxValue),
            TextFormatFlags.WordBreak|TextFormatFlags.TextBoxControl|TextFormatFlags.NoPrefix);
        Need(measures.Height+status.Padding.Vertical<=status.ClientSize.Height,"live connection status cropped");
        var index=log.Text.IndexOf("应用流量",StringComparison.Ordinal);
        Need(index>=0&&log.GetPositionFromCharIndex(index).Y>=0&&log.GetPositionFromCharIndex(index).Y+log.Font.Height<=log.ClientSize.Height,
            "live activity text clipped: "+log.ClientSize);
        return headingGap;
    }
    static void SaveImage(Form form,string path) {
        using(var image=new Bitmap(form.Width,form.Height)){
            form.DrawToBitmap(image,new Rectangle(Point.Empty,image.Size));image.Save(path,System.Drawing.Imaging.ImageFormat.Png);
        }
    }
    [STAThread] public static int Main(string[] argv) {
        var evidence=new List<object>();
        try{
            Application.EnableVisualStyles();Application.SetCompatibleTextRenderingDefault(false);
            string root=Path.GetFullPath(argv[0]),outdir=Path.GetFullPath(argv[1]);Directory.CreateDirectory(outdir);
            CheckPackagedDpi(root);
            var store=new PortableStore(root);
            using(var form=new MainForm(store,new ClientSession(store),()=>new DependencyState{Admin=true})){
                form.Show();Pump();
                CheckNetwork(form,store);
                var profile=store.Book.Profiles[0];
                profile.Name="东京办公室主用 · 家庭无线 / 台式机备用线路 · 新加坡第二机房 · Singapore West";
                form.RefreshProfiles(profile.Id);
                var serverList=(ListBox)Named(form,"ServerList");
                var state=Named(form,"LiveConnectionState");
                var activity=(RichTextBox)Named(form,"LiveActivity");
                const string live="已连接 · 东京办公室的家庭网络主用服务器 · Windows 隧道已接管 · 外层 IPv6 · RTT 123 ms · FEC 上行固定 6 档";
                const string log="18:26:03 已连接，正在收发应用流量。\n18:26:05 网络状态更新，应用流量正常。";
                var tabs=Tabs(form);
                var type=Assembly.LoadFrom(Path.Combine(root,"WBD-Uplink-Setup.exe")).GetType("UplinkForm",true);
                var pick=type.GetMethod("BuildPicker",BindingFlags.NonPublic|BindingFlags.Static);
                using(var uplink=(Form)Activator.CreateInstance(type,BindingFlags.Instance|BindingFlags.NonPublic,
                    null,new object[]{true},null))
                using(var dialog=(Form)pick.Invoke(null,new object[]{"选用已有外部交换机",new[]{
                    "办公室无线出口 ｜ vEthernet (办公室外部交换机)",
                    "台式机有线出口 ｜ vEthernet (有线)"
                },form.Font})){
                    uplink.Show();dialog.Show();Pump();
                    foreach(int dpi in new[]{96,120,144,192,96}){
                        Scale(form,dpi,new Size(920,610));Scale(uplink,dpi,new Size(620,420));Scale(dialog,dpi,new Size(460,155));
                        foreach(string key in new[]{"RefreshUplink","StatusUplink","ChooseExistingUplink","UndoUplink"})
                            VisibleWithin(uplink,Named(uplink,key));
                        foreach(var title in new[]{"连接 / 切换","断开连接","保存配置","新增","复制","删除"})
                             VisibleWithin(form,All(form).OfType<Button>().First(b=>b.Text==title));
                        VisibleWithin(form,Named(form,"MainCheckConfig"));
                        state.Text=live;activity.Text=log;Pump();
                        var mainHeadingGap=CheckLiveLayout(form,serverList);
                        Scale(form,dpi,new Size(660,455));
                        state.Text=live;activity.Text=log;Pump();
                        var narrowHeadingGap=CheckLiveLayout(form,serverList);
                        if(dpi!=96||evidence.Count==0)SaveImage(form,Path.Combine(outdir,"compact-"+dpi+".png"));
                        Scale(form,dpi,new Size(920,610));
                        var choices=(ComboBox)Named(dialog,"UplinkChoices");
                        choices.SelectedIndex=0;Pump();
                        foreach(string control in new[]{"UplinkChoices","ConfirmUplinkChoice","CancelUplinkChoice"})
                            VisibleWithin(dialog,Named(dialog,control));
                        var net=tabs.TabPages.Cast<TabPage>().Single(x=>x.Text=="网络");
                        var dns=tabs.TabPages.Cast<TabPage>().Single(x=>x.Text=="DNS");
                        BottomField(form,net,"adapter");
                        if(dpi!=96||evidence.Count==0)SaveImage(form,Path.Combine(outdir,"network-"+dpi+".png"));
                        BottomField(form,dns,"dns.capture4");
                        if(dpi!=96||evidence.Count==0){
                            SaveImage(form,Path.Combine(outdir,"dns-"+dpi+".png"));
                            SaveImage(dialog,Path.Combine(outdir,"picker-"+dpi+".png"));
                            SaveImage(uplink,Path.Combine(outdir,"uplink-"+dpi+".png"));
                        }
                        evidence.Add(new{dpi=dpi,form=new[]{form.Width,form.Height},picker=new[]{dialog.Width,dialog.Height},
                            pmv2=true,main_buttons=true,ip_dns_scroll=true,dialog_buttons=true,uplink_buttons=true,
                            narrow_long_server_title_and_activity=true,
                            heading_outside_server_list=true, heading_gap_pixels=new[]{mainHeadingGap,narrowHeadingGap}});
                    }
                }
            }
            var result=new{result="PASS",window_dpi="synthetic WM_DPICHANGED to actual PerMonitorV2 WinForms HWND",checks=evidence,
                original_cli_network_preferences=true,packaged_window_pmv2=true,physical_multi_monitor="NOT_RUN"};
            File.WriteAllText(Path.Combine(outdir,"ui.json"),new JavaScriptSerializer().Serialize(result));
            Console.WriteLine("H3116_WINDOWS_GUI_SIDEBAR_HEADING_AND_REAL_CONFIG_PASS");
            return 0;
        }catch(Exception e){Console.Error.WriteLine(e);return 1;}
    }
}
