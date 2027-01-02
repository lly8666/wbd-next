package org.wbdnext.rootlessprobe;
interface IProbeService {
    String runProbe(boolean active) = 2;
    String runLegacyProbe() = 3;
    void cancelProbe() = 4;
    void destroy() = 16777114;
}
