package org.wbdnext.rootclient;

import java.util.LinkedHashMap;
import java.util.Map;

final class RootNormalFecBrief {
    static final String PREFIX="NORMAL_NATIVE_READBACK ";
    private static final String[][] SPECS={
        {"MTU","outer_config","path_budget_mtu","tun_mtu"},
        {"FEC2_READBACK","mode","profile","requested","applied","pending"},
        {"FEC2_M1_INGRESS","read_ipv4"},
        {"FEC2_M1_STAGE","queued","not_ready","oversize"},
        {"FEC2_RX_PROOF","source_seen","source_accepted","systematic_tun","decoder_rejected"}
    };
    private static final String[] MODES={"off","fixed","auto"};
    private static final String[] MODE_EVENTS={"REQUEST_MODE_NORMAL_OFF","REQUEST_MODE_NORMAL_FIXED","REQUEST_MODE_NORMAL_AUTO"};
    private final String[][] last=new String[MODE_EVENTS.length][];
    private String[] current;
    private boolean started;

    private static boolean valid(String key,String s){
        if(key.equals("pending"))return s.equals("true")||s.equals("false");
        if(key.equals("mode"))return s.equals("off")||s.equals("fixed")||s.equals("auto");
        return s.length()<=20&&s.matches("0|[1-9][0-9]*");
    }

    static String fromNative(String line){
        if(line==null||line.length()>1024||line.indexOf('\r')>=0||line.indexOf('\n')>=0)return null;
        int at=OriginalGoMilestones.goTimePrefix(line)?20:0;
        for(String[] spec:SPECS){
            String marker="V4_PUBLIC_"+spec[0]+" role=client ";
            if(!line.startsWith(marker,at))continue;
            Map<String,String> found=new LinkedHashMap<>();
            for(String word:line.substring(at+marker.length()).split(" ")){
                for(int i=1;i<spec.length;i++){
                    String key=spec[i];
                    if(!word.startsWith(key+"="))continue;
                    String value=word.substring(key.length()+1);
                    if(!valid(key,value)||found.put(key,value)!=null)return null;
                }
            }
            StringBuilder out=new StringBuilder(spec[0]);
            for(int i=1;i<spec.length;i++){
                String key=spec[i],value=found.get(key);
                if(value==null)return null;
                out.append(' ').append(key).append('=').append(value);
            }
            return out.toString();
        }
        return null;
    }

    void event(String event){
        if(event.equals("START_REQUESTED")||event.equals("UI_START_TAPPED")){
            started=event.equals("START_REQUESTED");current=null;return;
        }
        if(!started)return;
        if(event.startsWith("REQUEST_MODE_")){
            current=null;
            for(int i=0;i<MODE_EVENTS.length;i++)
                if(event.equals(MODE_EVENTS[i]))last[i]=current=new String[SPECS.length];
        }
    }
    void sample(String typed){
        if(current==null||typed==null||typed.length()>260)return;
        String[] words=typed.split(" ",-1);
        for(int i=0;i<SPECS.length;i++){
            String[] spec=SPECS[i];
            if(!words[0].equals(spec[0])||words.length!=spec.length)continue;
            for(int j=1;j<spec.length;j++){
                String key=spec[j],word=words[j];
                if(!word.startsWith(key+"=")||!valid(key,word.substring(key.length()+1)))return;
            }
            current[i]=typed;
        }
    }
    void append(StringBuilder out){
        for(int i=0;i<MODES.length;i++){
            if(last[i]==null)continue;
            out.append("normal_").append(MODES[i]).append("_native_readbacks:");
            boolean any=false;
            for(String s:last[i])if(s!=null){out.append(any?" | ":" ").append(s);any=true;}
            if(!any)out.append(" NOT_OBSERVED");
            out.append('\n');
        }
    }
}
