package org.wbdnext.android.outer;
import org.wbdnext.android.outer.OuterCarrierLease;
interface IOuterCarrierControl {
    OuterCarrierLease acquireOuterCarrier() = 2;
    String inspectOuterCarrier() = 3;
    String stopOuterCarrier(String sessionId) = 4;
    void destroy() = 16777114;
}
