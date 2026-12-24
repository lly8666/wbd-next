using System;
using System.Collections.Generic;

internal static class ReceiptFixture
{
    static void Assert(bool value, string name)
    {
        if (!value) throw new InvalidOperationException(name);
    }
    static Dictionary<string,object> Call(string operation, string id="")
    {
        return UplinkProgram.Call(operation,id,"",false,true,true);
    }
    static void Receipt(string operation, string id, bool ok, bool state, string message)
    {
        var r=Call(operation,id);
        Assert(UplinkProgram.B(r,"Ok")==ok && UplinkProgram.B(r,"State")==state &&
            UplinkProgram.S(r,"Message")==message,operation+" "+id);
        if(operation=="Undo")
            Assert(UplinkProgram.S(r,"RemovedVnic")=="11111111-2222-3333-4444-555555555555","deletion receipt identity");
    }
    static void ExpectFailure(string operation,string message)
    {
        bool failed=false;
        try {Call(operation);}
        catch(Exception e)
        {
            Assert(!(e is ArgumentOutOfRangeException) && e.Message.Contains(message),operation+" "+e);
            failed=true;
        }
        Assert(failed,operation+" produced no genuine receipt");
    }
    static int Main(string[] args)
    {
        if(args.Length==1 && args[0]=="baseline")
        {
            int seen=0;
            foreach(var op in new[]{"Apply","Undo"})
            {
                try {Call(op,"same");Console.WriteLine("BASELINE_RECEIPT "+op);}
                catch(ArgumentOutOfRangeException e)
                {
                    if(e.ParamName!="index")throw;
                    Console.WriteLine("BASELINE_INDEX_FAILURE "+op+" param="+e.ParamName);seen++;
                }
            }
            if(seen==0) throw new InvalidOperationException("historical host index failure was not reproduced");
            return 0;
        }
        Receipt("List","",true,true,"inventory");
        Receipt("Apply","same",true,true,"configured");
        Receipt("Undo","",true,false,"removed");
        Receipt("Apply","other",false,true,"previous configuration must be removed");
        ExpectFailure("Check","unhandled inventory failure");
        ExpectFailure("ListExternal","未取得唯一");
        ExpectFailure("InspectHyperV","配置回执格式不正确");
        Console.WriteLine("H3149_RECEIPTS PASS 7/7");
        return 0;
    }
}
