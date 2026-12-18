"""Controlled IPv6 literal business origin, bound only in the fixture namespace."""
import argparse
from ipaddress import IPv6Address
import json
import re
import selectors
import socket

from m0_android_root_fixture import CLIENT6

ORIGIN6="fd42:b0d:79::20"
PORT=38189
REQ_LEN=20


def publish(status,**fields):
    print(json.dumps({"status":status,**fields}),flush=True)


def verify(protocol,payload,source):
    if IPv6Address(source)!=IPv6Address(CLIENT6):
        raise ValueError("ordinary stock WLAN source mismatch")
    match=re.fullmatch(protocol.encode("ascii")+rb"-([a-f0-9]{16})",payload)
    if match is None or len(payload)!=REQ_LEN:
        raise ValueError("unexpected private origin payload")
    return match[1].decode("ascii"),bytes(value^0x5A for value in payload)


def recv_tcp(conn):
    chunks=bytearray()
    while len(chunks)<=REQ_LEN:
        more=conn.recv(REQ_LEN+1-len(chunks))
        if not more:
            break
        chunks.extend(more)
    return bytes(chunks)


def origin():
    with selectors.DefaultSelector() as selector, socket.socket(socket.AF_INET6,socket.SOCK_STREAM) as tcp, \
            socket.socket(socket.AF_INET6,socket.SOCK_DGRAM) as udp:
        for stream,label in ((tcp,"TCP"),(udp,"UDP")):
            stream.setsockopt(socket.IPPROTO_IPV6,socket.IPV6_V6ONLY,1)
            stream.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
            stream.bind((ORIGIN6,PORT))
            selector.register(stream,selectors.EVENT_READ,label)
        tcp.listen(8)
        publish("LISTENING")
        while True:
            for key,_ in selector.select(timeout=2):
                protocol=key.data
                try:
                    if protocol=="TCP":
                        conn,remote=tcp.accept()
                        with conn:
                            conn.settimeout(4)
                            token,reply=verify(protocol,recv_tcp(conn),remote[0])
                            conn.sendall(reply)
                            conn.shutdown(socket.SHUT_WR)
                    else:
                        data,remote=udp.recvfrom(REQ_LEN+1)
                        token,reply=verify(protocol,data,remote[0])
                        if udp.sendto(reply,remote)!=len(reply):
                            raise OSError("incomplete owned datagram")
                    publish("PASS",protocol=protocol,token=token,exact_stock_wlan_source=True)
                except (ValueError,OSError):
                    publish("UNEXPECTED_ORIGIN_TRAFFIC",protocol=protocol)


if __name__=="__main__":
    p=argparse.ArgumentParser(description=__doc__)
    p.parse_args()
    origin()
