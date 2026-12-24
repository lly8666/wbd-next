using System;
using System.Collections.Generic;
using System.IO;
using System.Linq;
using System.Net;
using System.Reflection;
using System.Threading.Tasks;
using System.Windows.Forms;
using Wbd.Gui;

static class QualityFixture {
    static int checks;
    static IEnumerable<Control> All(Control control){
        yield return control;
        foreach(Control child in control.Controls)foreach(Control nested in All(child))yield return nested;
    }
    static void Check(bool b,string name){if(!b){Console.Error.WriteLine("FAIL "+name);throw new InvalidOperationException(name);}checks++;Console.WriteLine("PASS "+name);}
    sealed class Session:IClientSession {
        public bool Active {get;set;}
        public event Action<string> Line {add{} remove{}}
        public Task<Dictionary<string,object>> ValidateAsync(string path){return Task.FromResult(new Dictionary<string,object>());}
        public Task StartAsync(string path){return Task.CompletedTask;}
        public Task StopAsync(){return Task.CompletedTask;}
        public void Dispose(){}
    }
    [STAThread] static int Main(string[] args) {
        try {
            var w=new GatewayProbeWindow(4);
            Check(!w.LossPercent.HasValue&&!w.MedianMs.HasValue&&!w.VariationMs.HasValue,"empty sample remains unmeasured");
            w.Add(null);Check(w.Count==0,"local API errors are not inferred losses");
            w.Add(new GatewayProbeSample(true,0));Check(w.MedianMs==0&&w.LossPercent==0&&w.VariationMs==null,"valid zero RTT");
            w.Add(new GatewayProbeSample(true,20));w.Add(new GatewayProbeSample(false,0));
            w.Add(new GatewayProbeSample(true,40));
            Check(w.MedianMs==20&&w.P95Ms==40&&w.LossPercent==25&&w.VariationMs==20,"RTT, loss, percentile and timeout-separated variation");
            w.Add(new GatewayProbeSample(true,60));
            Check(w.Count==4&&w.MedianMs==40&&w.LossPercent==25&&w.VariationMs==20,"bounded rolling window");
            w.Clear();w.Add(new GatewayProbeSample(false,0));
            Check(w.LossPercent==100&&!w.MedianMs.HasValue&&!w.P95Ms.HasValue,"all echo timeouts");
            Check(GatewayProbe.RouteIdentity(Path.Combine(args[0],"no-wal"))==null,"no owned route: no automatic probe");
            var ping=GatewayProbe.Measure(IPAddress.Loopback,1200);
            Check(ping!=null&&ping.Received&&ping.Milliseconds>=0,"actual Windows ICMP IPv4 loopback");
            Application.EnableVisualStyles();
            var fake=new Session();
            var form=new MainForm(new PortableStore(args[0]),fake,()=>new DependencyState());
            int outcome=1;
            form.Shown+=async (sender,e)=>{
              try {
                // Exercise actual Windows Forms message dispatch; do not
                // nest Application.DoEvents during control creation/teardown.
                await Task.Delay(200);
                var tabs=All(form).OfType<TabControl>().Single();
                tabs.SelectedTab=tabs.TabPages.Cast<TabPage>().Single(t=>t.Text=="传输");
                await Task.Delay(200);
                var label=form.Controls.Find("GatewayQuality",true).OfType<Label>().Single();
                var button=form.Controls.Find("TestGatewayQuality",true).OfType<Button>().Single();
                Check(label.Text.Contains("未连接")&&!button.Enabled,"actual GUI idle state and active button");
                foreach(var mode in new[]{"off","applied-medium","applied-strong","applied-maximum"}) {
                    Check(form.ApplyQualityLine("WBD_CLIENT_QUALITY_V2 rtt_ms=unknown loss_pct=unknown tx_ipv4=10 rx_ipv4=7 fec_c2s="+mode+" fec_s2c=unknown quality_source=none"),"ordinary GUI status "+mode);
                    Check(form.QualityText.Contains("RTT：未知")&&form.QualityText.Contains("首发损失上界：未知"),"no fabricated outer quality "+mode);
                }
                form.ApplyQualityLine("WBD_CLIENT_QUALITY_V2 rtt_ms=120 loss_pct=10.0 tx_ipv4=200 rx_ipv4=300 fec_c2s=applied-strong fec_s2c=unknown quality_source=authenticated-lowrate-quality");
                Check(form.QualityText.Contains("约120ms")&&form.QualityText.Contains("10.0%"),"existing Auto estimate unchanged");
                // Fake lifecycle, actual WinForms timer and controls; no
                // special native engine or actual tunnel is started.
                typeof(MainForm).GetField("connectedId",BindingFlags.Instance|BindingFlags.NonPublic).SetValue(form,"fixture");
                fake.Active=true;
                form.ApplyActivationReceiptLine("WBD_WINDOWS_OS_APPLIED");
                form.ApplyActivationReceiptLine("WBD_WINDOWS_CLIENT_READY");
                DateTime deadline=DateTime.UtcNow.AddSeconds(5);
                while(!label.Text.Contains("不可用")&&DateTime.UtcNow<deadline)await Task.Delay(50);
                Check(label.Text.Contains("不可用")&&button.Enabled,"ready form has actual active diagnostic entry; missing route reported unknown");
                var scroll=All(tabs.SelectedTab).OfType<Panel>().First(p=>p.AutoScroll);
                scroll.ScrollControlIntoView(button);
                await Task.Delay(200);
                Check(button.Visible&&button.CanSelect,"active diagnostic button is visible and selectable");
                var active=form.Controls.Find("ActiveGatewayQuality",true).OfType<Label>().Single();
                button.PerformClick();
                Check(active.Text.Contains("准备中")||active.Text.Contains("不可测"),"click starts active diagnostics");
                deadline=DateTime.UtcNow.AddSeconds(5);
                while(!active.Text.Contains("不可测")&&DateTime.UtcNow<deadline)await Task.Delay(50);
                Check(active.Text.Contains("不可测"),"real active button reports absent path without invented loss");
                fake.Active=false;
                deadline=DateTime.UtcNow.AddSeconds(5);
                while(!label.Text.Contains("未连接")&&DateTime.UtcNow<deadline)await Task.Delay(50);
                Check(!button.Enabled&&label.Text.Contains("未连接"),"disconnect clears window and disables active test");
                outcome=0;
              }catch(Exception error){Console.Error.WriteLine(error);}
              finally {
                fake.Active=false;
                await Task.Delay(200);
                form.Close();
              }
            };
            Application.Run(form);
            if(outcome!=0)return outcome;
            Check(form.IsDisposed,"normal WinForms close after diagnostics");
            Console.WriteLine("H3153_QUALITY_PASS "+checks);return 0;
        }catch(Exception e){Console.Error.WriteLine(e);return 1;}
    }
}
