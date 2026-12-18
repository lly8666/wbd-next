"""Scoped H3048 HTTPS server and post-connect abort in the private origin namespace."""
import argparse
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import selectors
import socket
import ssl
import struct
import subprocess
import tempfile

from m0_android_root_dns_policy_fixture import HTTP_BODY, HTTP_ORIGIN, TOKEN

HTTPS_NAMES=("tls-valid","tls-wrong","tls-reset")
HTTPS_PORT=45918
RESET_PORT=45919


@contextmanager
def owned_certificates():
    with tempfile.TemporaryDirectory(prefix="m0-owned-https-") as directory:
        yield Path(directory)


def make_certificates(path,nonce):
    if not TOKEN.fullmatch(nonce):
        raise ValueError("owned TLS nonce")
    def openssl(*args):
        try:
            subprocess.run(["openssl",*args],cwd=path,stdin=subprocess.DEVNULL,
                           stdout=subprocess.DEVNULL,stderr=subprocess.PIPE,check=True,timeout=20)
        except subprocess.CalledProcessError as error:
            raise RuntimeError("generation of disposable fixture TLS certificates failed") from error
    openssl("req","-x509","-newkey","rsa:2048","-nodes","-sha256","-days","1",
            "-subj","/CN=M0 Private HTTPS Fixture Root","-addext","basicConstraints=critical,CA:TRUE,pathlen:0",
            "-addext","keyUsage=critical,keyCertSign,cRLSign",
            "-keyout","ca.key","-out","ca.pem")
    openssl("req","-new","-newkey","rsa:2048","-nodes","-sha256",
            "-subj","/CN=M0 Private HTTPS Fixture Origin","-keyout","server.key","-out","server.csr")
    (path/"server.ext").write_text(
        "basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature,keyEncipherment\n"
        "extendedKeyUsage=serverAuth\nsubjectAltName=DNS:tls-valid."+nonce+".m0.test\n",encoding="ascii")
    openssl("x509","-req","-in","server.csr","-CA","ca.pem","-CAkey","ca.key","-set_serial","1",
            "-days","1","-sha256","-extfile","server.ext","-out","server.pem")
    return ssl.PEM_cert_to_DER_cert((path/"ca.pem").read_text(encoding="ascii"))


def publish(status,tag,source,**fields):
    print(json.dumps({"status":status,"case":tag,"fixture_source":source,**fields}),flush=True)


def serve_https(nonce,certs,*,address=HTTP_ORIGIN):
    if not TOKEN.fullmatch(nonce) or address not in (HTTP_ORIGIN,"127.0.0.1"):
        raise ValueError("expected private fixture endpoint")
    permitted={f"{tag}.{nonce}.m0.test":tag for tag in HTTPS_NAMES[:2]}
    context=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    context.minimum_version=ssl.TLSVersion.TLSv1_2
    context.load_cert_chain(certs/"server.pem",certs/"server.key")
    context.set_alpn_protocols(["http/1.1"])
    def on_sni(tls,hostname,_):
        tag=permitted.get(hostname)
        if tag:
            tls.fixture_case=tag
            return None
        return ssl.ALERT_DESCRIPTION_UNRECOGNIZED_NAME
    context.set_servername_callback(on_sni)

    with selectors.DefaultSelector() as wait, socket.socket() as https, socket.socket() as resets:
        for listener,port in ((https,HTTPS_PORT),(resets,RESET_PORT)):
            listener.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            listener.bind((address,port))
            listener.listen(4)
            wait.register(listener,selectors.EVENT_READ)
        print(json.dumps({"status":"LISTENING"}),flush=True)
        while True:
            for key,_ in wait.select(timeout=2):
                sock,peer=key.fileobj.accept()
                with sock:
                    sock.settimeout(5)
                    if key.fileobj is resets:
                        try:
                            if sock.recv(1)==b"\x16":  # normal TLS ClientHello record
                                sock.setsockopt(socket.SOL_SOCKET,socket.SO_LINGER,struct.pack("ii",1,0))
                                sock.close()
                                publish("ABORTIVE_CLOSE_AFTER_CLIENT_HELLO","tls-reset",peer[0])
                        except OSError:
                            pass
                        continue
                    with context.wrap_socket(sock,server_side=True,do_handshake_on_connect=False) as tls:
                        try:
                            tls.do_handshake()
                        except ssl.SSLError:
                            if getattr(tls,"fixture_case",None)=="tls-wrong":
                                publish("TLS_PEER_REFUSED","tls-wrong",peer[0])
                            continue
                        except OSError:
                            continue
                        tag=getattr(tls,"fixture_case",None)
                        if tag!="tls-valid":
                            publish("UNEXPECTED_HANDSHAKE",tag,peer[0])
                            continue
                        try:
                            request=b""
                            while b"\r\n\r\n" not in request and len(request)<2048:
                                data=tls.recv(1024)
                                if not data:
                                    break
                                request+=data
                            host=f"tls-valid.{nonce}.m0.test:{HTTPS_PORT}".encode("ascii")
                            head,sep,tail=request.partition(b"\r\n\r\n")
                            lines=head.split(b"\r\n")
                            if not sep or tail or lines[0]!=b"GET /owned HTTP/1.1" or b"Host: "+host not in lines[1:]:
                                continue
                            tls.sendall(b"HTTP/1.0 200 OK\r\nContent-Length: "+str(len(HTTP_BODY)).encode("ascii")
                                        +b"\r\nConnection: close\r\n\r\n"+HTTP_BODY)
                            publish("TLS_HTTP_FETCHED",tag,peer[0],body_bytes=len(HTTP_BODY),
                                    body_sha256=hashlib.sha256(HTTP_BODY).hexdigest())
                            try:
                                tls.unwrap().close()
                            except OSError:
                                pass
                        except OSError:
                            continue


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("--nonce",required=True)
    p.add_argument("--certs",required=True,type=Path)
    a=p.parse_args()
    serve_https(a.nonce,a.certs)


if __name__=="__main__":
    main()
