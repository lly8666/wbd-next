package org.wbdnext.android.lab.h3452;
/** Host ledger only, no fake native implementation. */
public final class OwnershipState {
 public enum Phase { WAIT_BOTH_CONSENTS,PREPARED,OUTER_HELD,NATIVE_SUBMITTED,AUTH_RECEIVED,READY,STOP_REQUESTED,NATIVE_DRAINED,STOPPED,STOP_INCOMPLETE }
 private Phase phase=Phase.WAIT_BOTH_CONSENTS;private long ticket;private boolean stopRequested;
 public synchronized Phase phase(){return phase;}
 public synchronized void prepared(long t,boolean shizuku,boolean vpn){if(phase!=Phase.WAIT_BOTH_CONSENTS||t<=0||!shizuku||!vpn)throw new IllegalStateException("actual dual consent required");ticket=t;phase=Phase.PREPARED;}
 public synchronized void outerHeld(){if(phase!=Phase.PREPARED)throw new IllegalStateException("prepare before acquire");phase=Phase.OUTER_HELD;}
 public synchronized void submitted(){if(phase!=Phase.OUTER_HELD)throw new IllegalStateException("one FD transfer");phase=Phase.NATIVE_SUBMITTED;}
 public synchronized boolean authenticated(NativeProductPort.AuthReceipt r){if(stopRequested||r.ticket!=ticket||phase==Phase.NATIVE_DRAINED||phase==Phase.STOPPED||phase==Phase.STOP_INCOMPLETE)return false;if(phase!=Phase.NATIVE_SUBMITTED||r.lease==null||r.iface==null||r.appliedMtu<576||r.appliedMtu>1500)throw new IllegalStateException("real auth receipt required");phase=Phase.AUTH_RECEIVED;return true;}
 public synchronized boolean ready(NativeProductPort.ReadyReceipt r,boolean osMatched){if(stopRequested||r.ticket!=ticket||phase==Phase.NATIVE_DRAINED||phase==Phase.STOPPED||phase==Phase.STOP_INCOMPLETE)return false;if(phase!=Phase.AUTH_RECEIVED||!r.realNativeReady()||!osMatched)throw new IllegalStateException("native/OS receipt missing");phase=Phase.READY;return true;}
 public synchronized boolean requestStop(){if(stopRequested||phase==Phase.NATIVE_DRAINED||phase==Phase.STOPPED||phase==Phase.STOP_INCOMPLETE)return false;stopRequested=true;phase=Phase.STOP_REQUESTED;return true;}
 public synchronized boolean nativeTerminal(NativeProductPort.TerminalReceipt r){if(r.ticket!=ticket||phase==Phase.STOPPED||phase==Phase.STOP_INCOMPLETE)return false;if(!r.mayStopOuter()){phase=Phase.STOP_INCOMPLETE;return false;}phase=Phase.NATIVE_DRAINED;return true;}
 public synchronized void outerTerminal(boolean matchingOwnerStopped,boolean tapRemoved){if(phase!=Phase.NATIVE_DRAINED)throw new IllegalStateException("native drain first");if(matchingOwnerStopped&&tapRemoved)phase=Phase.STOPPED; /* Retain actual native drain across same Shell owner retry. */}
 public synchronized void ownershipUncertain(){phase=Phase.STOP_INCOMPLETE;}
 public synchronized boolean mayReplace(){return phase==Phase.STOPPED;}
}
