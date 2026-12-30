package org.wbdnext.rootclient;

import java.util.Locale;
import org.json.JSONArray;
import org.json.JSONObject;

/** Typed, local-only outer quality receipt. No probes, packet work or logging. */
final class RootOuterQuality {
    static final String MARKER="WBD_CLIENT_OUTER_QUALITY_V1 ";
    static final int[] MINUTES={5,30,60};
    private RootOuterQuality(){}

    static final class Window {
        final int minutes;
        final long coverageMs, upSent, downSent, rttSamples;
        final boolean partial;
        final Long upLossBp,downLossBp,rttP50Ms,rttP95Ms;

        Window(JSONObject j,int minutes) throws Exception {
            if(number(j,"minutes")!=minutes)throw new IllegalArgumentException("window");
            this.minutes=minutes;
            coverageMs=number(j,"coverage_ms");
            partial=j.getBoolean("partial");
            upSent=number(j,"up_sent");
            downSent=number(j,"down_sent");
            rttSamples=number(j,"rtt_samples");
            upLossBp=nullable(j,"up_loss_bp",10000);
            downLossBp=nullable(j,"down_loss_bp",10000);
            rttP50Ms=nullable(j,"rtt_p50_ms",Long.MAX_VALUE);
            rttP95Ms=nullable(j,"rtt_p95_ms",Long.MAX_VALUE);
            if(rttP50Ms!=null&&rttP95Ms!=null&&rttP50Ms>rttP95Ms)
                throw new IllegalArgumentException("RTT percentile order");
        }

        String row(){
            String label=minutes+"分"+(partial?"("+duration(coverageMs)+")":"");
            return label+"  上 "+loss(upLossBp,upSent)+"  下 "+loss(downLossBp,downSent)+
                "  RTT "+rtt(rttP50Ms,rttSamples)+"/"+rtt(rttP95Ms,rttSamples);
        }
    }

    static final class Snapshot {
        final long session, monoMs, reportedAgeMs, receivedMs;
        private final Window[] windows;

        Snapshot(JSONObject j,long now) throws Exception {
            session=number(j,"session"); monoMs=number(j,"mono_ms");
            reportedAgeMs=number(j,"age_ms"); receivedMs=now;
            if(session==0)throw new IllegalArgumentException("session");
            JSONArray a=j.getJSONArray("windows");
            if(a.length()!=MINUTES.length)throw new IllegalArgumentException("window count");
            windows=new Window[MINUTES.length];
            for(int i=0;i<windows.length;i++)windows[i]=new Window(a.getJSONObject(i),MINUTES[i]);
        }

        boolean newerThan(Snapshot old){
            return old==null||session>old.session||(session==old.session&&monoMs>old.monoMs);
        }

        long ageMs(long now){
            long delta=now>receivedMs?now-receivedMs:0;
            return reportedAgeMs>Long.MAX_VALUE-delta?Long.MAX_VALUE:reportedAgeMs+delta;
        }

        String ageLabel(long now){
            long age=ageMs(now);
            return (age>=45000?"较旧 · ":"")+"更新于 "+duration(age)+"前";
        }

        String row(int i){return windows[i].row();}
    }

    static boolean isReceipt(String line){
        return line!=null&&line.length()<=4096&&
            (line.startsWith(MARKER)||(line.startsWith(MARKER,20)&&OriginalGoMilestones.goTimePrefix(line)));
    }

    static Snapshot fromNative(String line,long now){
        if(!isReceipt(line))return null;
        String body=line.startsWith(MARKER)?line:line.substring(20);
        try{return new Snapshot(new JSONObject(body.substring(MARKER.length())),now);}
        catch(Exception invalid){return null;}
    }

    static String unknownRow(int i){return MINUTES[i]+"分  上 —  下 —  RTT —/—";}

    private static long number(JSONObject j,String key) throws Exception {
        Object x=j.get(key);
        if(!(x instanceof Number))throw new IllegalArgumentException(key);
        Number n=(Number)x; long v=n.longValue();
        if(v<0||n.doubleValue()!=(double)v)throw new IllegalArgumentException(key);
        return v;
    }
    private static Long nullable(JSONObject j,String key,long max) throws Exception {
        if(!j.has(key))throw new IllegalArgumentException(key);
        if(j.isNull(key))return null;
        long v=number(j,key);
        if(v>max)throw new IllegalArgumentException(key);
        return v;
    }
    private static String loss(Long bp,long samples){
        return bp==null||samples<8?"—":String.format(Locale.ROOT,"%.2f%%",bp/100.0)+(samples<100?"*":"");
    }
    private static String rtt(Long ms,long samples){
        return ms==null||samples==0?"—":Long.toString(ms)+(samples<100?"*":"");
    }
    private static String duration(long ms){
        long sec=ms/1000;
        if(sec<60)return sec+"秒";
        long min=sec/60;
        if(min<60)return min+"分"+(sec%60==0?"":sec%60+"秒");
        return min/60+"时"+(min%60==0?"":min%60+"分");
    }
}
