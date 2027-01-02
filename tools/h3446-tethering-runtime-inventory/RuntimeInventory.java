package org.wbdnext.rootlessprobe;
import android.os.Build;
import android.os.Process;
import java.lang.reflect.*;
import java.util.*;
import org.json.*;

/** Read-only reflection surface under genuine shell; no method invocation or policy change. */
public final class RuntimeInventory {
    public static void main(String[] args)throws Exception {
        JSONObject out=new JSONObject();out.put("sdk",Build.VERSION.SDK_INT);out.put("type",Build.TYPE);
        out.put("fingerprint",Build.FINGERPRINT);out.put("uid",Process.myUid());
        out.put("scope","READ_ONLY_NORMAL_REFLECTION");
        if(Process.myUid()!=2000 || Build.VERSION.SDK_INT!=35 || !Build.FINGERPRINT.contains("google/sdk_gcar_")){
            out.put("verdict","FIXTURE_SCOPE_NOT_MET");System.out.println("H3446_JSON="+out);return;
        }
        JSONObject classes=new JSONObject();
        for(String n:new String[]{
                "android.net.TetheringManager","android.net.TetheringManager$TetheringRequest$Builder",
                "android.net.TetheringManager$TetheringRequest","android.net.TetheringRequestParcel",
                "android.net.ITetheringConnector","com.android.networkstack.tethering.Tethering"}){
            JSONObject j=new JSONObject();
            try{
                Class<?> cls=Class.forName(n);j.put("class",cls.getName());
                try{
                    JSONArray methods=new JSONArray();
                    Method[] mm=cls.getDeclaredMethods();
                    for(Method m:mm){
                        String k=m.getName().toLowerCase(Locale.ROOT);
                        if(n.endsWith("TetheringManager")||n.endsWith("ITetheringConnector")||n.endsWith(".Tethering")){
                            if(!k.contains("virtual")&&!k.contains("interface")&&!k.contains("starttethering"))continue;
                        }
                        methods.put(m.toGenericString());
                    }
                    j.put("declared_visible_methods",methods);
                }catch(Throwable t){j.put("methods_error",t.toString());}
                try{
                    JSONArray fields=new JSONArray();
                    for(Field f:cls.getDeclaredFields()){
                        String k=f.getName().toLowerCase(Locale.ROOT);
                        if(n.endsWith("TetheringManager")||n.endsWith("ITetheringConnector")||n.endsWith(".Tethering")){
                            if(!k.contains("virtual")&&!k.contains("interface")&&!k.contains("iface"))continue;
                        }
                        fields.put(f.toGenericString());
                    }
                    j.put("declared_visible_fields",fields);
                }catch(Throwable t){j.put("fields_error",t.toString());}
            }catch(Throwable t){j.put("class_error",t.toString());}
            classes.put(n,j);
        }
        out.put("classes",classes);out.put("verdict","INVENTORY_ONLY");
        System.out.println("H3446_JSON="+out);System.out.flush();
    }
}
