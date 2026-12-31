package org.wbdnext.rootclient;

public final class RootNetworkRecoveryPlanTest {
    private static void check(boolean value,String why){
        if(!value)throw new AssertionError(why);
    }
    public static void main(String[] ignored){
        check(RootBackgroundSetting.DEFAULT_ENABLED,"new/unset background retention defaults enabled");
        check(RootBackgroundSetting.retain(true,true,false),"swipe keeps the existing active owner");
        check(!RootBackgroundSetting.retain(false,true,false),"saved explicit false still stops on swipe");
        check(!RootBackgroundSetting.retain(true,true,true)&&!RootBackgroundSetting.retain(true,false,false),"Stop or no owner cannot restart");
        check(RootNetworkRecoveryPlan.startupDnsRetry("DNS_RESOLUTION_FAILED",false,false),"pre-su selected DNS waits");
        check(!RootNetworkRecoveryPlan.startupDnsRetry("DNS_RESOLUTION_FAILED",true,false),"existing recovery window owns its retries");
        check(!RootNetworkRecoveryPlan.startupDnsRetry("DNS_RESOLUTION_FAILED",false,true),"explicit Stop cancels startup retry");
        check(!RootNetworkRecoveryPlan.startupDnsRetry("NETWORK_CHANGED",false,false)&&!RootNetworkRecoveryPlan.startupDnsRetry("NO_COMPATIBLE_PEER",false,false),"no retry on stale path or incompatible family");
        check(RootNetworkRecoveryPlan.startupDnsBackoffMillis(0)==1000&&RootNetworkRecoveryPlan.startupDnsBackoffMillis(1)==2000&&RootNetworkRecoveryPlan.startupDnsBackoffMillis(2)==4000&&RootNetworkRecoveryPlan.startupDnsBackoffMillis(999)==15000,"bounded exponential startup DNS retry");
        RootNetworkRecoveryPlan window=new RootNetworkRecoveryPlan("wifi",1000);
        check(window.deadline()==31000 && window.next(1000)==6000,"30s includes the first 5s");
        check(!window.take(5999)&&window.take(6000),"never connect before five seconds");
        window.backoff(6100);
        check(!window.take(7099)&&window.take(7100),"one-second second-attempt backoff");
        window.backoff(7200);
        check(!window.take(9199)&&window.take(9200)&&!window.take(9300),"at most three attempts");
        RootNetworkRecoveryPlan timeout=new RootNetworkRecoveryPlan("cell",30000);
        check(timeout.take(59999)&&!timeout.take(60000)&&timeout.expired(60000),"absolute cutoff");
        timeout.backoff(60000);
        check(timeout.next(60000)==-1,"no retry extends the deadline");
        RootNetworkRecoveryPlan latest=new RootNetworkRecoveryPlan("ethernet",32000);
        check(!latest.same("cell")&&latest.same("ethernet")&&!latest.take(36999)&&latest.take(37000),
            "new physical path has independent settle time");
        check(RootNetworkRecoveryPlan.platformColdRetry("DNS_RESOLUTION_FAILED"),"explicit resolver transient");
        check(!RootNetworkRecoveryPlan.platformColdRetry("IPV6_CLAT_ONLY"),"invalid family cannot be retried");
        check(RootNetworkRecoveryPlan.nativeColdRetry("BOOTSTRAP_DNS",false,false),"explicit DNS before native handshake");
        check(!RootNetworkRecoveryPlan.nativeColdRetry("BOOTSTRAP_DNS",true,false),"never retry after TUN ownership begins");
        check(!RootNetworkRecoveryPlan.nativeColdRetry("BOOTSTRAP_DNS",false,true),"never retry after SYN");
        check(!RootNetworkRecoveryPlan.nativeColdRetry("POLICY_REJECTED",false,false),"authentication/policy cannot restart");
        check(!RootNetworkRecoveryPlan.nativeColdRetry("ROOT_UID",false,false),"Root scope cannot restart");
        check(RootM0ConnectionOptions.ROOT_TUN_TX_QUEUE==2048&&RootM0ConnectionOptions.DEFAULT_OUTER_REPAIR,"fixed user defaults");
        for(String mode:new String[]{"normal","fec-fixed","fec-auto","game2","game4","game2-fixed","game4-fixed"}){
            RootKeepaliveRange.validateMode(mode,0,0);
            RootKeepaliveRange.validateMode(mode,1,2);
            RootKeepaliveRange.validateMode(mode,30,30);
        }
        RootKeepaliveRange.validateMode("normal",30,120);
        try{
            RootKeepaliveRange.validateMode("game2",5,60);
            throw new AssertionError("Game must not outlast existing peer's cadence");
        }catch(IllegalArgumentException expected){}
        System.out.println("H3107_NETWORK_RECOVERY_AND_KEEPALIVE_HOST_CONTRACT_PASS");
    }
}
