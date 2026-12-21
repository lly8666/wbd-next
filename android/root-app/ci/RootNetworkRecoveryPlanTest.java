package org.wbdnext.rootclient;

public final class RootNetworkRecoveryPlanTest {
    private static void check(boolean value,String why){
        if(!value)throw new AssertionError(why);
    }
    public static void main(String[] ignored){
        int front=RootNetworkRecoveryPlan.mode(true,false);
        int back=RootNetworkRecoveryPlan.mode(false,true);
        check(!RootNetworkRecoveryPlan.enabled(RootNetworkRecoveryPlan.mode(false,false),true),"off even while visible");
        check(RootNetworkRecoveryPlan.enabled(front,true)&&!RootNetworkRecoveryPlan.enabled(front,false),"foreground only");
        check(RootNetworkRecoveryPlan.enabled(back,true)&&RootNetworkRecoveryPlan.enabled(back,false),"foreground and background");
        check(RootNetworkRecoveryPlan.mode(true,true)==back,"old background request takes precedence");
        RootNetworkRecoveryPlan plan=new RootNetworkRecoveryPlan();
        long prior=0;
        for(int i=0;i<3;i++){
            check(plan.delayMillis()>prior,"three ordered settling/backoff delays");
            prior=plan.delayMillis();plan.consume();
        }
        check(plan.delayMillis()<0,"no fourth attempt");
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
        System.out.println("H3106_NETWORK_RECOVERY_AND_KEEPALIVE_HOST_CONTRACT_PASS");
    }
}
