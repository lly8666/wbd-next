using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text.RegularExpressions;
using System.Web.Script.Serialization;

// Hosted labs only. Private needs no uplink; Transparent accepts only the lab's synthetic adapter.
public static class WbdHcnPrivateLab
{
    const string Dll = "ComputeNetwork.dll";
    const uint NetworkNotFound = 0x803b0001u;
    [DllImport(Dll, CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern int HcnCreateNetwork(ref Guid id, string settings, out IntPtr network, out IntPtr error);
    [DllImport(Dll, ExactSpelling=true)]
    static extern int HcnOpenNetwork(ref Guid id, out IntPtr network, out IntPtr error);
    [DllImport(Dll, CharSet=CharSet.Unicode, ExactSpelling=true)]
    static extern int HcnQueryNetworkProperties(IntPtr network, string query, out IntPtr properties, out IntPtr error);
    [DllImport(Dll, ExactSpelling=true)]
    static extern int HcnDeleteNetwork(ref Guid id, out IntPtr error);
    [DllImport(Dll, ExactSpelling=true)]
    static extern int HcnCloseNetwork(IntPtr network);

    static string Hex(int h) { return "0x" + unchecked((uint)h).ToString("X8"); }
    static string Take(IntPtr p)
    {
        if (p == IntPtr.Zero) return "";
        try { return Marshal.PtrToStringUni(p); } finally { Marshal.FreeCoTaskMem(p); }
    }
    static string ErrorTag(string s)
    {
        // Avoid outputting the error record's host identifiers. Retain just structural error fields.
        try {
            var d = new JavaScriptSerializer().Deserialize<Dictionary<string,object>>(s);
            object n;
            return d != null && (d.TryGetValue("ErrorCode",out n) || d.TryGetValue("Error",out n))
                && (n is int || n is long || n is uint) ? n.ToString() : "";
        } catch { return ""; }
    }
    static bool Validate(IntPtr network, Guid id, string name, string type, Dictionary<string,object> r)
    {
        IntPtr result, error;
        int h = HcnQueryNetworkProperties(network, "{\"SchemaVersion\":{\"Major\":2,\"Minor\":0}}", out result, out error);
        r["query_hr"] = Hex(h);
        string json = Take(result), e = Take(error);
        if (h != 0) { r["query_detail"] = ErrorTag(e); return false; }
        var d = new JavaScriptSerializer().Deserialize<Dictionary<string,object>>(json);
        Guid got;
        return d != null && d.ContainsKey("ID") && Guid.TryParse((string)d["ID"], out got)
            && got == id && d.ContainsKey("Name") && (string)d["Name"] == name
            && d.ContainsKey("Type") && (string)d["Type"] == type;
    }

    public static Dictionary<string,object> Run() { return RunNetwork("Private","",null); }

    public static Dictionary<string,object> RunSyntheticTransparent(string alias, Guid syntheticId, Action<string> observe)
    {
        if (syntheticId == Guid.Empty || !Regex.IsMatch(alias ?? "", @"^vEthernet \(WBD-H3110-T-[0-9a-f]{32}\)$",RegexOptions.CultureInvariant))
            throw new ArgumentException("test-owned vEthernet name and GUID required");
        var json = new JavaScriptSerializer();
        var policies = new object[] {
            new { Type = "NetAdapterName", Settings = new { NetworkAdapterName = alias } },
            new { Type = "InterfaceConstraint", Settings = new { InterfaceGuid = syntheticId.ToString("D"), InterfaceAlias = alias } }
        };
        return RunNetwork("Transparent",",\"Policies\":" + json.Serialize(policies),observe);
    }

    static Dictionary<string,object> RunNetwork(string type, string extra, Action<string> observe)
    {
        var r = new Dictionary<string,object>{{"status","NotVerified"},{"cleanup","NotNeeded"},{"created",false},
            {"external_validated",false},{"type",type}};
        string exact = type == "Private" ? "exact_private_readback" : "exact_transparent_readback";
        r[exact] = false;
        Guid id = Guid.NewGuid();
        string name = "WBD-H3110-H-" + id.ToString("N");
        string settings = "{\"Name\":\"" + name + "\",\"Type\":\"" + type + "\",\"SchemaVersion\":{\"Major\":2,\"Minor\":0}" + extra + "}";
        bool attempted = false, owned = false;
        IntPtr handle = IntPtr.Zero, detail;
        try {
            int h = HcnCreateNetwork(ref id, settings, out handle, out detail);
            attempted = true;
            r["create_hr"] = Hex(h);
            r["create_detail"] = ErrorTag(Take(detail));
            if (h == 0 && handle != IntPtr.Zero) {
                owned = true; r["created"] = true;
                r[exact] = Validate(handle,id,name,type,r);
                if ((bool)r[exact]) {
                    r["status"] = "Pass";
                    if (observe != null) observe(name);
                }
            }
        } catch (Exception e) { r["api_failure"] = e.GetType().Name + ":" + Hex(e.HResult); }
        finally {
            if (handle != IntPtr.Zero) r["close_hr"] = Hex(HcnCloseNetwork(handle));
            if (attempted) {
                // A rejected call may still have created its own ID. Never delete any other object.
                if (!owned) {
                    int h = HcnOpenNetwork(ref id, out handle, out detail);
                    r["failed_create_open_hr"] = Hex(h);
                    Take(detail);
                    if (h == 0 && handle != IntPtr.Zero) {
                        try { owned=Validate(handle,id,name,type,r); }
                        finally { HcnCloseNetwork(handle); }
                        if (!owned) r["cleanup"] = "UnprovedOwnership";
                    } else if (unchecked((uint)h) != NetworkNotFound) { r["absence_after_failed_create_unproved"] = true; }
                }
                if (owned) {
                    int h = HcnDeleteNetwork(ref id, out detail);
                    r["delete_hr"]=Hex(h); Take(detail);
                    int n = HcnOpenNetwork(ref id, out handle, out detail);
                    r["after_delete_open_hr"]=Hex(n); Take(detail);
                    if (handle!=IntPtr.Zero) HcnCloseNetwork(handle);
                    r["cleanup"]=h==0 && unchecked((uint)n)==NetworkNotFound ? "Pass" : "Fail";
                }
            }
        }
        return r;
    }
}
