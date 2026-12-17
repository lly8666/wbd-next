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
        require(RootReleaseCopy.dns("\nselected_local_dns_route=APPLIED_SELECTED_LOCAL_RULE_ONLY\n","system",true).contains("局域网"));
        require(RootReleaseCopy.dns("managed_app_dns=DOMAIN\n","physical",true).equals("当前配置：直连解析\n本次连接：按域名分流"));
        require(RootReleaseCopy.dns("managed_app_dns=TUNNEL\n","cn",false).equals("当前配置：按域名分流"));
        require(!RootReleaseCopy.dns("managed_app_dns=secret\n","invalid",true).contains("secret"));
    }
}
