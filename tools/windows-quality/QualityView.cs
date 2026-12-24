using System;
using System.Drawing;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace Wbd.Gui {
    public sealed partial class MainForm {
        readonly GatewayProbeWindow gatewayWindow=new GatewayProbeWindow(20);
        readonly GatewayProbeWindow activeWindow=new GatewayProbeWindow(10);
        readonly Label gatewayQuality=new Label {Name="GatewayQuality",AutoSize=true,ForeColor=Color.FromArgb(37,99,235)};
        readonly Label activeQuality=new Label {Name="ActiveGatewayQuality",AutoSize=true,ForeColor=Color.FromArgb(71,85,105)};
        Button activeQualityButton;
        DateTime nextQualityProbe=DateTime.MinValue;
        string qualitySession, qualityRoute;
        bool qualityProbePending;
        int activeRemaining, qualityGeneration;

        bool QualityReady {
            get{return !busy&&!exiting&&connectedId!=null&&session.Active&&osAppliedReceipt&&clientReadyReceipt;}
        }
        void BuildGatewayQuality(TableLayoutPanel fields) {
            gatewayQuality.Text="网关往返（双向探测） · 未连接";
            activeQuality.Text="主动测试：未开始";
            AddWide(fields,gatewayQuality);
            activeQualityButton=Button("主动测10次",()=>{
                if(!QualityReady)return;
                activeWindow.Clear();activeRemaining=10;nextQualityProbe=DateTime.MinValue;
                activeQuality.Text="主动测试：准备中";
                activeQualityButton.Enabled=false;
            });
            activeQualityButton.Name="TestGatewayQuality";
            activeQualityButton.Enabled=false;
            var row=new FlowLayoutPanel{AutoSize=true,Dock=DockStyle.Fill,Margin=Padding.Empty};
            row.Controls.Add(activeQualityButton);
            AddWide(fields,row);
            AddWide(fields,activeQuality);
            AddWide(fields,Note("目标：自有隧道网关 10.66.0.1。RTT波动和往返探测丢包不是外层单向数据丢包。"));
            AddWide(fields,Note("原生首发损失上界目前仅 Auto 提供上行估算；下行暂无独立样本。"));
        }
        void ResetGatewayQuality() {
            qualityGeneration++;
            gatewayWindow.Clear();activeWindow.Clear();
            qualityRoute=null;qualitySession=null;activeRemaining=0;
            nextQualityProbe=DateTime.MinValue;
            gatewayQuality.Text="网关往返（双向探测） · 未连接";
            activeQuality.Text="主动测试：未开始";
            if(activeQualityButton!=null)activeQualityButton.Enabled=false;
        }
        async void TickGatewayQuality(){
            if(activeQualityButton==null||IsDisposed||Disposing)return;
            if(!QualityReady){
                if(qualitySession!=null||activeRemaining!=0)ResetGatewayQuality();
                else activeQualityButton.Enabled=false;
                return;
            }
            if(qualitySession!=connectedId){
                ResetGatewayQuality();qualitySession=connectedId;
                gatewayQuality.Text="网关往返（双向探测） · 等待样本";
            }
            activeQualityButton.Enabled=activeRemaining==0;
            if(qualityProbePending||DateTime.UtcNow<nextQualityProbe)return;
            qualityProbePending=true;
            int generation=qualityGeneration;
            bool active=activeRemaining>0;
            string wal=store.InRoot("data/network-state.json.n4-owned-wal");
            try {
                // Nothing blocks the UI thread. Check the OS route before
                // and after each ordinary echo; never inject or force a route.
                var result=await Task.Run(()=>{
                    string route=GatewayProbe.RouteIdentity(wal);
                    if(route==null)return Tuple.Create<string,GatewayProbeSample>(null,null);
                    GatewayProbeSample sample=GatewayProbe.Measure(GatewayProbe.ManagedGateway);
                    if(GatewayProbe.RouteIdentity(wal)!=route)return Tuple.Create<string,GatewayProbeSample>(null,null);
                    return Tuple.Create(route,sample);
                });
                if(IsDisposed||Disposing||generation!=qualityGeneration||!QualityReady||qualitySession!=connectedId)return;
                if(result.Item1==null||result.Item2==null){
                    gatewayWindow.Clear();qualityRoute=null;
                    gatewayQuality.Text="网关往返（双向探测） · 路由或探测不可用";
                    if(activeRemaining>0){
                        activeRemaining=0;activeWindow.Clear();
                        activeQuality.Text="主动测试：网关路径不可测";
                    }
                }else{
                    if(qualityRoute!=result.Item1){
                        gatewayWindow.Clear();
                        if(qualityRoute!=null&&activeRemaining>0){
                            activeRemaining=0;activeWindow.Clear();activeQuality.Text="主动测试：路径已变化，请重测";
                        }
                        qualityRoute=result.Item1;
                    }
                    gatewayWindow.Add(result.Item2);
                    gatewayQuality.Text="网关往返（最近"+gatewayWindow.Count+"次） · "+gatewayWindow.FormatSummary();
                    if(active&&activeRemaining>0){
                        activeWindow.Add(result.Item2);activeRemaining--;
                        activeQuality.Text="主动测试："+activeWindow.Count+"/10 · "+activeWindow.FormatSummary();
                        if(activeRemaining==0)activeQuality.Text="主动测试完成 · "+activeWindow.FormatSummary();
                    }
                }
            }catch(Exception){
                if(!IsDisposed&&!Disposing&&generation==qualityGeneration){
                    gatewayWindow.Clear();activeRemaining=0;
                    gatewayQuality.Text="网关往返（双向探测） · 暂不可测";
                    activeQuality.Text="主动测试：暂不可测";
                }
            }finally{
                qualityProbePending=false;
                nextQualityProbe=DateTime.UtcNow.AddSeconds(activeRemaining>0?(active?1:0):5);
                if(!IsDisposed&&!Disposing)activeQualityButton.Enabled=QualityReady&&activeRemaining==0;
            }
        }
    }
}
