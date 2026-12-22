package org.wbdnext.rootclient;

/**
 * Only original-Go markers at a line's beginning, optionally after
 * Go's exact default yyyy/mm/dd hh:mm:ss prefix. No substring matches
 * from an untrusted username, server hostname or native error message.
 * Cold-stage observation is not authenticated app-data evidence.
 */
final class OriginalGoMilestones {
    private OriginalGoMilestones() {}
    static boolean goTimePrefix(String s) {
        if(s.length()<20 || s.charAt(19)!=' ')return false;
        for(int i=0;i<19;i++){
            char c=s.charAt(i);
            if(i==4||i==7){if(c!='/')return false;}
            else if(i==10){if(c!=' ')return false;}
            else if(i==13||i==16){if(c!=':')return false;}
            else if(c<'0'||c>'9')return false;
        }
        return true;
    }
    static final String[] STARTUP_FAILURES={
        "NETWORK","MODE","CLAT","PHYSICAL_DNS","BOOTSTRAP_DNS","CLAT_ROUTE","ROOT_UID",
        "NETWORK_INTERFACE","SCOPE_SOCKET","SCOPE_BIND","SCOPE_MARK","MARKED_ROUTE_QUERY",
        "MARKED_ROUTE_READBACK","MARKED_ROUTE_INTERFACE","MARKED_ROUTE_SOURCE",
        "MTU","TUN_OPEN","TUN_POLICY","TUN_SHARED"
    };
    static boolean exact(String line,String marker){
        if(!matches(line,marker))return false;
        String body=line.trim();
        if(goTimePrefix(body))body=body.substring(20);
        return body.equals(marker);
    }
    static final String[] COLD_IPV6_PATH={"SOCKET_SOURCE","RX_FILTER_MATCH","RX_FRAME_REJECT",
        "RX_PARSE_REJECT","RX_ERROR","PEER_SEGMENT","INVALID_MSS","NO_ESTABLISH"};
    static final String[] COLD_IPV6_LINKS={"ETHERNET","NATIVE_L3","UNSUPPORTED"};
    static final String[] COLD_IPV6_FAILURES={"INTERFACE","LINK_TYPE","RX_SOCKET","RX_OPTIONS",
        "RX_FILTER","RX_BIND","TX_SOCKET","TX_DEVICE","TX_HDRINCL","TX_SOURCE","TX_NETWORK"};
    static String coldIPv6Class(String line,String marker,String[] allow){
        for(String value:allow)if(exact(line,"V4_PUBLIC_ANDROID_"+marker+" role=client class="+value))return value;
        return "";
    }
    static String startupFailure(String line){
        for(String stage:STARTUP_FAILURES)
            if(exact(line,"V4_PUBLIC_ANDROID_PRE_TUN_FAILED role=client class="+stage))return stage;
        return "";
    }
    static boolean matches(String line,String marker) {
        if(line==null||marker==null||marker.length()==0||
           line.length()>4096||line.indexOf('\n')>=0||
           line.indexOf('\r')>=0)return false;
        String body=line.trim();
        if(goTimePrefix(body))body=body.substring(20);
        return body.equals(marker)||body.startsWith(marker+" ");
    }
}
