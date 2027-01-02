"""Use the ordinary Settings UI only, in the owned disposable AVD."""
import pathlib,re,subprocess,sys,time,xml.etree.ElementTree as ET
out=pathlib.Path(sys.argv[1])
def adb(*args):return subprocess.check_output(["adb",*args],text=True,stderr=subprocess.STDOUT,timeout=15)
def tree():
    adb("shell","uiautomator","dump","/sdcard/h3442-airplane.xml")
    raw=adb("shell","cat","/sdcard/h3442-airplane.xml")
    (out/"airplane-ui.xml").write_text(raw)
    return ET.fromstring(raw)
def exact_switch(root):
    parents={c:p for p in root.iter() for c in p}
    labels=[n for n in root.iter("node") if n.get("package")=="com.android.settings" and n.get("text","").strip().lower()=="airplane mode"]
    def sw(n):
        return n.get("package")=="com.android.settings" and n.get("checkable")=="true" and n.get("checked") in ("true","false") and n.get("class","").endswith(("Switch","CheckBox"))
    for label in labels:
        n=label
        for _ in range(6):
            candidates=[s for s in n.iter("node") if sw(s)]
            if len(candidates)==1:return candidates[0]
            if len(candidates)>1:break
            n=parents.get(n)
            if n is None:break
    return None
try:
    adb("shell","wm","dismiss-keyguard")
    (out/"airplane-settings-launch.txt").write_text(adb("shell","am","start","-W","-a","android.settings.AIRPLANE_MODE_SETTINGS"))
    clicked=False
    for _ in range(12):
        time.sleep(1)
        try:node=exact_switch(tree())
        except (subprocess.SubprocessError,ET.ParseError):continue
        if node is None:continue
        if node.get("checked")=="true":
            actual=adb("shell","settings","get","global","airplane_mode_on").strip()
            if actual=="1":
                (out/"airplane-ui-confirmed.txt").write_text("CONFIRMED\n")
                adb("shell","input","keyevent","HOME")
                sys.exit(0)
        if clicked or node.get("enabled")!="true":continue
        b=list(map(int,re.findall(r"\d+",node.get("bounds",""))))
        if len(b)!=4:continue
        (out/"airplane-click-node.txt").write_text(str(node.attrib)+"\n")
        adb("shell","input","tap",str((b[0]+b[2])//2),str((b[1]+b[3])//2));clicked=True
except (subprocess.SubprocessError,ET.ParseError) as e:
    (out/"airplane-ui-error.txt").write_text(str(e))
(out/"airplane-ui-confirmed.txt").write_text("NOT_CONFIRMED\n")
sys.exit(1)
