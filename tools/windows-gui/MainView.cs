using System;
using System.Drawing;
using System.Linq;
using System.Windows.Forms;

namespace Wbd.Gui {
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

        static void ArrangeMainActions(Panel actions,TableLayoutPanel root,Form window) {
            var buttons=actions.Controls.Cast<Button>().ToArray();
            foreach(var button in buttons) {
                button.AutoSize=false; button.MinimumSize=Size.Empty; button.Padding=Padding.Empty;
            }
            Action fit=()=>{
                int dpi=window.DeviceDpi;
                int gap=Math.Max(4,6*dpi/96);
                int width=VisibleWidth(actions,window)-gap;
                if(width<=3*gap)return;
                int height=34*dpi/96;
                int top=9*dpi/96;
                var required=buttons.Select(b=>TextRenderer.MeasureText(b.Text,b.Font).Width+22*dpi/96).ToArray();
                bool oneRow=required.Sum()+gap*(buttons.Length-1)<=width;
                int left=gap;
                for(int i=0;i<buttons.Length;i++) {
                    if(oneRow){buttons[i].SetBounds(left,top,required[i],height);left+=required[i]+gap;}
                    else {
                        int each=(width-gap)/2;
                        buttons[i].SetBounds(gap+(i%2)*(each+gap),top+(i/2)*(height+gap),each,height);
                    }
                }
                // Keep the settings area usable at 200% on a small monitor.
                int footer=(window.ClientSize.Height*96/dpi<420 ? 50 : 100)*dpi/96;
                if(root.RowStyles[2].Height!=footer)root.RowStyles[2].Height=footer;
            };
            actions.Resize+=(sender,e)=>fit();
            window.Resize+=(sender,e)=>{if(window.IsHandleCreated)window.BeginInvoke(fit);};
            window.DpiChanged+=(sender,e)=>window.BeginInvoke(fit);
            fit();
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

        void BindServerRowHeight() {
            Action fit=()=>servers.ItemHeight=
                TextRenderer.MeasureText("服务器",servers.Font,Size.Empty,TextFormatFlags.SingleLine).Height+
                Math.Max(4,DeviceDpi/24);
            Shown+=(sender,e)=>fit();
            DpiChanged+=(sender,e)=>BeginInvoke(fit);
            fit();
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
            RoutedField(fields,"adapter");
            if(uplink!=null)AddWide(fields,uplink);
            AddWide(fields,Note("可连接 IPv6 服务器；隧道传输 IPv4 应用流量。"));
        }

        void BuildDnsPage(TableLayoutPanel fields) {
            AddWide(fields,Heading("域名 DNS 分流"));
            RoutedField(fields,"cn-domain-direct");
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
            editors["cn-rules-file"].Enabled=domainListButtons.Enabled=domain;
            string route=effective=="bypass-lan-cn" ? "局域网、中国 IP 直连" :
                effective=="bypass-lan" ? "局域网直连" : "IPv4 全走隧道";
            ipPreview.Text="下次连接："+route+(domain?"（由域名 DNS 开启）":"");
            var managed=(CheckBox)editors["dns-hijack"];
            managed.Enabled=!managed.Checked;
            managed.Text=managed.Checked?"始终开启":"旧配置已关闭，点此开启";
        }
    }
}
