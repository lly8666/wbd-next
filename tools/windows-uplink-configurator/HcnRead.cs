using System;
using System.Collections;
using System.Collections.Generic;
using System.Globalization;
using System.Runtime.InteropServices;
using System.Web.Script.Serialization;

// Microsoft public Host Compute Network API. No HCS compute system, HCN
// create/delete, endpoints, adapter binding, service, or optional-feature calls.
internal static class HcnRead
{
    const string Query = "{\"SchemaVersion\":{\"Major\":2,\"Minor\":0}}";
    const int ReadLimit = 24;

    [DllImport("computenetwork.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    static extern int HcnEnumerateNetworks(string query, out IntPtr networks, out IntPtr error);
    [DllImport("computenetwork.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    static extern int HcnOpenNetwork(ref Guid id, out IntPtr network, out IntPtr error);
    [DllImport("computenetwork.dll", CharSet=CharSet.Unicode, ExactSpelling=true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    static extern int HcnQueryNetworkProperties(IntPtr network, string query, out IntPtr properties, out IntPtr error);
    [DllImport("computenetwork.dll", ExactSpelling=true)]
    [DefaultDllImportSearchPaths(DllImportSearchPath.System32)]
    static extern int HcnCloseNetwork(IntPtr network);

    static void Free(IntPtr p) { if(p!=IntPtr.Zero) Marshal.FreeCoTaskMem(p); }
    static string Hr(int code) { return "0x"+unchecked((uint)code).ToString("X8",CultureInfo.InvariantCulture); }

    // Deliberately distinguish an HCN Transparent object from a verified
    // Hyper-V external switch with its physical uplink and management NIC.
    static string Classify(string json)
    {
        var row = new JavaScriptSerializer().Deserialize<Dictionary<string,object>>(json);
        object t;
        string type = row!=null && row.TryGetValue("Type",out t) ? t as string : "";
        switch ((type??"").ToLowerInvariant())
        {
            case "nat": case "ics": case "internal": case "private": return "internal_or_nat";
            case "transparent": case "l2bridge": case "l2tunnel": return "container_l2_only";
            default: return "other";
        }
    }

    internal static bool SelfTest()
    {
        return Classify("{\"Type\":\"ICS\"}")=="internal_or_nat" &&
            Classify("{\"Type\":\"NAT\"}")=="internal_or_nat" &&
            Classify("{\"Type\":\"Transparent\",\"Name\":\"vEthernet\"}")=="container_l2_only" &&
            Classify("{\"Type\":\"External\"}")=="other";
    }

    internal static Dictionary<string,object> Run()
    {
        var receipt = new Dictionary<string,object> {
            {"hcn", "Unavailable"}, {"count",0}, {"internal_or_nat",0},
            {"container_l2_only",0}, {"other",0}, {"unread",0},
            {"host_external_validated",false}, {"configuration_changed",false}
        };
        IntPtr ids=IntPtr.Zero,error=IntPtr.Zero;
        try
        {
            int result=HcnEnumerateNetworks(Query,out ids,out error);
            if(result<0) { receipt["hresult"]=Hr(result); return receipt; }
            var rows=new JavaScriptSerializer().DeserializeObject(ids==IntPtr.Zero?"[]":Marshal.PtrToStringUni(ids)) as IList;
            if(rows==null) return receipt;
            receipt["hcn"]="Read";
            receipt["count"]=rows.Count;
            int checkedCount=0;
            foreach(object item in rows)
            {
                if(checkedCount++>=ReadLimit) break;
                Guid guid;
                if(!Guid.TryParse(item as string,out guid) || guid==Guid.Empty)
                { receipt["unread"]=(int)receipt["unread"]+1; continue; }
                IntPtr handle=IntPtr.Zero, openError=IntPtr.Zero, properties=IntPtr.Zero, queryError=IntPtr.Zero;
                try
                {
                    if(HcnOpenNetwork(ref guid,out handle,out openError)<0 || handle==IntPtr.Zero ||
                       HcnQueryNetworkProperties(handle,Query,out properties,out queryError)<0 || properties==IntPtr.Zero)
                    { receipt["unread"]=(int)receipt["unread"]+1; continue; }
                    string kind=Classify(Marshal.PtrToStringUni(properties));
                    receipt[kind]=(int)receipt[kind]+1;
                }
                catch(ArgumentException) { receipt["unread"]=(int)receipt["unread"]+1; }
                catch(InvalidOperationException) { receipt["unread"]=(int)receipt["unread"]+1; }
                finally
                {
                    Free(properties);Free(openError);Free(queryError);
                    if(handle!=IntPtr.Zero) HcnCloseNetwork(handle);
                }
            }
            receipt["unread"]=(int)receipt["unread"]+Math.Max(0,rows.Count-ReadLimit);
            return receipt;
        }
        catch(DllNotFoundException) { return receipt; }
        catch(EntryPointNotFoundException) { return receipt; }
        catch(ArgumentException) { receipt["hcn"]="Unrecognized";return receipt; }
        catch(InvalidOperationException) { receipt["hcn"]="Unrecognized";return receipt; }
        finally { Free(ids); Free(error); }
    }
}
