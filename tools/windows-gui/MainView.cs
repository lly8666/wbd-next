using System;
using System.Drawing;
using System.Linq;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace Wbd.Gui {
    // A host-local application choice, not a protocol/route profile entry.
    // The absent setting migrates to WinXDP. Only the explicit saved choice
    // reaches the child environment; parent process overrides are ignored.
    internal static class WindowsCarrierSelection {
        internal const string Xdp="xdp", Divert="divert";
        internal static string Read(PortableStore store) {
            string value=store.Book.WindowsCarrier;
            if(String.IsNullOrEmpty(value))return Xdp;
            if(value!=Xdp&&value!=Divert)throw new System.IO.InvalidDataException("传输后端记录无效，请重新选择 WinXDP 或 WinDivert。");
            return value;
        }
        internal static void Save(PortableStore store,string value) {
            if(value!=Xdp&&value!=Divert)throw new ArgumentException("不支持的 Windows 传输后端。");
            string old=store.Book.WindowsCarrier;
            store.Book.WindowsCarrier=value;
            try{store.Save();}catch{store.Book.WindowsCarrier=old;throw;}
        }
        internal static bool HasDivertFiles(PortableStore store) {
            return System.IO.File.Exists(store.InRoot("drivers/windivert/WinDivert.dll"))&&
                System.IO.File.Exists(store.InRoot("drivers/windivert/WinDivert64.sys"));
        }
        internal static void Configure(PortableStore store,System.Diagnostics.ProcessStartInfo info) {
            info.EnvironmentVariables["WBD_WINDOWS_CARRIER"]=Read(store);
        }
        internal static void RequireReady(PortableStore store,DependencyState d) {
            if(Read(store)==Divert) {
                // Packaging presence is not driver health or connectivity.
                // Native cold open owns actual load and error reporting.
                if(!d.WinDivertPackaged)throw new InvalidOperationException("缺少 WinDivert 兼容组件，请完整解压包含兼容模式的客户端。");
            }else if(!d.WinXdp) {
                throw new InvalidOperationException("WinXDP 未就绪。请到「便携与驱动」页安装随包驱动，再重新检测，或选用 WinDivert 兼容模式。");
            }
        }
    }

    public sealed partial class MainForm {
        readonly Label ipPreview = new Label { Name="IpPolicyPreview", AutoSize=true,
            ForeColor=Color.FromArgb(16,103,92), Margin=new Padding(0,4,0,9) };
        FlowLayoutPanel ipListButtons, domainListButtons;

        static int VisibleWidth(Control content,Form window) {
            int width=content.ClientSize.Width;
            if(window==null||!window.IsHandleCreated||!content.IsHandleCreated)return width;
            var visible=window.RectangleToScreen(window.ClientRectangle);
            for(Control parent=content;parent!=null&&parent!=window;parent=parent.Parent)
                visible.Intersect(parent.RectangleToScreen(parent.ClientRectangle));
            return Math.Min(width,visible.Right-content.PointToScreen(Point.Empty).X);
        }

        const TextFormatFlags Wrapped = TextFormatFlags.WordBreak|TextFormatFlags.TextBoxControl|TextFormatFlags.NoPrefix;
        int Px(int value) { return (value*DeviceDpi+48)/96; }

        void ArrangeMainActions(Panel actions,TableLayoutPanel header,TableLayoutPanel root,
            Label brand,Label subtitle,TableLayoutPanel logPanel,Label logTitle) {
            var buttons=actions.Controls.Cast<Button>().ToArray();
            foreach(var button in buttons) {
                button.AutoSize=false; button.MinimumSize=Size.Empty; button.Padding=Padding.Empty;
            }
            Action fit=()=>{
                int gap=Px(6),width=VisibleWidth(header,this);
                if(width<Px(180))return;
                int brandHeight=TextRenderer.MeasureText(brand.Text,brand.Font).Height+Px(3);
                int subtitleHeight=TextRenderer.MeasureText(subtitle.Text,subtitle.Font).Height+Px(3);
                int brandWidth=Math.Max(Px(140),TextRenderer.MeasureText(subtitle.Text,subtitle.Font).Width+Px(12));
                int actionWidth=width-brandWidth-2*gap;
                if(actionWidth<4*gap)return;
                int buttonHeight=Px(34);
                int[] required=buttons.Select(b=>TextRenderer.MeasureText(b.Text,b.Font).Width+Px(13)).ToArray();
                bool oneRow=required.Sum()+gap*(buttons.Length-1)<=actionWidth;
                int first=gap;
                for(int i=0;i<buttons.Length;i++){
                    if(oneRow){buttons[i].SetBounds(first,gap,required[i],buttonHeight);first+=required[i]+gap;}
                    else{
                        int count=(actionWidth-gap)/2;
                        buttons[i].SetBounds(gap+(i%2)*(count+gap),gap+(i/2)*(buttonHeight+gap),count,buttonHeight);
                    }
                }
                int top=Math.Max(brandHeight+subtitleHeight,oneRow?buttonHeight+2*gap:2*buttonHeight+3*gap);
                int stateWidth=width-state.Margin.Horizontal-state.Padding.Horizontal;
                int stateHeight=TextRenderer.MeasureText(state.Text,state.Font,new Size(Math.Max(1,stateWidth),int.MaxValue),Wrapped).Height
                    +state.Margin.Vertical+state.Padding.Vertical+Px(5);
                int logLabel=TextRenderer.MeasureText(logTitle.Text,logTitle.Font).Height+logTitle.Margin.Vertical;
                int logLine=TextRenderer.MeasureText("运行 复测",activity.Font).Height;
                int footer=Math.Max(Px(64),logLabel+logPanel.Padding.Vertical+3*logLine+activity.Margin.Vertical);
                if(ClientSize.Height>=Px(450))footer=Math.Max(footer,Px(100));
                if(header.ColumnStyles[0].Width!=brandWidth)header.ColumnStyles[0].Width=brandWidth;
                SetHeight(header,0,brandHeight);SetHeight(header,1,top-brandHeight);SetHeight(header,2,stateHeight);
                SetHeight(root,0,top+stateHeight+header.Margin.Vertical);
                SetHeight(logPanel,0,logLabel);
                SetHeight(root,2,footer+logPanel.Margin.Vertical);
            };
            Action defer=()=>{if(IsHandleCreated&&!IsDisposed)BeginInvoke(fit);};
            Shown+=(sender,e)=>defer();
            Resize+=(sender,e)=>defer();
            DpiChanged+=(sender,e)=>defer();
            state.TextChanged+=(sender,e)=>fit();
            fit();
        }

        static void SetHeight(TableLayoutPanel target,int row,int height) {
            if(target.RowStyles[row].Height!=height) target.RowStyles[row].Height=height;
        }

        static void FitWorkspace(Control content,TableLayoutPanel root,Form window) {
            Action fit=()=>{
                int width=root.ClientSize.Width-root.Padding.Horizontal-content.Margin.Horizontal;
                if(width<=0)return;
                if(content.MaximumSize.Width!=width)content.MaximumSize=new Size(width,0);
                if(content.Width>width)content.Width=width;
            };
            root.Resize+=(sender,e)=>fit();
            window.DpiChanged+=(sender,e)=>window.BeginInvoke(fit);
            fit();
        }

        [DllImport("user32.dll",CharSet=CharSet.Auto)]
        static extern IntPtr SendMessage(IntPtr handle,int message,IntPtr item,IntPtr value);

        void BindServerHeading(TableLayoutPanel sidebar,Label heading) {
            FitWorkspace(heading,sidebar,this);
            Action fit=()=>{
                var ink=TextRenderer.MeasureText(heading.Text,heading.Font,Size.Empty,
                    TextFormatFlags.SingleLine|TextFormatFlags.NoPrefix);
                int row=Math.Max(Px(30),ink.Height+heading.Padding.Vertical+heading.Margin.Vertical+Px(7));
                SetHeight(sidebar,0,row);
            };
            heading.FontChanged+=(sender,e)=>fit();
            Shown+=(sender,e)=>fit();
            DpiChanged+=(sender,e)=>BeginInvoke(fit);
            fit();
        }

        Panel serverViewport;

        int ServerTextWidth() {
            return Math.Max(Px(35),servers.ClientSize.Width-Px(23));
        }

        Size ServerTextSize(Profile profile) {
            return TextRenderer.MeasureText(profile.Name,servers.Font,new Size(ServerTextWidth(),int.MaxValue),Wrapped);
        }

        void SizeServerRows() {
            if(serverViewport==null||!servers.IsHandleCreated)return;
            int width=Math.Max(1,VisibleWidth(serverViewport,this)-SystemInformation.VerticalScrollBarWidth);
            if(servers.Width!=width)servers.Width=width;
            int listHeight=0;
            for(int index=0;index<servers.Items.Count;index++){
                int h=Math.Min(255,ServerTextSize((Profile)servers.Items[index]).Height+Px(10));
                listHeight+=h;
                SendMessage(servers.Handle,0x01a0,new IntPtr(index),new IntPtr(h)); // LB_SETITEMHEIGHT
            }
            if(servers.Height!=listHeight)servers.Height=listHeight;
            var content=new Size(0,listHeight);
            if(serverViewport.AutoScrollMinSize!=content)serverViewport.AutoScrollMinSize=content;
            servers.Invalidate();
        }

        void BindServerRowHeight(Panel viewport) {
            serverViewport=viewport;
            servers.Name="ServerList";
            var fullName=new ToolTip { ShowAlways=true, InitialDelay=350, AutoPopDelay=8000 };
            servers.Disposed+=(sender,e)=>fullName.Dispose();
            servers.MouseMove+=(sender,e)=>{
                int index=servers.IndexFromPoint(e.Location);
                string text=index<0 ? "" : ((Profile)servers.Items[index]).Name;
                if(fullName.GetToolTip(servers)!=text)fullName.SetToolTip(servers,text);
            };
            servers.MeasureItem+=(sender,e)=>{
                if(e.Index>=0)e.ItemHeight=Math.Min(255,ServerTextSize((Profile)servers.Items[e.Index]).Height+Px(10));
            };
            // Scroll the viewport by pixels, so a row taller than the
            // window can still show its last wrapped line.
            servers.MouseWheel+=(sender,e)=>{
                if(!viewport.VerticalScroll.Visible)return;
                var handled=e as HandledMouseEventArgs;
                if(handled!=null)handled.Handled=true;
                var y=Math.Max(0,-viewport.AutoScrollPosition.Y-Math.Sign(e.Delta)*Px(38));
                viewport.AutoScrollPosition=new Point(0,y);
            };
            servers.SelectedIndexChanged+=(sender,e)=>{
                if(servers.SelectedIndex<0||!viewport.VerticalScroll.Visible)return;
                Rectangle row=servers.GetItemRectangle(servers.SelectedIndex);
                int current=-viewport.AutoScrollPosition.Y;
                if(row.Top<current||row.Bottom>current+viewport.ClientSize.Height)
                    viewport.AutoScrollPosition=new Point(0,row.Top);
            };
            viewport.Resize+=(sender,e)=>{if(IsHandleCreated)BeginInvoke(new Action(SizeServerRows));};
            DpiChanged+=(sender,e)=>BeginInvoke(new Action(SizeServerRows));
            Shown+=(sender,e)=>SizeServerRows();
        }

        void DrawWrappedServer(DrawItemEventArgs e) {
            if(e.Index<0)return;
            e.DrawBackground();
            var profile=(Profile)servers.Items[e.Index];
            int top=e.Bounds.Y+Px(5);
            if(profile.Id==connectedId)
                TextRenderer.DrawText(e.Graphics,"●",servers.Font,new Point(e.Bounds.X+Px(4),top),e.ForeColor);
            var box=new Rectangle(e.Bounds.X+Px(20),top,ServerTextWidth(),e.Bounds.Height-Px(8));
            TextRenderer.DrawText(e.Graphics,profile.Name,servers.Font,box,e.ForeColor,Wrapped);
            e.DrawFocusRectangle();
        }

        static void ArrangeProfileButtons(Panel row,Control sidebar) {
            foreach(Button button in row.Controls) {
                button.AutoSize=false;
                button.MinimumSize=Size.Empty;
                button.Padding=Padding.Empty;
            }
            Action arrange=()=>{
                int width=Math.Min(row.ClientSize.Width,sidebar.ClientSize.Width-sidebar.Padding.Horizontal);
                int gap=Math.Max(2,row.DeviceDpi/48);
                int height=row.ClientSize.Height-2*gap;
                int count=row.Controls.Count;
                if(width<3*gap*count||height<=0)return;
                for(int i=0;i<count;i++) {
                    int start=i*width/count;
                    row.Controls[i].SetBounds(start+gap,gap,(i+1)*width/count-start-2*gap,height);
                }
            };
            row.Resize+=(sender,e)=>arrange();
            sidebar.Resize+=(sender,e)=>arrange();
            row.DpiChangedAfterParent+=(sender,e)=>{if(row.IsHandleCreated)row.BeginInvoke(arrange);};
            arrange();
        }

        static void FitPage(TableLayoutPanel layout, Panel scroll) {
            // An autosizing TableLayoutPanel must fit the viewport width
            // before it computes wrapped row heights, especially after DPI changes.
            layout.Dock=DockStyle.None;
            layout.Anchor=AnchorStyles.Top|AnchorStyles.Left;
            layout.AutoSizeMode=AutoSizeMode.GrowAndShrink;
            var window=scroll.FindForm();
            int previous=-1,previousLeft=-1;
            Action fit=()=>{
                int page=VisibleWidth(scroll,window)-SystemInformation.VerticalScrollBarWidth-2;
                int full=page-layout.Padding.Horizontal;
                int left=layout.ColumnStyles[0].SizeType==SizeType.Absolute
                    ? (int)layout.ColumnStyles[0].Width : 0;
                if(full<=left||full==previous&&left==previousLeft)return;
                previous=full; previousLeft=left;
                layout.SuspendLayout();
                layout.MinimumSize=new Size(page,0);
                layout.MaximumSize=new Size(page,0);
                layout.Width=page;
                foreach(Control control in layout.Controls) {
                    int col=layout.GetColumn(control);
                    int cell=layout.GetColumnSpan(control)>1||left==0 ? full : col==0 ? left : full-left;
                    control.MaximumSize=new Size(Math.Max(1,cell-control.Margin.Horizontal),0);
                }
                layout.ResumeLayout(true);
            };
            scroll.Resize+=(sender,e)=>fit();
            scroll.VisibleChanged+=(sender,e)=>{if(scroll.Visible&&scroll.IsHandleCreated)scroll.BeginInvoke(fit);};
            layout.DpiChangedAfterParent+=(sender,e)=>fit();
            if(window!=null)window.Resize+=(sender,e)=>{
                if(scroll.Visible&&window.IsHandleCreated)window.BeginInvoke(fit);
            };
            fit();
        }

        static Label Heading(string text) {
            return new Label{Text=text,AutoSize=true,Margin=new Padding(0,10,0,4),
                Font=new Font("Microsoft YaHei UI",10.5f,FontStyle.Bold),ForeColor=Color.FromArgb(22,37,57)};
        }

        void RoutedField(TableLayoutPanel fields,string key) {
            Field f=store.Fields.Single(x=>x.Key==key);
            Control control=Editor(f);
            control.Name="field:"+key;
            editors.Add(key,control);
            AddRow(fields,f.Label,control,f.Hint);
        }

        static FlowLayoutPanel SettingsButtons() {
            return new FlowLayoutPanel{AutoSize=true,Dock=DockStyle.Fill,Margin=new Padding(0,3,0,6)};
        }

        void BuildIpPage(TableLayoutPanel fields,Control uplink) {
            AddWide(fields,Heading("IP 分流"));
            AddWide(fields,ipPreview);
            foreach(string key in new[]{"split-enable","route-mode","direct4","china-ip-file"})RoutedField(fields,key);
            ipListButtons=SettingsButtons();
            ipListButtons.Controls.Add(Button("导入 IP 表",()=>Try(ImportChinaDialog)));
            ipListButtons.Controls.Add(Button("更新 IP 表",async()=>await RunAsync(UpdateChinaAsync)));
            ipListButtons.Controls.Add(Button("用内置 IP 表",()=>Try(()=>{editors["china-ip-file"].Text="";SaveEditor();})));
            AddWide(fields,ipListButtons);
            RoutedField(fields,"direct-flow-hard");
            AddWide(fields,Heading("网络出口"));
            AddRow(fields,"传输后端",BuildWindowsCarrierSelector(),"WinXDP 默认；WinDivert 用于网卡兼容。断开后切换，不修改 Windows 默认路由或网卡。");
            RoutedField(fields,"adapter");
            if(uplink!=null)AddWide(fields,uplink);
            AddWide(fields,Note("可连接 IPv6 服务器；隧道传输 IPv4 应用流量。"));
        }

        Control BuildWindowsCarrierSelector() {
            var box=new ComboBox{DropDownStyle=ComboBoxStyle.DropDownList,Dock=DockStyle.Fill,
                Name="WindowsCarrierSelector"};
            box.Items.AddRange(new object[]{"WinXDP（默认）","WinDivert（兼容）"});
            bool restoring=false;
            Action restore=()=>{
                restoring=true;
                try{box.SelectedIndex=WindowsCarrierSelection.Read(store)==WindowsCarrierSelection.Divert?1:0;}
                catch(System.IO.InvalidDataException){box.SelectedIndex=-1;}
                finally{restoring=false;}
            };
            restore();
            box.SelectedIndexChanged+=(sender,e)=>{
                if(restoring||box.SelectedIndex<0)return;
                Try(()=>{
                    if(busy||session.Active||connectedId!=null){
                        restore();
                        throw new InvalidOperationException("请先断开 WBD，再切换传输后端。");
                    }
                    try {
                        WindowsCarrierSelection.Save(store,box.SelectedIndex==1?WindowsCarrierSelection.Divert:WindowsCarrierSelection.Xdp);
                    }catch {restore();throw;}
                    Enqueue("已保存传输后端："+box.SelectedItem+"，下次连接生效。");
                });
            };
            return box;
        }

        void BuildDnsPage(TableLayoutPanel fields) {
            AddWide(fields,Heading("域名 DNS 分流"));
            RoutedField(fields,"cn-domain-direct");
            RoutedField(fields,"cn-domain-system-dns");
            RoutedField(fields,"cn-rules-file");
            domainListButtons=SettingsButtons();
            domainListButtons.Controls.Add(Button("导入域名表",()=>Try(ImportCNDomainDialog)));
            domainListButtons.Controls.Add(Button("更新域名表",async()=>await RunAsync(UpdateCNDomainAsync)));
            domainListButtons.Controls.Add(Button("用内置域名表",()=>Try(()=>{
                editors["cn-rules-file"].Text="";SaveEditor();Enqueue("下次连接使用内置域名表。");
            })));
            AddWide(fields,domainListButtons);
            AddWide(fields,Heading("DNS 地址"));
            foreach(string key in new[]{"dns-hijack","dns.tunnel","dns.direct","dns.capture4"})RoutedField(fields,key);
            AddWide(fields,Note("WBD 处理普通 DNS，不解析应用自带的加密 DNS。"));
        }

        void WireNetworkEditors() {
            foreach(string key in new[]{"split-enable","cn-domain-direct","dns-hijack"})
                ((CheckBox)editors[key]).CheckedChanged+=(sender,e)=>RefreshNetworkEditors();
            ((ComboBox)editors["route-mode"]).SelectedIndexChanged+=(sender,e)=>RefreshNetworkEditors();
        }

        void RefreshNetworkEditors() {
            bool domain=((CheckBox)editors["cn-domain-direct"]).Checked;
            bool split=((CheckBox)editors["split-enable"]).Checked;
            string saved=SelectedValue(editors["route-mode"]);
            string effective=domain ? "bypass-lan-cn" : split ? saved : "all";
            editors["split-enable"].Enabled=!domain;
            editors["route-mode"].Enabled=!domain&&split;
            editors["direct4"].Enabled=editors["direct-flow-hard"].Enabled=
                effective=="bypass-lan"||effective=="bypass-lan-cn";
            editors["china-ip-file"].Enabled=ipListButtons.Enabled=effective=="bypass-lan-cn";
            editors["cn-rules-file"].Enabled=editors["cn-domain-system-dns"].Enabled=domainListButtons.Enabled=domain;
            string route=effective=="bypass-lan-cn" ? "局域网、中国 IP 直连" :
                effective=="bypass-lan" ? "局域网直连" : "IPv4 全走隧道";
            ipPreview.Text="下次连接："+route+(domain?"（由域名 DNS 开启）":"");
            var managed=(CheckBox)editors["dns-hijack"];
            managed.Enabled=!managed.Checked;
            managed.Text=managed.Checked?"始终开启":"旧配置已关闭，点此开启";
        }
    }
}
