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
 static bool ButtonReady(MainForm f,string text){
  var b=Children(f).OfType<Button>().FirstOrDefault(x=>x.Text==text);
  Need(b!=null,"real GUI button absent: "+text);
  return b.Enabled;
 }
 static string Label(MainForm f,string field){
  var obj=typeof(MainForm).GetField(field,
   BindingFlags.NonPublic|BindingFlags.Instance);
  Need(obj!=null,"real GUI read-only field absent");
  return ((Label)obj.GetValue(f)).Text;
 }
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
   store.WriteAtomic("data/h2962-effective.json",store.Json.Serialize(store.Effective(profile)));
   var validate=client.ValidateAsync(store.InRoot("data/h2962-effective.json"));
   var clock=Stopwatch.StartNew();while(!validate.IsCompleted&&clock.ElapsedMilliseconds<25000)Tick();
   Need(validate.IsCompleted,"config timeout");var effective=validate.GetAwaiter().GetResult();
   int expected=Convert.ToInt32(effective["derived-inner-tun-mtu"]);
   Need(expected>0 && Convert.ToInt32(effective["mtu"])==1460,"derived MTU");
   Click(form,"保存配置");Tick();Click(form,"连接 / 切换");
   clock.Restart();
   while(clock.ElapsedMilliseconds<90000){
    Tick();
    if(ready&&applied&&inner==expected&&client.Active&&Label(form,"state").Contains("系统 Applied")&&Label(form,"mtuStatus").Contains(expected+"B"))break;
    if(!client.Active&&clock.ElapsedMilliseconds>15000)throw new IOException("real GUI child exited");
   }
   Need(ready&&applied&&inner==expected&&client.Active&&Label(form,"state").Contains("系统 Applied")&&Label(form,"mtuStatus").Contains(expected+"B"),"real GUI apply missing");
   Console.WriteLine("H2962_REAL_GUI_APPLIED_PASS");Console.Out.Flush();
   var stop=Task.Run(()=>Console.ReadLine());clock.Restart();
   while(!stop.IsCompleted&&clock.ElapsedMilliseconds<220000){Tick();Need(client.Active,"real GUI child died");}
   Need(stop.IsCompleted&&stop.GetAwaiter().GetResult()=="stop","stop request");
   Click(form,"断开连接");clock.Restart();
   while(clock.ElapsedMilliseconds<45000){Tick();if(!client.Active&&Label(form,"state")=="未连接")break;}
   Need(!client.Active&&ownedStop&&Label(form,"state")=="未连接"&&!ClientSession.HasNetworkResidue(store),"real GUI owned Stop missing");
   store.WriteAtomic("data/h2962-gui-live.json",store.Json.Serialize(new {result="PASS",original_buttons=true,owned_stop=true,outer=1460,inner=expected,lanes=profile.Values["lanes"],mode=profile.Values["fec.mode"]}));
   Console.WriteLine("H2962_REAL_GUI_STOP_PASS");return 0;
  }catch(Exception e){Console.Error.WriteLine("H2962_GUI_FAILURE "+e.GetType().Name);return 1;}
  finally{if(form!=null&&client!=null&&client.Active){try{var t=form.DisconnectAsync();var w=Stopwatch.StartNew();while(!t.IsCompleted&&w.ElapsedMilliseconds<45000)Tick();}catch(Exception){Console.Error.WriteLine("H2962_GUI_CLEANUP_INCOMPLETE");}}}
 }
}
