package org.wbdnext.rootclient;
import android.content.Context;
import android.net.ConnectivityManager;
import android.net.Network;
import android.net.NetworkCapabilities;

/** Only existing cold grammar/route key and public Android Network A lookup.
 * Compiled into the independent rootless APK; never invokes Root service. */
public final class RootlessCompat {
    private RootlessCompat(){}
    public static String canonicalPeer(String raw){
        String p=ServerAddress.canonical(raw);
        if(ServerAddress.isIPv6Literal(p))throw new IllegalArgumentException("本试验仅支持IPv4服务器");
        return p;
    }
    public static void validateRouteKey(String s){
        if(!RootRouteKeyV2.legacyHex(s))RootRouteKeyV2.validateShort(s);
    }
    public static byte[] routeKey(Context c,String sni,String raw)throws Exception{
        String hex=RootRouteKeyCache.resolve(c,sni,raw);
        byte[] b=new byte[32];
        for(int i=0;i<b.length;i++)b[i]=(byte)Integer.parseInt(hex.substring(2*i,2*i+2),16);
        return b;
    }
    private static boolean physical(ConnectivityManager cm,Network n){
        if(n==null)return false;
        NetworkCapabilities c=cm.getNetworkCapabilities(n);
        return c!=null&&!c.hasTransport(NetworkCapabilities.TRANSPORT_VPN)&&
            (c.hasTransport(NetworkCapabilities.TRANSPORT_WIFI)||c.hasTransport(NetworkCapabilities.TRANSPORT_CELLULAR)||c.hasTransport(NetworkCapabilities.TRANSPORT_ETHERNET));
    }
    public static final class Resolved {
        public final String ipv4;public final long handle;
        Resolved(String p,long h){ipv4=p;handle=h;}
    }
    public static Resolved resolve(Context context,String peer)throws Exception{
        ConnectivityManager cm=context.getSystemService(ConnectivityManager.class);
        Network n=cm==null?null:cm.getActiveNetwork();
        if(cm==null||!physical(cm,n))throw new IllegalStateException("需要当前非VPN实体网络");
        String ip=ServerAddress.isIPv4Literal(peer)?peer:PhysicalPeerIPv4Choice.select(n.getAllByName(peer));
        if(ip==null)throw new IllegalArgumentException("服务器没有有效IPv4地址");
        if(!sameDefault(context,n.getNetworkHandle()))throw new IllegalStateException("冷启动网络已改变");
        return new Resolved(ip,n.getNetworkHandle());
    }
    public static boolean sameDefault(Context context,long handle){
        ConnectivityManager cm=context.getSystemService(ConnectivityManager.class);
        Network n=cm==null?null:cm.getActiveNetwork();
        return cm!=null&&physical(cm,n)&&n.getNetworkHandle()==handle;
    }
}
