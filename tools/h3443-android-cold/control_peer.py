"""Only the local isolated private control UDP endpoint."""
import socket, sys, json
nonce=sys.argv[1]
msg=("control/"+nonce).encode("ascii")
with socket.socket(socket.AF_INET,socket.SOCK_DGRAM) as s:
    s.bind(("10.248.79.2",34320))
    print(json.dumps({"event":"bound"}),flush=True)
    while True:
        data,source=s.recvfrom(256)
        if data==msg:
            s.sendto(b"reply/"+data,source)
            print(json.dumps({"event":"matching_control","source":source}),flush=True)
