// The original WBD WinForms button and non-mock ClientSession are the only
// owner of this CI client's Go/Rust signed Windows network process.
using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.IO;
using System.Net;
using System.Net.Sockets;
using System.Linq;
using System.Reflection;
using System.Text.RegularExpressions;
using System.Threading;
using System.Threading.Tasks;
using System.Windows.Forms;
using Wbd.Gui;
public static class H2962GuiReal {
 static volatile bool ready,applied,ownedStop;
 static volatile int inner;
 static readonly bool outerGui=Environment.GetEnvironmentVariable("WBD_M0_OUTER_GUI_LIVE")=="1";
 static string exitStage="setup";
 static void Need(bool yes,string text){if(!yes)throw new IOException(text);}
 static void Tick(){Application.DoEvents();Thread.Sleep(25);}
 static IEnumerable<Control> Children(Control c){
  foreach(Control x in c.Controls){yield return x;foreach(var y in Children(x))yield return y;}
 }
 static void Click(MainForm f,string text){
  var b=Children(f).OfType<Button>().FirstOrDefault(x=>x.Text==text);
  Need(b!=null,"real GUI button absent: "+text);
  Need(b.Enabled,"real GUI button disabled at click: "+text);
  b.PerformClick();
 }
 static string SelectedChoice(MainForm f,params string[] values){
  var box=Children(f).OfType<ComboBox>().Single(x=>x.Items.Count==values.Length &&
   x.Items.OfType<Choice>().Select(c=>c.Value).SequenceEqual(values));
  Need(box.DropDownStyle==ComboBoxStyle.DropDownList,"QoS selector is not a real drop-down");
  var item=box.SelectedItem as Choice;
  return item==null?null:item.Value;
 }
 static bool ButtonReady(MainForm f,string text){
  var b=Children(f).OfType<Button>().FirstOrDefault(x=>x.Text==text);
  Need(b!=null,"real GUI button absent: "+text);
  return b.Enabled;
 }
 static Label StatusLabel(MainForm f,string field){
  var obj=typeof(MainForm).GetField(field,
   BindingFlags.NonPublic|BindingFlags.Instance);
  Need(obj!=null,"real GUI read-only field absent");
  return (Label)obj.GetValue(f);
 }
 static string Label(MainForm f,string field){return StatusLabel(f,field).Text;}
 static void Lines(string raw){
  if(raw==null)return;
  if(raw=="WBD_WINDOWS_CLIENT_READY")ready=true;
  if(raw=="WBD_WINDOWS_OS_APPLIED")applied=true;
  if(ClientSession.IsOwnedNativeStop(raw))ownedStop=true;
  var m=Regex.Match(raw,@"^WBD_WINDOWS_INNER_OS_MTU_APPLIED_V1\s+");
  if(m.Success && raw.Contains("outer_config=1460")){
   var a=Regex.Match(raw,@"\bplanned=(\d+)\b");var b=Regex.Match(raw,@"\bapplied=(\d+)\b");
   if(a.Success && b.Success && a.Groups[1].Value==b.Groups[1].Value)inner=int.Parse(a.Groups[1].Value);
  }
  if(raw.IndexOf("password",StringComparison.OrdinalIgnoreCase)>=0 ||
     raw.IndexOf("route-key",StringComparison.OrdinalIgnoreCase)>=0)return;
  Console.WriteLine(raw);Console.Out.Flush();
 }
 [STAThread]public static int Main(string[] argv){
  Application.EnableVisualStyles();
  Application.SetCompatibleTextRenderingDefault(false);
  // Use the actual outer WinForms message loop. Standalone DoEvents can
  // uninstall the synchronization context between direct async UI actions.
  int result=1;
  using(var launch=new System.Windows.Forms.Timer{Interval=1}){
   launch.Tick+=(sender,e)=>{
    launch.Stop();
    try{result=RunScene(argv);}finally{Application.ExitThread();}
   };
   launch.Start();
   Application.Run();
  }
  return result;
 }
 static int RunScene(string[] argv){
  MainForm form=null;ClientSession client=null;
  try{
   Need(argv.Length==2,"portable root and seed required");
   var store=new PortableStore(Path.GetFullPath(argv[0]));
   var seed=store.Json.Deserialize<Dictionary<string,object>>(PortableStore.ReadBounded(argv[1]));
   var profile=store.Book.Profiles[0];store.ImportValues(profile,seed);store.Save();
   Need(Convert.ToInt32(profile.Values["mtu"])==1460,"outer default");
   client=new ClientSession(store);client.Line+=Lines;
   form=new MainForm(store,client,()=>Dependencies.Detect(store));form.Show();Tick();
   string padding=outerGui?Environment.GetEnvironmentVariable("WBD_OUTER_PADDING_MODE"):"off";
   if(String.IsNullOrEmpty(padding))padding="off";
   string endpoint=Convert.ToString(profile.Values["server-ip"]);
   string dnsEndpoint=outerGui?Environment.GetEnvironmentVariable("WBD_M0_OUTER_GUI_AAAA"):null;
   bool dnsDisplayed=false;
   string clientPriority=Environment.GetEnvironmentVariable("WBD_CLIENT_PRIORITY");
   string packetScheduler=Environment.GetEnvironmentVariable("WBD_PACKET_SCHEDULER");
   bool checkQoS=!String.IsNullOrEmpty(clientPriority)||!String.IsNullOrEmpty(packetScheduler);
   if(checkQoS){
    exitStage="qos_save";
    if(String.IsNullOrEmpty(clientPriority))clientPriority="normal";
    if(String.IsNullOrEmpty(packetScheduler))packetScheduler="flow-fair";
    Need(clientPriority=="low"||clientPriority=="normal"||clientPriority=="high","invalid fixture client priority");
    Need(packetScheduler=="flow-fair"||packetScheduler=="small-strict","invalid fixture scheduler");
    form.SetEditor("client-priority",clientPriority);
    form.SetEditor("packet-scheduler",packetScheduler);
   }
   if(outerGui){
    exitStage="save";
    Need(padding=="off"||padding=="tls"||padding=="flows","unrecognized fixture padding");
    Need(store.Fields.Single(f=>f.Key=="server-ip").Label.Contains("IPv6"),"IPv6 editor absent");
    // Apply the visible ComboBox, not an injected Go argument or seed value.
    form.SetEditor("startup-padding",padding);
    Click(form,"保存配置");Tick();
    var saved=new PortableStore(store.Root).Book.Profiles.Single(p=>p.Id==profile.Id).Values;
    Need(Convert.ToString(saved["startup-padding"])==padding &&
         Convert.ToString(saved["server-ip"])==endpoint &&
         Convert.ToString(saved["server-name"])==Convert.ToString(profile.Values["server-name"]),
         "saved GUI selector/address/TLS name mismatch");
   }
   if(checkQoS){
    if(!outerGui){Click(form,"保存配置");Tick();}
    exitStage="qos_profile_reload";
    string selected=profile.Id;
    // Dispose the original form AND its unused child session. A separate
    // MainForm, PortableStore and ClientSession must use the saved profile
    // to start the real Go process, not the first form's in-memory edits.
    Need(!client.Active,"old GUI unexpectedly started Go before reload");
    form.Dispose();form=null;client=null;
    store=new PortableStore(store.Root);
    profile=store.Book.Profiles.Single(p=>p.Id==selected);
    Need(Convert.ToString(profile.Values["client-priority"])==clientPriority &&
         Convert.ToString(profile.Values["packet-scheduler"])==packetScheduler,
         "QoS selectors did not survive a real GUI save");
    client=new ClientSession(store);client.Line+=Lines;
    form=new MainForm(store,client,()=>Dependencies.Detect(store));form.RefreshProfiles(selected);
    form.Show();Tick();
    Need(SelectedChoice(form,"low","normal","high")==clientPriority &&
         SelectedChoice(form,"flow-fair","small-strict")==packetScheduler,
         "reloaded WinForms selected different QoS values");
    Console.WriteLine("M0_WINDOWS_GUI_QOS_PROFILE_RELOADED client_priority="+clientPriority+" packet_scheduler="+packetScheduler);
   }
   if(outerGui&&!String.IsNullOrEmpty(dnsEndpoint)){
    var state=StatusLabel(form,"state");
    state.TextChanged+=(sender,e)=>{
     if(state.Text.Contains("域名已解析 → "+dnsEndpoint+" ")&&state.Text.Contains("系统尚未 Applied"))
      dnsDisplayed=true;
    };
   }
   string splitDns=Environment.GetEnvironmentVariable("WBD_H3119_DNS");
   bool splitCase=splitDns=="system"||splitDns=="manual";
   if(splitCase){
    Need(Environment.GetEnvironmentVariable("RUNNER_ENVIRONMENT")=="github-hosted"&&
         Environment.GetEnvironmentVariable("GITHUB_WORKFLOW")=="H3119 Windows split DNS live","only owned CI fixture");
    if (splitDns=="system")form.SetEditor("cn-domain-system-dns",true);
    Click(form,"保存配置");Tick();
    var saved=new PortableStore(store.Root);
    Need((bool)saved.Effective(saved.Book.Profiles.Single(x=>x.Id==profile.Id))["cn-domain-system-dns"]==(splitDns=="system"),
        "system/manual choice not saved at the WinForms entry");
   }
   exitStage="check_config";
   store.WriteAtomic("data/h2962-effective.json",store.Json.Serialize(store.Effective(profile)));
   var validate=client.ValidateAsync(store.InRoot("data/h2962-effective.json"));
   var clock=Stopwatch.StartNew();while(!validate.IsCompleted&&clock.ElapsedMilliseconds<25000)Tick();
   Need(validate.IsCompleted,"config timeout");var effective=validate.GetAwaiter().GetResult();
   int proposed=Convert.ToInt32(effective["derived-inner-tun-mtu"]);
   int expected=outerGui?Int32.Parse(Environment.GetEnvironmentVariable("WBD_M0_OUTER_GUI_INNER")):proposed;
   Need(expected>0 && Convert.ToInt32(effective["mtu"])==1460,"derived MTU");
   if(outerGui){
    string family=String.IsNullOrEmpty(dnsEndpoint)?"IPv6":"A-preferred/AAAA-pending";
    Need(Convert.ToString(effective["startup-padding"])==padding &&
         Convert.ToString(effective["server-ip"])==endpoint &&
         Convert.ToString(effective["outer-family"])==family &&
         (family=="IPv6"?proposed==expected:proposed>expected),
         "original Go check-config selector or provisional family/MTU mismatch");
    Console.WriteLine("M0_OUTER_GUI_CHECK_CONFIG_PASS family="+family+" padding="+padding);
   }else if(!checkQoS){Click(form,"保存配置");Tick();}
   if(checkQoS){
    Need(Convert.ToString(effective["client-priority"])==clientPriority &&
         Convert.ToString(effective["packet-scheduler"])==packetScheduler,
         "QoS selectors changed between saved GUI settings and Go --check-config");
    Console.WriteLine("M0_WINDOWS_GUI_QOS_CHECK_CONFIG_PASS client_priority="+clientPriority+" packet_scheduler="+packetScheduler);
   }
   if(splitCase){
    Need(Convert.ToString(effective["cn-domain-system-dns"])==(splitDns=="system"?"true":"false")&&
         Convert.ToString(effective["cn-domain-direct"])=="true"&&
         Convert.ToString(effective["dns.direct"])=="192.0.2.154"&&
         Convert.ToString(effective["dns.tunnel"])=="10.66.0.1",
         "Go --check-config differs from saved WinForms split-DNS settings");
    Console.WriteLine("H3119_WIN_GUI_DNS_CONFIG_SAVED_AND_SENT "+splitDns);
   }
   exitStage="connect";
   Click(form,"连接 / 切换");
   clock.Restart();
   while(clock.ElapsedMilliseconds<90000){
    Tick();
    if(ready&&applied&&inner==expected&&client.Active&&Label(form,"state").Contains("系统 Applied")&&Label(form,"mtuStatus").Contains(expected+"B"))break;
    if(!client.Active&&clock.ElapsedMilliseconds>15000)throw new IOException("real GUI child exited");
   }
   Need(ready&&applied&&inner==expected&&client.Active&&Label(form,"state").Contains("系统 Applied")&&Label(form,"mtuStatus").Contains(expected+"B"),"real GUI apply missing");
   if(outerGui){
    var active=store.Json.Deserialize<Dictionary<string,object>>(PortableStore.ReadBounded(store.InRoot("data/active.json")));
    Need(Convert.ToString(active["startup-padding"])==padding &&
         Convert.ToString(active["server-ip"])==endpoint &&
         Convert.ToString(active["server-name"])==Convert.ToString(profile.Values["server-name"]),
         "active original Go config differs from GUI and check-config");
    Need(String.IsNullOrEmpty(dnsEndpoint)||dnsDisplayed,"IPv6 DNS selection status not shown");
   }
   if(checkQoS){
    var activeQoS=store.Json.Deserialize<Dictionary<string,object>>(PortableStore.ReadBounded(store.InRoot("data/active.json")));
    Need(Convert.ToString(activeQoS["client-priority"])==clientPriority &&
         Convert.ToString(activeQoS["packet-scheduler"])==packetScheduler,
         "QoS selectors changed when the GUI launched the original Go child");
    Console.WriteLine("M0_WINDOWS_GUI_QOS_ACTIVE_CONFIG_MATCH client_priority="+clientPriority+" packet_scheduler="+packetScheduler);
   }
   Console.WriteLine("H2962_REAL_GUI_APPLIED_PASS");Console.Out.Flush();
   exitStage="business";
   var stop=Task.Run(()=>Console.ReadLine());clock.Restart();
   while(!stop.IsCompleted&&clock.ElapsedMilliseconds<220000){Tick();Need(client.Active,"real GUI child died");}
   Need(stop.IsCompleted&&stop.GetAwaiter().GetResult()=="stop","stop request");
   if(Environment.GetEnvironmentVariable("WBD_H3113_GUI_EXIT_CASE")=="1"){
    exitStage="abnormal_child_exit";
    Need(Environment.GetEnvironmentVariable("GITHUB_ACTIONS")=="true" &&
         Environment.GetEnvironmentVariable("RUNNER_ENVIRONMENT")=="github-hosted",
         "only the owned hosted runner child may be stopped");
    var field=typeof(ClientSession).GetField("process",BindingFlags.NonPublic|BindingFlags.Instance);
    var child=(Process)field.GetValue(client);
    Need(Path.GetFullPath(child.StartInfo.FileName)==store.InRoot("wbd-client.exe") &&
         !child.HasExited && ClientSession.HasNetworkResidue(store),"no live owned child + WAL");
    child.Kill();
    clock.Restart();
    while(clock.ElapsedMilliseconds<65000){
     Tick();
     if(!client.Active && Label(form,"state")=="客户端已退出 · 网络已恢复")break;
    }
    Need(!client.Active && !ownedStop && !ClientSession.HasNetworkResidue(store) &&
         Label(form,"state")=="客户端已退出 · 网络已恢复","GUI did not recover actual owned client residue");
    Console.WriteLine("H3113_REAL_GUI_CHILD_EXIT_RESTORED");return 0;
   }
   exitStage="stop";
   Click(form,"断开连接");clock.Restart();
   while(clock.ElapsedMilliseconds<45000){Tick();if(!client.Active&&Label(form,"state")=="未连接")break;}
   Need(!client.Active&&ownedStop&&Label(form,"state")=="未连接"&&!ClientSession.HasNetworkResidue(store),"real GUI owned Stop missing");
   store.WriteAtomic("data/h2962-gui-live.json",store.Json.Serialize(new {result="PASS",original_buttons=true,owned_stop=true,outer=1460,inner=expected,lanes=profile.Values["lanes"],mode=profile.Values["fec.mode"]}));
   if(outerGui)
    store.WriteAtomic("data/outer-gui-live.json",store.Json.Serialize(new {
     result="PASS",original_buttons=true,owned_stop=true,outer_mtu=1460,inner_mtu=expected,
     configured_address=endpoint,aaaa_displayed=dnsDisplayed,
     startup_padding_saved=padding,startup_padding_check_config=padding,startup_padding_active=padding,
     lanes=profile.Values["lanes"],mode=profile.Values["fec.mode"]
    }));
   Console.WriteLine("H2962_REAL_GUI_STOP_PASS");return 0;
  }catch(Exception e){
   if((outerGui||!String.IsNullOrEmpty(Environment.GetEnvironmentVariable("WBD_H3119_DNS"))) && form!=null)
    Console.Error.WriteLine("M0_OUTER_GUI_FAILURE stage="+exitStage+" kind="+e.GetType().Name+
     " message="+form.Redact(e.Message.Replace('\r',' ').Replace('\n',' ')));
   else Console.Error.WriteLine("H2962_GUI_FAILURE "+e.GetType().Name);
   return 1;
  }
  finally{if(form!=null&&client!=null&&client.Active){try{var t=form.DisconnectAsync();var w=Stopwatch.StartNew();while(!t.IsCompleted&&w.ElapsedMilliseconds<45000)Tick();}catch(Exception){Console.Error.WriteLine("H2962_GUI_CLEANUP_INCOMPLETE");}}}
 }
}
