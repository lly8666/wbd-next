package org.wbdnext.rootclient;

/** Lives on the service main looper, and exists only after a fully joined Stop. */
final class RootNetworkRecoveryPlan {
    static final int OFF=0,FOREGROUND=1,BACKGROUND=2;
    private static final long[] DELAYS={450,1200,2800};
    private int attempts;
    static int mode(boolean foreground,boolean background){
        return background?BACKGROUND:foreground?FOREGROUND:OFF;
    }
    static boolean enabled(int mode,boolean visible){
        return mode==BACKGROUND||(mode==FOREGROUND&&visible);
    }
    long delayMillis(){return attempts<DELAYS.length?DELAYS[attempts]:-1;}
    void consume(){
        if(delayMillis()<0)throw new IllegalStateException("recovery attempts exhausted");
        attempts++;
    }
    static boolean platformColdRetry(String stage){
        return "NETWORK_CHANGED".equals(stage)||"DNS_RESOLUTION_FAILED".equals(stage)||
            "NO_COMPATIBLE_PEER".equals(stage)||"IPV4_SOURCE_UNAVAILABLE".equals(stage)||
            "IPV6_SOURCE_UNAVAILABLE".equals(stage);
    }
    static boolean nativeColdRetry(String stage,boolean tunAttempted,boolean coldSent){
        return !tunAttempted&&!coldSent&&
            ("BOOTSTRAP_DNS".equals(stage)||"PHYSICAL_DNS".equals(stage)||
             "MARKED_ROUTE_QUERY".equals(stage)||"MARKED_ROUTE_INTERFACE".equals(stage)||
             "MARKED_ROUTE_SOURCE".equals(stage));
    }
}
