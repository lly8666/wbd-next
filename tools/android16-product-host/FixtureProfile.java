package org.wbdnext.android.lab.h3452;
import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import org.json.JSONObject;

/** Ephemeral in-memory H3440 fixture credentials; never parcel, print or embed. */
public final class FixtureProfile implements AutoCloseable {
 public static final String PEER="10.248.79.2",SERVER_NAME="wbd-listen.example.test",USER="bench";
 public static final int PEER_PORT=443,LOCAL_PORT=44100;
 public final String id;private char[] password;private byte[] routeKey,ca;
 private FixtureProfile(String i,char[] p,byte[] r,byte[] c){id=i;password=p;routeKey=r;ca=c;}
 public static FixtureProfile readSelected(InputStream selected)throws Exception{
  ByteArrayOutputStream out=new ByteArrayOutputStream();byte[] b=new byte[4096];for(int n;(n=selected.read(b))!=-1;){if(out.size()+n>32768)throw new IOException("profile size");out.write(b,0,n);}
  byte[] raw=out.toByteArray();
  try{JSONObject j=new JSONObject(new String(raw,StandardCharsets.UTF_8));
   String i=j.getString("profile_id"),p=j.getString("password"),hex=j.getString("route_key_hex"),pem=j.getString("ca_pem");
   if(j.getInt("schema")!=1||!i.matches("[0-9a-f]{32}")||!PEER.equals(j.getString("peer_ip"))||PEER_PORT!=j.getInt("peer_port")||!SERVER_NAME.equals(j.getString("tls_server_name"))||!USER.equals(j.getString("username"))||!p.matches("[0-9a-f]{32}")||!hex.matches("[0-9a-f]{64}")||pem.contains("PRIVATE KEY")||!pem.contains("-----BEGIN CERTIFICATE-----"))throw new IOException("not owned fixture profile");
   byte[] k=new byte[32];for(int x=0;x<32;x++)k[x]=(byte)Integer.parseInt(hex.substring(2*x,2*x+2),16);
   return new FixtureProfile(i,p.toCharArray(),k,pem.getBytes(StandardCharsets.US_ASCII));
  }finally{Arrays.fill(raw,(byte)0);Arrays.fill(b,(byte)0);}
 }
 public synchronized char[] passwordCopy(){if(password==null)throw new IllegalStateException("closed");return password.clone();}
 public synchronized byte[] routeKeyCopy(){if(routeKey==null)throw new IllegalStateException("closed");return routeKey.clone();}
 public synchronized byte[] caPemCopy(){if(ca==null)throw new IllegalStateException("closed");return ca.clone();}
 @Override public synchronized void close(){if(password!=null){Arrays.fill(password,'\0');password=null;}if(routeKey!=null){Arrays.fill(routeKey,(byte)0);routeKey=null;}if(ca!=null){Arrays.fill(ca,(byte)0);ca=null;}}
 @Override public String toString(){return "FixtureProfile[id="+id+"]";}
}
