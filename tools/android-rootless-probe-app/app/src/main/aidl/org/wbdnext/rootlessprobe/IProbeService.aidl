package org.wbdnext.rootlessprobe;
interface IProbeService {
    String runProbe(boolean active) = 2;
    void destroy() = 16777114;
}
