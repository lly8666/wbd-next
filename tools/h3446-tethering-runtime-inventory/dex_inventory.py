"""Read-only definition metadata from the actual installed APEX files. No DEX changes."""
import pathlib,json,zipfile,subprocess,sys,re,hashlib
artifacts,report,exe=pathlib.Path(sys.argv[1]),pathlib.Path(sys.argv[2]),sys.argv[3]
report.mkdir(parents=True,exist_ok=True)
target_exact={
"Landroid/net/TetheringManager$TetheringRequest$Builder;",
"Landroid/net/TetheringManager$TetheringRequest;",
"Landroid/net/TetheringRequestParcel;",
"Landroid/net/ITetheringConnector;",
"Lcom/android/networkstack/tethering/Tethering;",
"Lcom/android/networkstack/tethering/TetheringService;",
"Lcom/android/networkstack/tethering/TetheringService$TetheringConnector;",
}
def target(desc):
    return desc in target_exact or desc.endswith("/TetheringRequestParcel;") or "/TetheringService$" in desc and "Connector" in desc
def parse_defs(text):
    current=None; classes=[];section="";pending=None
    def flush():
        nonlocal pending
        if pending and current:
            name=pending.get("name","")
            if current["class"] in target_exact and (
                "$TetheringRequest" in current["class"] or "TetheringRequestParcel;" in current["class"]
                or any(x in name.lower() for x in ("virtual","interface","iface","starttethering","enabletethering","stopethernet"))
            ):current["members"].append(pending)
            elif "Connector" in current["class"] and any(x in name.lower() for x in ("virtual","interface","starttethering")):current["members"].append(pending)
        pending=None
    for line in text.splitlines():
        m=re.search(r"Class descriptor\s*:\s*'([^']+)'",line)
        if m:
            flush()
            if current: classes.append(current)
            desc=m.group(1);current={"class":desc,"members":[]} if target(desc) else None
            section=""
            continue
        if not current:continue
        if re.search(r"(Static fields|Instance fields|Direct methods|Virtual methods)\s*-",line):
            flush();section=line.strip()
        m=re.search(r"\bname\s*:\s*'([^']+)'",line)
        if m:flush();pending={"section":section,"name":m.group(1)};continue
        if pending:
            m=re.search(r"\btype\s*:\s*'([^']+)'",line)
            if m:pending["signature"]=m.group(1)
            m=re.search(r"\baccess\s*:\s*(.*)$",line)
            if m:pending["access"]=m.group(1).strip()
    flush()
    if current:classes.append(current)
    return classes
files=[]
for f in sorted(artifacts.glob("*.jar"))+sorted(artifacts.glob("*.apk")):
    info={"file":f.name,"sha256":hashlib.sha256(f.read_bytes()).hexdigest(),"classes":[]}
    try:
        with zipfile.ZipFile(f) as z:
            for n in z.namelist():
                if not re.fullmatch(r"classes(?:\d+)?\.dex",n):continue
                d=artifacts/(f.name+"."+n);d.write_bytes(z.read(n))
                result=subprocess.run([exe,"-f",str(d)],capture_output=True,text=True,check=True,errors="replace")
                for cls in parse_defs(result.stdout):
                    cls["dex_entry"]=n;info["classes"].append(cls)
    except Exception as e:info["error"]=repr(e)
    files.append(info)
(report/"dex-definitions.json").write_text(json.dumps(files,indent=2)+"\n")
print(json.dumps(files,indent=2))
if not files:raise RuntimeError("No readable installed framework/APK")
classes=[x for f in files for x in f["classes"]]
for desc in ("Landroid/net/TetheringManager$TetheringRequest$Builder;","Landroid/net/TetheringRequestParcel;","Lcom/android/networkstack/tethering/Tethering;"):
    if not any(x["class"]==desc for x in classes):raise RuntimeError("Target class not extracted: "+desc)
