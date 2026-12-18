package org.wbdnext.roottraffic;

import android.os.Bundle;
import java.io.ByteArrayInputStream;
import java.io.EOFException;
import java.io.IOException;
import java.net.InetAddress;
import java.net.InetSocketAddress;
import java.net.Socket;
import java.net.SocketTimeoutException;
import java.security.KeyStore;
import java.security.cert.Certificate;
import java.security.cert.CertificateException;
import java.security.cert.CertificateFactory;
import java.util.Arrays;
import java.util.Base64;
import java.util.Collections;
import java.util.Locale;
import javax.net.ssl.SNIHostName;
import javax.net.ssl.SSLContext;
import javax.net.ssl.SSLParameters;
import javax.net.ssl.SSLPeerUnverifiedException;
import javax.net.ssl.SSLSocket;
import javax.net.ssl.TrustManagerFactory;

/** Ordinary App TLS; the ephemeral fixture CA is scoped to this test TLS context. */
final class OwnedHttps {
    private static final int TLS_PORT=45918;
    private static final int RESET_PORT=45919;

    private static void require(boolean condition,String message){
        if(!condition)throw new IllegalStateException(message);
    }

    private static SSLContext context(String caDer) throws Exception {
        require(caDer!=null&&caDer.length()<=4096,"fixture CA required");
        Certificate root=CertificateFactory.getInstance("X.509").generateCertificate(
            new ByteArrayInputStream(Base64.getDecoder().decode(caDer)));
        KeyStore trust=KeyStore.getInstance(KeyStore.getDefaultType());
        trust.load(null,null);
        trust.setCertificateEntry("only-owned-fixture-ca",root);
        TrustManagerFactory factory=TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm());
        factory.init(trust);
        SSLContext ctx=SSLContext.getInstance("TLS");
        ctx.init(null,factory.getTrustManagers(),null);
        return ctx;
    }

    private static String classify(IOException e){
        for(Throwable t=e;t!=null;t=t.getCause()){
            if(t instanceof CertificateException||t instanceof SSLPeerUnverifiedException)return "CERTIFICATE_REJECTED";
            if(t instanceof SocketTimeoutException)return "TIMEOUT";
            String msg=t.getMessage()==null?"":t.getMessage().toLowerCase(Locale.ROOT);
            if(msg.contains("connection reset")||msg.contains("econnreset"))return "RESET";
            if(t instanceof EOFException||msg.contains("connection closed by peer")||
                msg.contains("unexpected eof")||msg.contains("peer closed"))return "PEER_EOF";
            if(t.getCause()==t)break;
        }
        return "OTHER_IO";
    }

    private static void probe(SSLContext ctx,Bundle out,String slot,String hostname,int port,
                              byte[] want,String lease,boolean fetch) throws Exception {
        out.putString("owned_https_stage",slot);
        // Directly observe the real platform resolver result, then connect the
        // ordinary unbound socket to that result; the TLS peer name stays intact.
        InetAddress[] answers=InetAddress.getAllByName(hostname);
        require(answers.length==1&&Arrays.equals(want,answers[0].getAddress()),"owned HTTPS DNS answer");
        out.putString("owned_https_"+slot+"_dns","EXACT_A");
        try(Socket route=new Socket()){
            route.connect(new InetSocketAddress(answers[0],port),5000);
            require(lease.equals(route.getLocalAddress().getHostAddress()),"HTTPS escaped authenticated App route");
            out.putString("owned_https_"+slot+"_route","AUTHENTICATED_TUN_LEASE");
            route.setSoTimeout(6500);
            try(SSLSocket tls=(SSLSocket)ctx.getSocketFactory().createSocket(route,hostname,port,true)){
                tls.setSoTimeout(6500);
                SSLParameters params=tls.getSSLParameters();
                params.setEndpointIdentificationAlgorithm("HTTPS");
                params.setServerNames(Collections.singletonList(new SNIHostName(hostname)));
                tls.setSSLParameters(params);
                // Stock trust chain + HTTPS endpoint identification. Never
                // override the default hostname/trust decisions on either arm.
                tls.startHandshake();
                if(fetch){
                    DnsAudit.httpBody(tls,hostname,port);
                    out.putString("owned_https_"+slot,"TRUSTED_HTTPS_HASH_EOF");
                }else{
                    out.putString("owned_https_"+slot,"UNEXPECTED_TLS_SUCCESS");
                }
            }catch(IOException failure){
                out.putString("owned_https_"+slot,classify(failure));
                if(fetch)throw failure;
            }
        }
    }

    static void run(Bundle args,Bundle out,String suffix,byte[] origin) throws Exception {
        SSLContext ctx=context(args.getString("owned_https_ca_der"));
        String lease=args.getString("dns_lease");
        probe(ctx,out,"valid","tls-valid"+suffix,TLS_PORT,origin,lease,true);
        probe(ctx,out,"wrong","tls-wrong"+suffix,TLS_PORT,origin,lease,false);
        probe(ctx,out,"reset","tls-reset"+suffix,RESET_PORT,origin,lease,false);
        out.putString("owned_https_stage","COMPLETE");
    }
}
