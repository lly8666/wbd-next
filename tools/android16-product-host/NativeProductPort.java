package org.wbdnext.android.lab.h3452;
import java.io.File;
import org.wbdnext.android.AndroidInnerTunOwner;

/** Typed host contract only. No JNI symbols or mock implementation until actual ABI freeze. */
public interface NativeProductPort {
 interface Observer {void authenticated(AuthReceipt receipt);void ready(ReadyReceipt receipt);void terminal(TerminalReceipt receipt);}
 final class AuthReceipt {
  public final long ticket;public final String lease,iface;public final int appliedMtu;
  public AuthReceipt(long t,String l,String i,int m){ticket=t;lease=l;iface=i;appliedMtu=m;}
 }
 final class ReadyReceipt {
  public final long ticket;public final boolean actualOwnerStarted,dualTcpSelected,nativeTcpAttached;
  public ReadyReceipt(long t,boolean o,boolean p,boolean a){ticket=t;actualOwnerStarted=o;dualTcpSelected=p;nativeTcpAttached=a;}
  public boolean realNativeReady(){return actualOwnerStarted&&dualTcpSelected&&nativeTcpAttached;}
 }
 final class TerminalReceipt {
  public final long ticket;
  // Actual H3449 AndroidVirtualClientExit fields.
  public final boolean adoptedByRun,closedByRun,stopIncomplete;
  // Before-CAS rejection leaves endpoint/provider in the real wrapper;
  // its verified closure must be separate from Run's Closed field.
  public final boolean releasedBeforeAdopt,workerJoined,outerFdClosed,innerOwnerClosed,registryReleased,ownerEverStarted,originalStopDrained;
  public TerminalReceipt(long t,boolean a,boolean c,boolean i,boolean before,boolean joined,boolean outer,boolean inner,boolean registry,boolean started,boolean original){
   ticket=t;adoptedByRun=a;closedByRun=c;stopIncomplete=i;releasedBeforeAdopt=before;workerJoined=joined;outerFdClosed=outer;innerOwnerClosed=inner;registryReleased=registry;ownerEverStarted=started;originalStopDrained=original;
  }
  public boolean mayStopOuter(){return !stopIncomplete&&workerJoined&&outerFdClosed&&innerOwnerClosed&&registryReleased&&(!ownerEverStarted||originalStopDrained)&&(adoptedByRun?closedByRun:releasedBeforeAdopt&&!ownerEverStarted);}
 }
 // Real synchronous JNI registration on invocation thread; no raw FD yet.
 Prepared prepare(FixtureProfile profile,File installationFile,AndroidInnerTunOwner inner,Observer observer)throws Exception;
 interface Prepared {
  long ticket();
  // Native wrapper consumes valid owned FD once, even on failed registry submission.
  // Return does not imply READY. Exception does not imply FD closed.
  void submitOwnedOuterFd(int fd,String kernelTapName,String carrierKind);
  void requestStop(); // actual Go ctx cancellation, no Java/Shell close
  TerminalReceipt abortBeforeSubmission(); // actual prepared-provider release, no FD submitted
 }
}
