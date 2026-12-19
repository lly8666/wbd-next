package org.wbdnext.rootclient;

public final class NetworkScopeGateTest {
    private static void check(boolean value,String which){
        if(!value)throw new AssertionError(which);
    }
    public static void main(String[] args){
        NetworkScopeGate old=new NetworkScopeGate(71);
        check(old.newDefault(82,82,true),"validated new default while old still exists");
        check(!old.newDefault(82,82,false),"not yet validated");
        check(!old.newDefault(82,71,true),"default already moved back");
        check(!old.newDefault(71,71,true),"same owner");
        check(!old.newDefault(0,0,true),"no default");
        check(!old.lost(82)&&old.lost(71),"physical loss remains selected-only");
        old.close();
        check(!old.newDefault(82,82,true)&&!old.lost(71),"retired owner is inert");
        NetworkScopeGate current=new NetworkScopeGate(82);
        check(current.newDefault(71,71,true),"reverse switch");
    }
}
