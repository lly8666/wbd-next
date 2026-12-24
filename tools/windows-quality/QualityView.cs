using System;
using System.Drawing;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace Wbd.Gui {
    public sealed partial class MainForm {
        readonly GatewayProbeWindow gatewayWindow=new GatewayProbeWindow(20);
        readonly Label gatewayQuality=new Label {Name="GatewayQuality",AutoSize=true,ForeColor=Color.FromArgb(37,99,235)};
        readonly Label activeQuality=new Label {Name="ActiveGatewayQuality",AutoSize=true,ForeColor=Color.FromArgb(71,85,105)};
        Button activeQualityButton;
        DateTime nextQualityProbe=DateTime.MinValue;
        string qualitySession, qualityRoute;
        bool qualityProbePending, activeQualityRunning;
        int qualityGeneration;

        bool QualityReady {
            get{return !busy&&!exiting&&connectedId!=null&&session.Active&&osAppliedReceipt&&clientReadyReceipt;}
        }
        bool SameQualitySession(int generation){
            return !IsDisposed&&!Disposing&&generation==qualityGeneration&&QualityReady&&qualitySession==connectedId;
        }
        void BuildGatewayQuality(TableLayoutPanel fields) {
            gatewayQuality.Text="网关往返（双向探测） · 未连接";
            activeQuality.Text="主动测试：未开始";
            AddWide(fields,gatewayQuality);
            activeQualityButton=Button("主动测10次",async ()=>await RunGatewayQualityTest());
            activeQualityButton.Name="TestGatewayQuality";
            activeQualityButton.Enabled=false;
            activeQualityButton.Anchor=AnchorStyles.Left;
            AddWide(fields,activeQualityButton);
            AddWide(fields,activeQuality);
            AddWide(fields,Note("目标：自有隧道网关 10.66.0.1。RTT波动和往返探测丢包不是外层单向数据丢包。"));
            AddWide(fields,Note("原生首发损失上界目前仅 Auto 提供上行估算；下行暂无独立样本。"));
        }
        void ResetGatewayQuality() {
            qualityGeneration++;
            gatewayWindow.Clear();qualityRoute=null;qualitySession=null;activeQualityRunning=false;
            nextQualityProbe=DateTime.MinValue;
            gatewayQuality.Text="网关往返（双向探测） · 未连接";
            activeQuality.Text="主动测试：未开始";
            if(activeQualityButton!=null)activeQualityButton.Enabled=false;
        }
        async Task<Tuple<string,GatewayProbeSample>> ReadGatewayQuality() {
            qualityProbePending=true;
            string wal=store.InRoot("data/network-state.json.n4-owned-wal");
            try {
                // Ordinary OS route verification and echo, not a transport
                // probe or a route modification. No UI thread blocking.
                return await Task.Run(()=>{
                    string route=GatewayProbe.RouteIdentity(wal);
                    if(route==null)return Tuple.Create<string,GatewayProbeSample>(null,null);
                    GatewayProbeSample sample=GatewayProbe.Measure(GatewayProbe.ManagedGateway);
                    if(GatewayProbe.RouteIdentity(wal)!=route)return Tuple.Create<string,GatewayProbeSample>(null,null);
                    return Tuple.Create(route,sample);
                });
            }catch(Exception){return Tuple.Create<string,GatewayProbeSample>(null,null);}
            finally{qualityProbePending=false;}
        }
        void DisplayGatewayQuality(Tuple<string,GatewayProbeSample> result) {
            if(result.Item1==null||result.Item2==null){
                gatewayWindow.Clear();qualityRoute=null;
                gatewayQuality.Text="网关往返（双向探测） · 路由或探测不可用";
                return;
            }
            if(qualityRoute!=result.Item1){gatewayWindow.Clear();qualityRoute=result.Item1;}
            gatewayWindow.Add(result.Item2);
            gatewayQuality.Text="网关往返（最近"+gatewayWindow.Count+"次） · "+gatewayWindow.FormatSummary();
        }
        async void TickGatewayQuality() {
            if(activeQualityButton==null||IsDisposed||Disposing)return;
            if(!QualityReady){
                if(qualitySession!=null)ResetGatewayQuality();
                else activeQualityButton.Enabled=false;
                return;
            }
            if(qualitySession!=connectedId){
                ResetGatewayQuality();qualitySession=connectedId;
                gatewayQuality.Text="网关往返（双向探测） · 等待样本";
            }
            activeQualityButton.Enabled=!activeQualityRunning;
            if(activeQualityRunning||qualityProbePending||DateTime.UtcNow<nextQualityProbe)return;
            nextQualityProbe=DateTime.UtcNow.AddSeconds(5);
            int generation=qualityGeneration;
            var sample=await ReadGatewayQuality();
            if(SameQualitySession(generation))DisplayGatewayQuality(sample);
        }
        async Task RunGatewayQualityTest() {
            if(!QualityReady||activeQualityRunning)return;
            int generation=qualityGeneration;
            activeQualityRunning=true;activeQualityButton.Enabled=false;
            activeQuality.Text="主动测试：准备中";
            var window=new GatewayProbeWindow(10);
            string route=null;
            try {
                // One outstanding OS echo at a time across automatic and
                // manual diagnostics. Do not use a periodic tick as the
                // scheduler for a user-requested test.
                for(int i=0;i<10;i++){
                    while(qualityProbePending&&SameQualitySession(generation))await Task.Delay(50);
                    if(!SameQualitySession(generation))return;
                    var result=await ReadGatewayQuality();
                    if(!SameQualitySession(generation))return;
                    DisplayGatewayQuality(result);
                    if(result.Item1==null||result.Item2==null){activeQuality.Text="主动测试：网关路径不可测";return;}
                    if(route!=null&&result.Item1!=route){activeQuality.Text="主动测试：路径已变化，请重测";return;}
                    route=result.Item1;
                    window.Add(result.Item2);
                    activeQuality.Text="主动测试："+window.Count+"/10 · "+window.FormatSummary();
                    if(i<9)await Task.Delay(1000);
                }
                if(SameQualitySession(generation))activeQuality.Text="主动测试完成 · "+window.FormatSummary();
            }finally{
                if(!IsDisposed&&!Disposing&&generation==qualityGeneration){
                    activeQualityRunning=false;activeQualityButton.Enabled=QualityReady;
                    nextQualityProbe=DateTime.UtcNow.AddSeconds(5);
                }
            }
        }
    }
}
