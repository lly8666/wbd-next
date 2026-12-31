package org.wbdnext.rootclient;

/** Lives on the service main looper, only after a fully joined Stop.
 * Path stabilization is not a reconnect attempt or a separate quota. */
final class RootNetworkRecoveryPlan {
    static final long SETTLE_MS=5000;
    private final String path;
    private final long stableAt;
    private final RootReconnectPolicy.Budget budget;
    RootNetworkRecoveryPlan(String path,long readyAt,RootReconnectPolicy.Budget budget){
        if(path==null||path.isEmpty()||readyAt<0||budget==null)throw new IllegalArgumentException("invalid ready network");
        this.path=path;this.stableAt=readyAt+SETTLE_MS;this.budget=budget;
    }
    boolean same(String value){return path.equals(value);}
    long next(long now){return budget.canReserve()?Math.max(stableAt,budget.notBefore()):-1;}
    boolean take(long now){
        long next=next(now);
        return next>=0&&now>=next&&budget.reserve()>0;
    }
    void backoff(long now){budget.deferAfterFailure(now);}
    static boolean startupDnsRetry(String stage,boolean existingRecovery,boolean stopping){
        return !existingRecovery&&!stopping&&"DNS_RESOLUTION_FAILED".equals(stage);
    }
    static boolean platformColdRetry(String stage){
        return "NETWORK_CHANGED".equals(stage)||"DNS_RESOLUTION_FAILED".equals(stage)||
            "NO_COMPATIBLE_PEER".equals(stage)||"IPV4_SOURCE_UNAVAILABLE".equals(stage)||
            "IPV6_SOURCE_UNAVAILABLE".equals(stage);
    }
}
