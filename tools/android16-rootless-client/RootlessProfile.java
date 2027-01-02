package org.wbdnext.android.rootless;
import android.content.Context;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;
import org.json.JSONObject;
import org.wbdnext.rootclient.RootlessCompat;

/** Only cold application-owned configuration; no network authority, no fixture secrets. */
public final class RootlessProfile implements AutoCloseable {
    private static final Set<String> ACCEPTED=new HashSet<>(Arrays.asList("schema","profile_id","peer","peer_ip","peer_port","tls_server_name","username","password","route_key","route_key_hex","ca_pem","outer_mtu","mode","fec","cipher","tls_verify"));
    public final String id,peer,sni,user;public final int port,outerMtu,localPort;
    private byte[] password,routeKey,ca;private char[] rawKey;
    public String numericPeer;public long coldNetwork;
    private RootlessProfile(String id,String peer,String sni,int port,String user,String pass,String key,String pem,int mtu){
        this.id=id==null?UUID.randomUUID().toString().replace("-",""):id;
        if(!this.id.matches("[0-9a-f]{32}"))throw new IllegalArgumentException("配置标识不合法");
        this.peer=RootlessCompat.canonicalPeer(peer);
        this.sni=sni.trim();this.user=user.trim();
        if(this.sni.isEmpty()||this.sni.length()>253||this.sni.chars().anyMatch(x->Character.isWhitespace(x)||Character.isISOControl(x)))throw new IllegalArgumentException("需要独立TLS服务器名称");
        byte[] u=this.user.getBytes(StandardCharsets.UTF_8);
        if(u.length<1||u.length>128||this.user.indexOf('\0')>=0||this.user.indexOf('\n')>=0||this.user.indexOf('\r')>=0)throw new IllegalArgumentException("账号长度无效");
        password=pass.getBytes(StandardCharsets.UTF_8);
        if(password.length<1||password.length>512||pass.indexOf('\0')>=0||pass.indexOf('\n')>=0||pass.indexOf('\r')>=0)throw new IllegalArgumentException("密码长度无效");
        RootlessCompat.validateRouteKey(key);rawKey=key.toCharArray();
        String c=pem.trim();ca=c.getBytes(StandardCharsets.UTF_8);
        if(ca.length>1048576||(!c.isEmpty()&&(!c.startsWith("-----BEGIN CERTIFICATE-----")||c.contains("PRIVATE KEY"))))throw new IllegalArgumentException("仅接受公开证书PEM");
        if(port<1||port>65535||mtu<576||mtu>1500)throw new IllegalArgumentException("端口或MTU越界");
        this.port=port;outerMtu=mtu;localPort=40000+new java.security.SecureRandom().nextInt(20000);
    }
    public static RootlessProfile fromFields(String peer,String sni,int port,String user,String pw,String key,String pem,int mtu){return new RootlessProfile(null,peer,sni,port,user,pw,key,pem,mtu);}
    public static RootlessProfile readSelected(InputStream in)throws Exception{
        ByteArrayOutputStream out=new ByteArrayOutputStream();byte[] b=new byte[4096];
        for(int n;(n=in.read(b))!=-1;){if(out.size()+n>1100000)throw new IOException("配置文件过大");out.write(b,0,n);}
        byte[] raw=out.toByteArray();
        try{
            JSONObject j=new JSONObject(new String(raw,StandardCharsets.UTF_8));
            Iterator<String> keys=j.keys();while(keys.hasNext())if(!ACCEPTED.contains(keys.next()))throw new IllegalArgumentException("配置含本试验不支持字段");
            if(j.getInt("schema")!=1||!"normal".equals(j.optString("mode","normal"))||!"off".equals(j.optString("fec","off"))||
                !"chacha20-poly1305".equals(j.optString("cipher","chacha20-poly1305"))||!j.optBoolean("tls_verify",true))
                throw new IllegalArgumentException("本试验仅Normal Off/ChaCha/验证TLS");
            if(j.has("peer")&&j.has("peer_ip")||j.has("route_key")&&j.has("route_key_hex"))throw new IllegalArgumentException("重复连接字段");
            return new RootlessProfile(j.optString("profile_id",null),j.has("peer")?j.getString("peer"):j.getString("peer_ip"),j.getString("tls_server_name"),
                j.optInt("peer_port",443),j.getString("username"),j.getString("password"),j.has("route_key")?j.getString("route_key"):j.getString("route_key_hex"),j.optString("ca_pem",""),j.optInt("outer_mtu",1350));
        }finally{Arrays.fill(raw,(byte)0);Arrays.fill(b,(byte)0);}
    }
    /** Once, on the owner worker before native prepare and before VpnService establishes any TUN. */
    public synchronized void resolve(Context context)throws Exception{
        if(numericPeer!=null||rawKey==null)throw new IllegalStateException("配置已消费");
        RootlessCompat.Resolved r=RootlessCompat.resolve(context,peer);
        routeKey=RootlessCompat.routeKey(context,sni,new String(rawKey));
        Arrays.fill(rawKey,'\0');rawKey=null;
        if(!RootlessCompat.sameDefault(context,r.handle))throw new IllegalStateException("冷启动网络已改变");
        numericPeer=r.ipv4;coldNetwork=r.handle;
    }
    public synchronized byte[] passwordCopy(){if(password==null)throw new IllegalStateException("closed");return password.clone();}
    public synchronized byte[] routeKeyCopy(){if(routeKey==null)throw new IllegalStateException("not resolved");return routeKey.clone();}
    public synchronized byte[] caPemCopy(){if(ca==null)throw new IllegalStateException("closed");return ca.clone();}
    public synchronized String passwordText(){return new String(password,StandardCharsets.UTF_8);}
    public synchronized String routeText(){return new String(rawKey);}
    public synchronized String caText(){return new String(ca,StandardCharsets.UTF_8);}
    @Override public synchronized void close(){
        if(password!=null){Arrays.fill(password,(byte)0);password=null;}
        if(routeKey!=null){Arrays.fill(routeKey,(byte)0);routeKey=null;}
        if(rawKey!=null){Arrays.fill(rawKey,'\0');rawKey=null;}
        if(ca!=null){Arrays.fill(ca,(byte)0);ca=null;}
    }
}
