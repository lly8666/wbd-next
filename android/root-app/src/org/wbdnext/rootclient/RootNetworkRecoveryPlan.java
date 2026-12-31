package org.wbdnext.rootclient;

/** Lives on the service main looper, and exists only after a fully joined Stop. */
final class RootNetworkRecoveryPlan {
    static final long SETTLE_MS=5000,WINDOW_MS=30000;
    static final int MAX_ATTEMPTS=3;
    private final String path;
    private final long readyAt;
    private long earliest;
    private int attempts;
    RootNetworkRecoveryPlan(String path,long readyAt){
        if(path==null||path.isEmpty()||readyAt<0)throw new IllegalArgumentException("invalid ready network");
        this.path=path;this.readyAt=readyAt;earliest=readyAt+SETTLE_MS;
    }
    boolean same(String value){return path.equals(value);}
    long deadline(){return readyAt+WINDOW_MS;}
    boolean expired(long now){return now>=deadline();}
    long next(long now){return attempts>=MAX_ATTEMPTS||expired(now)||earliest>=deadline()?-1:earliest;}
    boolean take(long now){
        long next=next(now);
        if(next<0||now<next)return false;
        attempts++;
        return true;
    }
    void backoff(long now){earliest=now+(attempts<=1?1000:2000);}
    static boolean startupDnsRetry(String stage,boolean existingRecovery,boolean stopping){
        return !existingRecovery&&!stopping&&"DNS_RESOLUTION_FAILED".equals(stage);
    }
    static long startupDnsBackoffMillis(int failures){
        return Math.min(15000L,1000L<<Math.min(4,Math.max(0,failures)));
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
