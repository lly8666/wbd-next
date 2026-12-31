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
        check(RootReconnectPolicy.parse(null)==0&&RootReconnectPolicy.parse("0")==0&&RootReconnectPolicy.parse("7")==7,"0 default infinite, positive additional");
        try{RootReconnectPolicy.parse("-1");throw new AssertionError("negative limit");}catch(IllegalArgumentException expected){}
        check(RootReconnectPolicy.delayMillis(1)==1000&&RootReconnectPolicy.delayMillis(2)==2000&&RootReconnectPolicy.delayMillis(3)==4000&&
            RootReconnectPolicy.delayMillis(4)==8000&&RootReconnectPolicy.delayMillis(5)==16000&&RootReconnectPolicy.delayMillis(6)==30000&&RootReconnectPolicy.delayMillis(999)==30000,"same bounded native/Java exponential retry");
        RootReconnectPolicy.Budget budget=new RootReconnectPolicy.Budget(3);
        RootNetworkRecoveryPlan first=new RootNetworkRecoveryPlan("wifi",1000,budget);
        check(first.next(1000)==6000&&!first.take(5999)&&first.take(6000),"actual path stable five seconds; first repeat");
        first.backoff(6100);
        check(!first.take(8099)&&first.take(8100),"second retry uses 2s backoff");
        first.backoff(8200);
        RootNetworkRecoveryPlan latest=new RootNetworkRecoveryPlan("ethernet",8300,budget);
        check(!latest.same("wifi")&&latest.same("ethernet")&&!latest.take(13299)&&latest.take(13300),
            "path change preserves same used budget and stable authorization");
        check(latest.next(13301)==-1&&budget.used()==3,"exactly N additional tries, not N per path");
        check(RootReconnectPolicy.argv(java.util.Collections.emptyList(),3,3).equals(java.util.Arrays.asList("--reconnect-max-attempts=3","--reconnect-attempts-used=3")),"native handoff can represent zero remaining without infinite 0");
        try{RootReconnectPolicy.argv(java.util.Collections.emptyList(),3,4);throw new AssertionError("over budget native launch");}catch(IllegalArgumentException expected){}
        budget.reset();
        check(budget.used()==0&&budget.canReserve(),"actual native READY resets episode");
        check(budget.observeNativeRetry("WBD_RECONNECT_RETRY attempt=2 limit=3 delay_ms=2000")&&budget.used()==2,"native used count survives physical handoff");
        check(budget.observeNativeExhausted("WBD_RECONNECT_EXHAUSTED limit=3 attempts=3")&&!budget.canReserve(),"native limit cannot restart Java");
        RootReconnectPolicy.Budget infinite=new RootReconnectPolicy.Budget(0);
        RootNetworkRecoveryPlan waiting=new RootNetworkRecoveryPlan("cell",30000,infinite);
        check(waiting.next(1000000)==35000&&infinite.used()==0,"no idle timeout or charged attempts without authorized path");
        for(int i=0;i<100;i++)check(infinite.reserve()==i+1,"0 has no fixed retry cliff");
        check(RootNetworkRecoveryPlan.platformColdRetry("DNS_RESOLUTION_FAILED"),"explicit resolver transient");
        check(!RootNetworkRecoveryPlan.platformColdRetry("IPV6_CLAT_ONLY")&&!RootNetworkRecoveryPlan.platformColdRetry("AUTH_FAILED"),"permanent failures cannot be retried");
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
