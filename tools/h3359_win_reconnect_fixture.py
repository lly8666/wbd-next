"""Overlay only the harness, never the exact native executable."""
import os,pathlib,runpy
p=pathlib.Path(__file__).with_name("m0_wl_public_normal_e2e.py")
s=p.read_text(encoding="utf-8")
def once(a,b):
 global s
 assert s.count(a)==1,("exact harness anchor",a,s.count(a))
 s=s.replace(a,b,1)
once(' --mode "+server_mode',' --full-cone=false --mode "+server_mode')
once('w,110 if (p029_gui_reconnect or packaged_gui) else 30)','w,110 if (p029_gui_reconnect or packaged_gui) else 150)')
once(' w=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=log,stderr=subprocess.STDOUT,\n                    text=True,env=client_env)',
''' from h3359_reconnect_actual import before_win,cold_win,qualify_ready
 reconnect_limit=int(os.environ["H3359_RECONNECT_LIMIT"])
 assert not p029_gui and not packaged_gui and not timed_rotation
 args += ["--reconnect-max-attempts",str(reconnect_limit)]
 peer_pid=before_win(out,wsl,s)
 try:
  w=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=log,stderr=subprocess.STDOUT,text=True,env=client_env)
 except BaseException:
  wsl("kill","-CONT",peer_pid)
  raise
 if not cold_win(out,wsl,w,peer_pid,reconnect_limit):
  stop_linux()
  raise SystemExit(0)
 # The original app bind deadline is 30s, so only start it after actual OS Apply.
 ready(out/"client.log","WBD_WINDOWS_OS_APPLIED",w,150)''')
once(' report["app_duplex"]="PASS_ACTUAL_TWO_OS_KERNEL_UDP"',' report["app_duplex"]="PASS_ACTUAL_TWO_OS_KERNEL_UDP"\n qualify_ready(out,w)')
# compile before execution with the original __file__ / sys.path.
code=compile(s,str(p),"exec")
exec(code,{"__name__":"__main__","__file__":str(p)})
