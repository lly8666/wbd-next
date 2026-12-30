using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Globalization;
using System.Linq;
using System.Web.Script.Serialization;
using System.Windows.Forms;

namespace Wbd.Gui {
    // The Rust owner publishes an authenticated, direction-scoped summary;
    // this control only renders it. It does not infer loss from application
    // counters or generate probes, and never treats missing samples as zero.
    internal sealed class OuterQualityView : TableLayoutPanel {
        const string Prefix = "WBD_CLIENT_OUTER_QUALITY_V1 ";
        const ulong StaleMs = 90000;
        static readonly int[] Minutes = {5,30,60};
        readonly Label title;
        readonly Label[,] cells = new Label[3,5];
        readonly JavaScriptSerializer json = new JavaScriptSerializer { MaxJsonLength=4096, RecursionLimit=8 };
        readonly Queue<ulong> retired = new Queue<ulong>();
        bool connected, have;
        ulong generation, mono, age;
        long receivedAt;
        ulong displayedSecond=ulong.MaxValue;
        string[,] rendered;

        internal OuterQualityView() {
            Name="OuterQualityPanel";
            Dock=DockStyle.Top; AutoSize=true; AutoSizeMode=AutoSizeMode.GrowAndShrink;
            ColumnCount=5; RowCount=5; Padding=new Padding(9,5,9,7);
            Margin=new Padding(0,0,0,6); BackColor=Color.FromArgb(242,248,248);
            foreach(float width in new[]{24f,22f,22f,16f,16f})
                ColumnStyles.Add(new ColumnStyle(SizeType.Percent,width));
            for(int i=0;i<5;i++) RowStyles.Add(new RowStyle(SizeType.AutoSize));
            title=Cell("OuterQualityTitle","外层线路质量 · 未连接",true);
            Controls.Add(title,0,0); SetColumnSpan(title,5);
            string[] headers={"时间范围","上行丢包","下行丢包","RTT P50","RTT P95"};
            for(int j=0;j<5;j++) Controls.Add(Cell("OuterQualityHead"+j,headers[j],true),j,1);
            for(int i=0;i<3;i++) for(int j=0;j<5;j++){
                cells[i,j]=Cell("OuterQuality"+Minutes[i]+"_"+j,"",false);
                Controls.Add(cells[i,j],j,i+2);
            }
            Reset(false);
        }
        static Label Cell(string name,string text,bool bold) {
            return new Label {Name=name,Text=text,AutoSize=true,Anchor=AnchorStyles.Left|AnchorStyles.Top,
                Margin=new Padding(2,3,2,3),ForeColor=Color.FromArgb(30,67,76),
                Font=new Font("Microsoft YaHei UI",9f,bold?FontStyle.Bold:FontStyle.Regular)};
        }
        internal string TextReceipt {
            get {
                var parts=new List<string>{title.Text};
                for(int i=0;i<3;i++)for(int j=0;j<5;j++)parts.Add(cells[i,j].Text);
                return String.Join(" | ",parts);
            }
        }
        void UnknownRows() {
            for(int i=0;i<3;i++){
                cells[i,0].Text=Minutes[i]+"分钟";
                for(int j=1;j<5;j++) cells[i,j].Text="未知";
            }
        }
        internal void Reset(bool active) {
            connected=active;have=false;generation=mono=age=0;receivedAt=0;
            retired.Clear();rendered=null;displayedSecond=ulong.MaxValue;
            title.Text=active?"外层线路质量 · 连接后正在采样":"外层线路质量 · 未连接";
            UnknownRows();
        }
        // All values are bounded numeric JSON, not display strings supplied by
        // a remote peer. Loss basis points: 1 bp = .01%; null means unavailable.
        static bool UInt(Dictionary<string,object> row,string key,out ulong n) {
            n=0;object value;
            if(!row.TryGetValue(key,out value)||value==null||value is bool||value is string)return false;
            return UInt64.TryParse(Convert.ToString(value,CultureInfo.InvariantCulture),
                NumberStyles.None,CultureInfo.InvariantCulture,out n);
        }
        static bool NullableUInt(Dictionary<string,object> row,string key,ulong bound,out ulong? n) {
            n=null;object value;ulong parsed;
            if(!row.TryGetValue(key,out value))return false;
            if(value==null)return true;
            if(!UInt(row,key,out parsed)||parsed>bound)return false;
            n=parsed;return true;
        }
        static string Loss(ulong? bp,ulong count) {
            if(!bp.HasValue||count<8)return "未知";
            return (bp.Value/100.0).ToString("F2",CultureInfo.InvariantCulture)+"%"+
                (count<100?"（样本少）":"");
        }
        static string Rtt(ulong? ms,ulong count) {
            if(!ms.HasValue||count==0)return "未知";
            return (ms.Value==0?"<1":ms.Value.ToString(CultureInfo.InvariantCulture))+"ms"+
                (count<100?"（样本少）":"");
        }
        static string Coverage(ulong ms) {
            return ms<60000?((ms+500)/1000).ToString(CultureInfo.InvariantCulture)+"秒":
                (ms/60000.0).ToString("0.#",CultureInfo.InvariantCulture)+"分";
        }
        internal bool ApplyLine(string line) {
            if(line==null||!line.StartsWith(Prefix,StringComparison.Ordinal))return false;
            // Consume this private control event even if malformed or the
            // owning GUI is disconnecting; do not pollute the activity log.
            if(!connected||line.Length>4096)return true;
            try {
                var frame=json.DeserializeObject(line.Substring(Prefix.Length)) as Dictionary<string,object>;
                ulong id,stamp,initialAge;
                object list;
                if(frame==null||!UInt(frame,"session",out id)||!UInt(frame,"mono_ms",out stamp)||
                    !UInt(frame,"age_ms",out initialAge)||!frame.TryGetValue("windows",out list))return true;
                var windows=list as System.Collections.IList;
                if(windows==null||windows.Count!=3)return true;
                if(have && ((id==generation && stamp<=mono)||retired.Contains(id)))return true;
                var next=new string[3,5];var seen=new bool[3];
                foreach(object item in windows) {
                    var row=item as Dictionary<string,object>;
                    ulong minutes,coverage,up,down,samples;ulong? upbp,downbp,p50,p95;object partial;
                    if(row==null||!UInt(row,"minutes",out minutes)||minutes>60||
                        !UInt(row,"coverage_ms",out coverage)||coverage>minutes*60000||
                        !row.TryGetValue("partial",out partial)||!(partial is bool)||
                        !UInt(row,"up_sent",out up)||!UInt(row,"down_sent",out down)||
                        !UInt(row,"rtt_samples",out samples)||
                        !NullableUInt(row,"up_loss_bp",10000,out upbp)||
                        !NullableUInt(row,"down_loss_bp",10000,out downbp)||
                        !NullableUInt(row,"rtt_p50_ms",60000,out p50)||
                        !NullableUInt(row,"rtt_p95_ms",60000,out p95)||
                        (p50.HasValue&&p95.HasValue&&p50.Value>p95.Value))return true;
                    int i=Array.IndexOf(Minutes,(int)minutes);
                    if(i<0||seen[i])return true;seen[i]=true;
                    next[i,0]=minutes+"分钟"+((bool)partial?"（"+Coverage(coverage)+"）":"");
                    next[i,1]=Loss(upbp,up);next[i,2]=Loss(downbp,down);
                    next[i,3]=Rtt(p50,samples);next[i,4]=Rtt(p95,samples);
                }
                if(seen.Any(x=>!x))return true;
                if(have&&id!=generation){
                    if(retired.Count>=8)retired.Dequeue();retired.Enqueue(generation);
                }
                have=true;generation=id;mono=stamp;age=initialAge;
                receivedAt=Stopwatch.GetTimestamp();rendered=next;displayedSecond=ulong.MaxValue;
                Tick();
            }catch(ArgumentException){}catch(InvalidOperationException){}catch(OverflowException){}catch(FormatException){}
            return true;
        }
        internal void Tick() {
            if(!connected||!have)return;
            ulong elapsed=(ulong)Math.Max(0,(Stopwatch.GetTimestamp()-receivedAt)*1000.0/Stopwatch.Frequency);
            ulong ms=age>UInt64.MaxValue-elapsed?UInt64.MaxValue:age+elapsed;
            ulong second=ms/1000;
            if(second==displayedSecond)return;displayedSecond=second;
            title.Text=ms>=StaleMs
                ?"外层线路质量 · 数据较旧 · "+second.ToString(CultureInfo.InvariantCulture)+" 秒未更新"
                :"外层线路质量 · 约值 · 更新于 "+second.ToString(CultureInfo.InvariantCulture)+" 秒前";
            for(int i=0;i<3;i++)for(int j=0;j<5;j++)cells[i,j].Text=rendered[i,j];
        }
    }
}
