package org.wbdnext.rootclient;

import java.util.ArrayList;
import java.util.List;

/** Cold native-owner option only. Zero never enables a Java or native timer. */
final class RootColdRotation {
    // Preserve the existing saved profile values and the opt-in default.
    static int validateMinutes(int minutes){
        switch(minutes){
            case 0:case 5:case 15:case 30:return minutes;
            default:throw new IllegalArgumentException("rotation interval 0/5/15/30 minutes");
        }
    }
    static List<String> withNativeInterval(List<String> args,int minutes){
        validateMinutes(minutes);
        if(minutes==0)return args;
        List<String> result=new ArrayList<>(args);
        result.add("--rotation-interval="+minutes+"m");
        return result;
    }
}
