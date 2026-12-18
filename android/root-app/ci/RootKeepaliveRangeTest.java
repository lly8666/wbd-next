package org.wbdnext.rootclient;

import java.util.Arrays;

public final class RootKeepaliveRangeTest {
    private static void expect(String input,int minimum,int maximum) {
        if(!Arrays.equals(new int[]{minimum,maximum},RootKeepaliveRange.parse(input))) {
            throw new AssertionError("range: "+input);
        }
    }

    private static void bad(String input) {
        try { RootKeepaliveRange.parse(input); }
        catch(IllegalArgumentException expected) { return; }
        throw new AssertionError("accepted invalid range: "+input);
    }

    public static void main(String[] args) {
        expect("",0,0);
        expect("10-20",10,20);
        expect("18 – 18",18,18);
        expect("1-3600",1,3600);
        bad("30");
        bad("0-0");
        bad("1-3601");
        bad("19-18");
        bad("15-20,30");
    }
}

