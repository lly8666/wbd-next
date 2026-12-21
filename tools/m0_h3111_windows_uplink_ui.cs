using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace Wbd.Gui {
    internal sealed class WindowsUplinkSelection {
        public WindowsUplinkSelection() { }
        internal const string PathInStore="data/windows-uplink.json";
        public string Guid {get;set;}
        public string Alias {get;set;}
        public string[] Removed {get;set;}

        internal static WindowsUplinkSelection Read(PortableStore store) {
            string path=store.InRoot(PathInStore);
            if(!File.Exists(path))return null;
            var s=store.Json.Deserialize<WindowsUplinkSelection>(File.ReadAllText(path,Encoding.UTF8));
            if(s==null || String.IsNullOrEmpty(s.Guid))return null;
            System.Guid g;
            if(!System.Guid.TryParse(s.Guid,out g)||g==System.Guid.Empty)throw new InvalidDataException("虚拟交换机出口记录无效，请重新选择或使用自动出口。");
            s.Guid=g.ToString("D");
            return s;
        }

        internal static string NativeArgs(PortableStore store) {
            var s=Read(store);
            return s==null?"":" --uplink-guid "+s.Guid;
        }

        internal static void Save(PortableStore store,WindowsUplinkSelection choice) {
            var s=new WindowsUplinkSelection();
            if(choice!=null){
                System.Guid g;
                if(!System.Guid.TryParse(choice.Guid,out g)||g==System.Guid.Empty||String.IsNullOrWhiteSpace(choice.Alias))
                    throw new InvalidDataException("没有收到有效的宿主 vEthernet 选择。");
                s.Guid=g.ToString("D");s.Alias=choice.Alias;
            }
            store.WriteAtomic(PathInStore,store.Json.Serialize(s));
        }

        internal static bool ApplyReceipt(PortableStore store,WindowsUplinkSelection receipt) {
            if(receipt==null)return false;
            if(!String.IsNullOrEmpty(receipt.Guid)){
                Save(store,receipt);
                return true;
            }
            var old=Read(store);
            if(old!=null && receipt.Removed!=null && receipt.Removed.Contains(old.Guid,StringComparer.OrdinalIgnoreCase)){
                Save(store,null);return true;
            }
            return false;
        }

        internal static async Task<WindowsUplinkSelection> Choose(PortableStore store) {
            string exe=store.InRoot("WBD-Uplink-Setup.exe");
            if(!File.Exists(exe))throw new FileNotFoundException("缺少随包的虚拟交换机配置程序，请完整解压客户端。");
            var info=new ProcessStartInfo(exe,"--choose-for-wbd"){
                WorkingDirectory=store.Root,UseShellExecute=false,RedirectStandardOutput=true,StandardOutputEncoding=new UTF8Encoding(false)
            };
            using(var p=Process.Start(info)){
                Task<string> output=p.StandardOutput.ReadToEndAsync();
                await Task.Run(()=>p.WaitForExit());
                string json=(await output).Trim();
                if(p.ExitCode!=0||json.Length==0)throw new InvalidOperationException("没有收到虚拟交换机配置回执。");
                return store.Json.Deserialize<WindowsUplinkSelection>(json);
            }
        }
    }

    public sealed partial class MainForm {
        Label windowsUplinkStatus;

        Control BuildWindowsUplinkPanel() {
            var box=new FlowLayoutPanel{AutoSize=true,Dock=DockStyle.Fill,FlowDirection=FlowDirection.TopDown,WrapContents=false,
                Margin=new Padding(0,3,0,12),Name="WindowsUplinkPanel"};
            windowsUplinkStatus=new Label{AutoSize=true,Name="WindowsUplinkStatus",ForeColor=Color.FromArgb(37,99,235),Padding=new Padding(3,4,3,2)};
            box.Controls.Add(windowsUplinkStatus);
            var row=new FlowLayoutPanel{AutoSize=true,WrapContents=false};
            var setup=Button("虚拟交换机配置／注销",async()=>await RunAsync(ChooseWindowsUplinkAsync));
            setup.Name="ConfigureWindowsUplink";
            var auto=Button("使用系统自动出口",()=>Try(()=>{
                RequireWindowsUplinkIdle();
                WindowsUplinkSelection.Save(store,null);
                RefreshWindowsUplink();
                Enqueue("WBD 下次按系统自动选路；本操作不删除交换机。");
            }));
            auto.Name="AutoWindowsUplink";
            row.Controls.Add(setup);row.Controls.Add(auto);box.Controls.Add(row);
            box.Controls.Add(Note("可选。未配置时保持原来的系统自动选路。若使用 Wi‑Fi 虚拟交换机，先断开 WBD 并在本机设置。"));
            RefreshWindowsUplink();
            return box;
        }

        void RequireWindowsUplinkIdle() {
            if(session.Active||detect().ClientBusy)throw new InvalidOperationException("请先断开 WBD，再修改或注销虚拟交换机出口。");
        }

        async Task ChooseWindowsUplinkAsync() {
            RequireWindowsUplinkIdle();
            var receipt=await WindowsUplinkSelection.Choose(store);
            if(WindowsUplinkSelection.ApplyReceipt(store,receipt))
                Enqueue(String.IsNullOrEmpty(receipt.Guid)?"已退出该虚拟出口，下次按系统自动选路。":"已保存虚拟交换机出口，下次连接生效。");
            RefreshWindowsUplink();
        }

        void RefreshWindowsUplink() {
            try{
                var s=WindowsUplinkSelection.Read(store);
                windowsUplinkStatus.Text=s==null?"WBD 出口：系统自动":"WBD 出口："+s.Alias;
            }catch(InvalidDataException){
                windowsUplinkStatus.Text="WBD 出口记录需重新选择";
            }catch(ArgumentException){
                windowsUplinkStatus.Text="WBD 出口记录需重新选择";
            }
        }
    }
}
