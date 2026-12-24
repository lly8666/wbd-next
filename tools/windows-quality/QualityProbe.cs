using System;
using System.Collections.Generic;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Net;
using System.Net.NetworkInformation;
using System.Runtime.InteropServices;
using System.Web.Script.Serialization;

namespace Wbd.Gui {
    // Ordinary OS ICMP diagnostics. Not WBD outer packet telemetry.
    public sealed class GatewayProbeSample {
        public readonly bool Received;
        public readonly long Milliseconds;
        public GatewayProbeSample(bool received,long milliseconds) {
            Received=received; Milliseconds=milliseconds;
        }
    }

    public sealed class GatewayProbeWindow {
        readonly Queue<GatewayProbeSample> samples=new Queue<GatewayProbeSample>();
        readonly int capacity;
        public GatewayProbeWindow(int capacity=20){if(capacity<1)throw new ArgumentOutOfRangeException("capacity");this.capacity=capacity;}
        public int Count { get{return samples.Count;} }
        public int Received { get{return samples.Count(x=>x.Received);} }
        public void Clear(){samples.Clear();}
        public void Add(GatewayProbeSample sample){
            if(sample==null)return;
            if(samples.Count==capacity)samples.Dequeue();
            samples.Enqueue(sample);
        }
        public double? LossPercent{get{return Count==0?(double?)null:100.0*(Count-Received)/Count;}}
        public double? MedianMs {
            get {
                var x=samples.Where(s=>s.Received).Select(s=>s.Milliseconds).OrderBy(v=>v).ToArray();
                if(x.Length==0)return null;
                return x.Length%2==1?x[x.Length/2]:(x[x.Length/2-1]+(double)x[x.Length/2])/2;
            }
        }
        public long? P95Ms {
            get {
                var x=samples.Where(s=>s.Received).Select(s=>s.Milliseconds).OrderBy(v=>v).ToArray();
                return x.Length==0?(long?)null:x[(int)Math.Ceiling(x.Length*0.95)-1];
            }
        }
        // Mean absolute RTT change for adjacent successful observations.
        // A timeout breaks adjacency. This is not one-way IP delay variation.
        public double? VariationMs {
            get {
                long? previous=null;double sum=0;int count=0;
                foreach(var sample in samples) {
                    if(!sample.Received){previous=null;continue;}
                    if(previous.HasValue){sum+=Math.Abs((double)sample.Milliseconds-previous.Value);count++;}
                    previous=sample.Milliseconds;
                }
                return count==0?(double?)null:sum/count;
            }
        }
        static string Format(double? v,string suffix){return v.HasValue?v.Value.ToString("0.0",CultureInfo.InvariantCulture)+suffix:"未测";}
        public string FormatSummary(){
            return "RTT "+Format(MedianMs," ms")+" · P95 "+(P95Ms.HasValue?P95Ms.Value.ToString(CultureInfo.InvariantCulture)+" ms":"未测")+
                " · RTT波动 "+Format(VariationMs," ms")+" · 探测丢包 "+Format(LossPercent,"%")+" ("+Received+"/"+Count+")";
        }
    }

    public static class GatewayProbe {
        public static readonly IPAddress ManagedGateway=IPAddress.Parse("10.66.0.1");
        [DllImport("iphlpapi.dll")]
        static extern uint GetBestInterface(uint destination,out uint bestInterface);
        // Read the active journal only to identify the currently selected
        // WBD virtual adapter. This code never grants Ready or mutates it.
        public static string RouteIdentity(string journal) {
            try {
                var serializer=new JavaScriptSerializer();
                var envelope=serializer.DeserializeObject(File.ReadAllText(journal)) as Dictionary<string,object>;
                if(envelope==null)return null;
                var data=envelope["data"] as Dictionary<string,object>;
                if(data==null||Convert.ToString(data["phase"])!="active")return null;
                var identity=data["identity"] as Dictionary<string,object>;
                if(identity==null)return null;
                uint expected=Convert.ToUInt32(identity["wintun_index"],CultureInfo.InvariantCulture);
                Guid guid;
                if(expected==0||!Guid.TryParse(Convert.ToString(identity["wintun_guid"]),out guid))return null;
                uint observed;
                if(GetBestInterface(BitConverter.ToUInt32(ManagedGateway.GetAddressBytes(),0),out observed)!=0||observed!=expected)return null;
                foreach(var nic in NetworkInterface.GetAllNetworkInterfaces()) {
                    Guid live;
                    if(Guid.TryParse(nic.Id,out live)&&live==guid&&nic.OperationalStatus==OperationalStatus.Up) {
                        var v4=nic.GetIPProperties().GetIPv4Properties();
                        if(v4!=null&&v4.Index==(int)expected)
                            return guid.ToString("D")+":"+string.Join(",",((System.Collections.IEnumerable)identity["generation"]).Cast<object>().Select(x=>Convert.ToString(x,CultureInfo.InvariantCulture)));
                    }
                }
            } catch { /* unavailable diagnostic route, not packet loss */ }
            return null;
        }
        public static GatewayProbeSample Measure(IPAddress destination,int timeout=1200) {
            try {
                using(var ping=new Ping()) {
                    var reply=ping.Send(destination,timeout);
                    if(reply.Status==IPStatus.Success)return new GatewayProbeSample(true,reply.RoundtripTime);
                    // Normal timeout and destination reachability failure are
                    // failed echo attempts; local API errors remain unmeasured.
                    switch(reply.Status){
                    case IPStatus.TimedOut:
                    case IPStatus.DestinationHostUnreachable:
                    case IPStatus.DestinationNetworkUnreachable:
                    case IPStatus.DestinationProtocolUnreachable:
                    case IPStatus.DestinationPortUnreachable:
                        return new GatewayProbeSample(false,0);
                    default:return null;
                    }
                }
            }catch(PingException){return null;}
        }
    }
}
