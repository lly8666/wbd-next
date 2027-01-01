FROM alpine:3.22
RUN apk add --no-cache iperf3
USER 65534:65534
EXPOSE 5201/tcp 5201/udp
ENTRYPOINT ["/usr/bin/timeout","90","/usr/bin/iperf3","-s","-1"]
