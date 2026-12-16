"""One same-SOURCE original WinForms button, real Go/Rust child and owned Stop.
Only called by the existing original signed Windows/WSL2 kernel business test.
Never creates a fake network, fake GUI IClientSession or readiness receipt.
"""
import hashlib,json,os,pathlib,shutil,subprocess

def prepare(root,out,client,rust,original_args):
 gui=out/"gui"
 if os.environ.get("WBD_H2962_PACKAGED_GUI")=="1":
  gui.mkdir(parents=True,exist_ok=True)
  for name in ("WBD.exe","WBD.exe.config","gui-fields.json","PARAMETERS.json","gui-overlay-source.json"):
   shutil.copy2(out/name,gui/name)
  # Resolve compiler for the test harness only; WBD.exe is from the actual package.
  vswhere=pathlib.Path(os.environ["ProgramFiles(x86)"])/"Microsoft Visual Studio/Installer/vswhere.exe"
  vs=subprocess.check_output([str(vswhere),"-latest","-products","*","-property","installationPath"],text=True).strip()
  csc=str(pathlib.Path(vs)/"MSBuild/Current/Bin/Roslyn/csc.exe")
 else:
  subprocess.run(["pwsh","-NoProfile","-File",
    str(root/"tools"/"m0_plan028_h1640_win_gui_compile.ps1"),
    "-LegacyRoot",str(root/"legacy"),"-OutputDirectory",str(gui),
    "-SourceSHA",os.environ["GITHUB_SHA"],"-Version","plan029-native-gui"],
    cwd=root,check=True,timeout=130)
  csc=(gui/"roslyn-path.txt").read_text().strip()
 fx=pathlib.Path(os.environ.get("ProgramFiles(x86)","C:/Program Files (x86)"))/"Reference Assemblies/Microsoft/Framework/.NETFramework/v4.8"
 refs=["/reference:"+str(fx/(n+".dll")) for n in
   ("mscorlib","System","System.Core","System.Drawing","System.Windows.Forms",
    "System.Web.Extensions","System.ServiceProcess")]
 subprocess.run([csc,"/nologo","/noconfig","/nostdlib+",
   "/langversion:latest","/target:exe","/platform:x64","/utf8output",
   "/codepage:65001","/out:"+str(gui/"GuiReal.exe"),
   "/reference:"+str(gui/"WBD.exe"),*refs,
   str(root/"tools"/"m0_h2962_gui_live.cs")],
   cwd=root,check=True,timeout=60)
 # Same actual WinXDP DLL and installed original Wintun; no pcap files.
 for src,dst in ((client,gui/"wbd-client.exe"),(rust,gui/"wbd_engine.dll"),
                 (out/"wintun.dll",gui/"wintun.dll")):
  if not src.is_file() or src.stat().st_size<10000:
   raise RuntimeError("missing exact installed original driver/user DLL "+src.name)
  shutil.copy2(src,dst)
  if hashlib.sha256(src.read_bytes()).digest()!=hashlib.sha256(dst.read_bytes()).digest():
   raise RuntimeError("GUI linked product binary differs from exact SOURCE")
 overlay=json.loads((gui/"gui-overlay-source.json").read_text(encoding="utf-8-sig"))
 if overlay["source_sha"]!=os.environ["WBD_H2962_GUI_SOURCE"]:
  raise RuntimeError("GUI/Go/Rust binary SOURCE drift")
 # Preserve the user-visible canonical schema. Never pass opaque CLI flags
 # or a test-only app Ready key through the actual PortableStore profile.
 fields=json.loads((gui/"gui-fields.json").read_text(encoding="utf-8-sig"))
 seed={}
 flags=original_args[1:]
 j=0
 while j<len(flags):
  k=flags[j]
  if not k.startswith("--"):raise RuntimeError("unpaired original CLI argument")
  name=k[2:]
  if name.startswith("cn-domain-direct="):
   # The original Go Bool flag accepts =true/=false, not a separate
   # positional boolean argument. Preserve the exact real user flag.
   key,encoded=name.split("=",1)
   if encoded not in ("true","false"):
    raise RuntimeError("invalid original advanced CN Bool")
   name=key;value=(encoded=="true");j+=1
  elif name in ("native-v4-product","control-stdin","split-enable"):
   value=True;j+=1
  else:
   if j+1>=len(flags):raise RuntimeError("missing original CLI value")
   value=flags[j+1];j+=2
  if name in ("native-v4-product","control-stdin","state-path",
              "fec-mode","fec-parity","mtu"):continue
  if name not in fields:
   raise RuntimeError("original Go client flag absent from real GUI schema "+name)
  if name in ("server-port","source-port","lanes","direct-flow-hard"):
   value=int(value)
  seed[name]=value
 data=gui/"data";data.mkdir(parents=True,exist_ok=True)
 for key,name in (("route-key-hex-file","route-key.hex"),("tls-ca-pem","server-ca.pem")):
  if key in seed:
   dst=data/name;shutil.copy2(seed[key],dst);seed[key]=str(dst)
 if (out/"drivers").is_dir():shutil.copytree(out/"drivers",gui/"drivers",dirs_exist_ok=True)
 (data/"gui-seed.json").write_text(json.dumps(seed),encoding="utf-8")
 return [str(gui/"GuiReal.exe"),str(gui),str(data/"gui-seed.json")],gui
