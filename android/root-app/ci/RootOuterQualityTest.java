package org.wbdnext.rootclient;

/** Run against Android-compatible org.json (not the SDK's throwing host stubs). */
public final class RootOuterQualityTest {
    private static void check(boolean ok,String label){if(!ok)throw new AssertionError(label);}
    private static String window(int minutes,long coverage,boolean partial,long up,long down,long rtt,
                                 String u,String d,String p50,String p95){
        return "{\"minutes\":"+minutes+",\"coverage_ms\":"+coverage+",\"partial\":"+partial+
            ",\"up_loss_bp\":"+u+",\"down_loss_bp\":"+d+",\"up_sent\":"+up+",\"down_sent\":"+down+
            ",\"rtt_samples\":"+rtt+",\"rtt_p50_ms\":"+p50+",\"rtt_p95_ms\":"+p95+"}";
    }
    private static String receipt(long session,long mono,long age){
        return RootOuterQuality.MARKER+"{\"session\":"+session+",\"mono_ms\":"+mono+",\"age_ms\":"+age+
            ",\"windows\":["+
            window(5,75000,true,120,12,20,"0","137","34","55")+","+
            window(30,75000,true,7,120,7,"0","null","12","13")+","+
            window(60,3600000,false,100,100,100,"10000","0","1","2")+"]}";
    }
    public static void main(String[] args){
        RootOuterQuality.Snapshot q=RootOuterQuality.fromNative(receipt(1,1200,0),1000);
        check(q!=null,"initial");
        check(q.row(0).equals("5分(1分15秒)  上 0.00%  下 1.37%*  RTT 34*/55*"),"valid zero, bp and low sample");
        check(q.row(1).contains("上 —  下 —  RTT 12*/13*"),"few loss samples unknown but existing RTT shown");
        check(q.row(2).contains("上 100.00%  下 0.00%  RTT 1/2"),"full");
        check(q.ageLabel(45999).equals("更新于 44秒前"),"fresh");
        check(q.ageLabel(46000).equals("较旧 · 更新于 45秒前"),"stale retained");
        check(!RootOuterQuality.fromNative(receipt(1,1199,0),2000).newerThan(q),"same session stale");
        check(!RootOuterQuality.fromNative(receipt(1,1200,0),2000).newerThan(q),"duplicate cannot refresh age");
        RootOuterQuality.Snapshot fresh=RootOuterQuality.fromNative(receipt(2,0,7000),5000);
        check(fresh.newerThan(q)&&!q.newerThan(fresh)&&fresh.ageMs(6000)==8000,"new owner and prior receipt rejection");
        check(RootOuterQuality.fromNative("2026/12/30 18:12:00 "+receipt(1,1201,0),1000)!=null,"Go time prefix");
        check(RootOuterQuality.fromNative("ignored "+receipt(1,1201,0),1000)==null,"not embedded arbitrary text");
        check(RootOuterQuality.fromNative(receipt(1,1201,0).replace("\"up_loss_bp\":0","\"up_loss_bp\":10001"),1000)==null,"bad basis points");
        check(RootOuterQuality.fromNative(receipt(1,1201,0).replace("\"minutes\":30","\"minutes\":5"),1000)==null,"wrong windows");
        check(RootOuterQuality.fromNative(receipt(1,1201,0).replace("\"rtt_p95_ms\":55","\"rtt_p95_ms\":1"),1000)==null,"inverted percentile");
        check(RootOuterQuality.unknownRow(0).equals("5分  上 —  下 —  RTT —/—"),"disconnected");
        System.out.println("H3354_ANDROID_OUTER_QUALITY_TEST_PASS");
    }
}
