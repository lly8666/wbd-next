# Deliberately a qualification image, not a server deployment image.
# Latest native binaries declare GLIBC_2.39; Ubuntu 24.04 supplies this ABI.
FROM ubuntu:24.04
RUN apt-get update && DEBIAN_FRONTEND=noninteractive apt-get install -y --no-install-recommends openssl ca-certificates iproute2 && rm -rf /var/lib/apt/lists/*
WORKDIR /opt/preflight
COPY wbd-v4-server libwbd_engine.so manifest.json ./
COPY check.sh ./
RUN chmod 755 wbd-v4-server check.sh
ENV LD_LIBRARY_PATH=/opt/preflight
ARG HOLD=0
ENV PREFLIGHT_HOLD=${HOLD}
STOPSIGNAL SIGTERM
ENTRYPOINT ["/opt/preflight/check.sh"]
