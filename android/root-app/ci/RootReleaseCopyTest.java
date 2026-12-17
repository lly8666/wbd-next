package org.wbdnext.rootclient;

public final class RootReleaseCopyTest {
    private static void require(boolean pass){if(!pass)throw new AssertionError();}
    public static void main(String[] argv){
        require(!RootReleaseCopy.showStopAction(false,false));
        require(RootReleaseCopy.showStopAction(true,false)&&RootReleaseCopy.showStopAction(false,true));
        require(!RootReleaseCopy.showFooter(null)&&!RootReleaseCopy.showFooter("  "));
        require(!RootReleaseCopy.showFooter(RootReleaseCopy.status("",false,false,false)));
        require(!RootReleaseCopy.showFooter(RootReleaseCopy.status("",true,true,false)));
        require(RootReleaseCopy.showFooter(RootReleaseCopy.status("STOP_REQUESTED",false,true,false)));
        require(RootReleaseCopy.showFooter(RootReleaseCopy.status("START_REFUSED",false,false,false)));
        require(RootReleaseCopy.transport("game4-fixed").startsWith("Game 4"));
        require(!RootReleaseCopy.transport("blackbox-secret").contains("secret"));
        require(!RootReleaseCopy.status("NOT_RUNNING (actual device NOT_QUALIFIED)",false,false,false).contains("NOT_"));
        require(!RootReleaseCopy.status("ROOT_OR_NATIVE_FAILURE: sensitive-info",false,false,false).contains("sensitive"));
        require(!RootReleaseCopy.status("AUTHORIZING_ROOT",false,true,true).equals(RootReleaseCopy.status("",true,true,false)));
        require(!RootReleaseCopy.dns("selected_local_dns_route=APPLIED_SELECTED_LOCAL_RULE_ONLY\n").equals(
            RootReleaseCopy.dns("selected_local_dns_route=UNAVAILABLE\n")));
        require(!RootReleaseCopy.dns("selected_local_dns_route=secret\n").contains("secret"));
    }
}
