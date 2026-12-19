package org.wbdnext.rootclient;

public final class NetworkScopeGateTest {
    private static void check(boolean value,String which){
        if(!value)throw new AssertionError(which);
    }
    public static void main(String[] args){
        NetworkScopeGate old=new NetworkScopeGate(71,71);
        check(!old.newDefault(82,82,false),"not yet validated");
        check(!old.newDefault(82,71,true),"old queued default does not match the current default");
        check(!old.newDefault(0,0,true),"no default");
        check(old.newDefault(82,82,true),"validated new default while old still exists");
        check(!old.newDefault(82,82,true),"duplicate default callback");
        check(!old.newDefault(71,71,true),"a return to the owned Network needs no restart");
        check(old.newDefault(82,82,true),"a subsequent actual move is still actionable");
        check(!old.lost(82)&&old.lost(71),"physical loss remains selected-only");
        old.close();
        check(!old.newDefault(82,82,true)&&!old.lost(71),"retired owner is inert");

        NetworkScopeGate deliberate=new NetworkScopeGate(71,82);
        check(!deliberate.newDefault(82,82,true),"different default already present at Start is not a move");
        check(!deliberate.newDefault(71,71,true),"default moves to the physically selected Network");
        check(deliberate.newDefault(82,82,true),"later real switch to original default");
        NetworkScopeGate noDefault=new NetworkScopeGate(71,0);
        check(noDefault.newDefault(82,82,true),"a formerly absent default can become available");
    }
}
