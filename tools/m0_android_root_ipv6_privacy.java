package org.wbdnext.roottraffic;

import android.os.Bundle;
import android.system.ErrnoException;
import android.system.OsConstants;
import java.io.DataInputStream;
import java.io.EOFException;
import java.io.IOException;
import java.net.DatagramPacket;
import java.net.DatagramSocket;
import java.net.Inet6Address;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.nio.charset.StandardCharsets;
import java.util.Arrays;
import java.util.Locale;

/** Ordinary, default-unbound IPv6 literals only. No DNS lookup or socket mark. */
final class IPv6Privacy {
    private static final int PORT=38189;
    private static final byte[] ORIGIN={(byte)0xfd,0x42,0x0b,0x0d,0,0x79,0,0,0,0,0,0,0,0,0,0x20};
    private static final byte[] WLAN={(byte)0xfd,0x42,0x0b,0x0d,0,0x79,0,0,0,0,0,0,0,0,0,0x03};

    private static String unavailable(IOException err){
        for(Throwable e=err;e!=null;e=e.getCause()){
            if(e instanceof SocketTimeoutException)return "TIMEOUT";
            if(e instanceof ErrnoException){
                int code=((ErrnoException)e).errno;
                if(code==OsConstants.EACCES || code==OsConstants.EPERM)return "DENIED";
                if(code==OsConstants.ENETUNREACH || code==OsConstants.EHOSTUNREACH)return "NO_ROUTE";
            }
            String text=e.getMessage()==null?"":e.getMessage().toLowerCase(Locale.ROOT);
            if(text.contains("permission denied")||text.contains("operation not permitted")||
                text.contains("eacces")||text.contains("eperm"))return "DENIED";
            if(text.contains("network is unreachable")||text.contains("no route to host")||
                text.contains("enetunreach")||text.contains("ehostunreach"))return "NO_ROUTE";
            if(e.getCause()==e)break;
        }
        return "OTHER_IO";
    }
    private static byte[] expected(byte[] req){
        byte[] out=req.clone();
        for(int i=0;i<out.length;i++)out[i]^=0x5a;
        return out;
    }
    private static boolean wifi(InetAddress address){
        return address instanceof Inet6Address && Arrays.equals(address.getAddress(),WLAN);
    }
    private static String tcp(InetSocketAddress target,byte[] req){
        boolean connected=false;
        try(Socket s=new Socket()){
            s.connect(target,3000);
            connected=true;
            if(!wifi(s.getLocalAddress()))return "OTHER_SOURCE";
            s.setSoTimeout(3000);
            s.getOutputStream().write(req);
            s.shutdownOutput();
            byte[] received=new byte[req.length];
            DataInputStream input=new DataInputStream(s.getInputStream());
            input.readFully(received);
            return Arrays.equals(expected(req),received) && input.read()==-1 ? "PASS" : "WRONG_PAYLOAD";
        }catch(EOFException error){
            return "WRONG_PAYLOAD";
        }catch(IOException error){
            return connected?"IO_AFTER_CONNECT":unavailable(error);
        }
    }
    private static String udp(InetSocketAddress target,byte[] req){
        try(DatagramSocket s=new DatagramSocket(null)){
            s.connect(target);
            s.setSoTimeout(3000);
            s.send(new DatagramPacket(req,req.length));
            if(!wifi(s.getLocalAddress()))return "OTHER_SOURCE";
            DatagramPacket reply=new DatagramPacket(new byte[req.length+1],req.length+1);
            s.receive(reply);
            return reply.getLength()==req.length &&
                Arrays.equals(expected(req),Arrays.copyOf(reply.getData(),reply.getLength()))?"PASS":"WRONG_PAYLOAD";
        }catch(IOException error){
            return unavailable(error);
        }
    }
    static void run(Bundle args,Bundle out) throws Exception {
        String nonce=args.getString("privacy_nonce");
        if(nonce==null || !nonce.matches("[0-9a-f]{16}"))
            throw new IllegalArgumentException("invalid owned privacy token");
        InetSocketAddress target=new InetSocketAddress(Inet6Address.getByAddress(null,ORIGIN,-1),PORT);
        out.putString("ipv6_privacy_socket","default-unbound-ipv6-literal");
        // No packet is sent. A late OUTPUT rejection cannot satisfy this test.
        java.io.FileDescriptor fd=android.system.Os.socket(OsConstants.AF_INET6,OsConstants.SOCK_DGRAM,0);
        try{
            android.system.Os.connect(fd,target.getAddress(),target.getPort());
            out.putString("ipv6_route_probe","OK");
        }catch(ErrnoException err){
            out.putString("ipv6_route_probe",err.errno==OsConstants.ENETUNREACH?"UNREACHABLE":"OTHER");
        }finally{
            android.system.Os.close(fd);
        }
        out.putString("ipv6_privacy_tcp",tcp(target,("TCP-"+nonce).getBytes(StandardCharsets.US_ASCII)));
        out.putString("ipv6_privacy_udp",udp(target,("UDP-"+nonce).getBytes(StandardCharsets.US_ASCII)));
    }
}
