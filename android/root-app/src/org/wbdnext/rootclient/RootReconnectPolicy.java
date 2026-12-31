package org.wbdnext.rootclient;

import java.util.ArrayList;
import java.util.List;
import java.util.regex.Matcher;
import java.util.regex.Pattern;

/** One retry episode across Android pre-owner / native / physical recovery. */
final class RootReconnectPolicy {
    static final String PROPERTY="reconnect.max_attempts";
    static final String EXTRA="reconnect_max_attempts";
    private static final Pattern RETRY=Pattern.compile("WBD_RECONNECT_RETRY attempt=(\\d+) limit=(\\d+) delay_ms=(\\d+)(?:\\s|$)");
    private static final Pattern EXHAUSTED=Pattern.compile("WBD_RECONNECT_EXHAUSTED limit=(\\d+) attempts=(\\d+)(?:\\s|$)");
    private RootReconnectPolicy(){}
    static int parse(String value){
        String s=value==null?"":value.trim();
        if(s.isEmpty())return 0;
        if(!s.matches("[0-9]+"))throw new IllegalArgumentException("重连次数须为非负整数（0 为不限）");
        try{return Integer.parseInt(s);}
        catch(NumberFormatException bad){throw new IllegalArgumentException("重连次数过大");}
    }
    static int validate(int value){
        if(value<0)throw new IllegalArgumentException("重连次数须为非负整数（0 为不限）");
        return value;
    }
    static long delayMillis(int ordinal){
        return ordinal>=6?30000L:1000L<<Math.max(0,ordinal-1);
    }
    static List<String> argv(List<String> original,int limit,int used){
        validate(limit);validate(used);
        if(limit!=0&&used>limit)throw new IllegalArgumentException("reconnect budget exhausted");
        ArrayList<String> out=new ArrayList<>(original);
        out.add("--reconnect-max-attempts="+limit);
        out.add("--reconnect-attempts-used="+used);
        return out;
    }
    /** Synchronized between Java owner main Handler and its native stdout reader. */
    static final class Budget {
        final int limit;
        private int used;
        private long notBefore;
        private boolean exhausted;
        Budget(int limit){this.limit=validate(limit);}
        synchronized int used(){return used;}
        synchronized boolean canReserve(){return !exhausted&&(limit==0||used<limit);}
        synchronized int nextOrdinal(){return used==Integer.MAX_VALUE?used:used+1;}
        synchronized int reserve(){
            if(!canReserve())return -1;
            if(used<Integer.MAX_VALUE)used++;
            return used;
        }
        synchronized long retryDelay(){return delayMillis(nextOrdinal());}
        synchronized long notBefore(){return notBefore;}
        synchronized void deferAfterFailure(long now){notBefore=now+retryDelay();}
        synchronized void reset(){used=0;notBefore=0;exhausted=false;}
        synchronized boolean observeNativeRetry(String line){
            Matcher m=RETRY.matcher(line);
            if(!m.find())return false;
            try{
                int count=Integer.parseInt(m.group(1)),wireLimit=Integer.parseInt(m.group(2));
                if(wireLimit!=limit||count<=0||(limit!=0&&count>limit))return false;
                used=Math.max(used,count);
                return true;
            }catch(NumberFormatException bad){return false;}
        }
        synchronized boolean observeNativeExhausted(String line){
            Matcher m=EXHAUSTED.matcher(line);
            if(!m.find())return false;
            try{
                int wireLimit=Integer.parseInt(m.group(1)),count=Integer.parseInt(m.group(2));
                if(limit==0||wireLimit!=limit||count!=limit)return false;
                used=Math.max(used,count);exhausted=true;return true;
            }catch(NumberFormatException bad){return false;}
        }
    }
}
