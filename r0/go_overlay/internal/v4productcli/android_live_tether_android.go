//go:build android && cgo && wbd_v4_embedded_go

package v4productcli

import (
    "bytes"
    "context"
    "crypto/rand"
    "encoding/binary"
    "errors"
    "fmt"
    "io"
    "log"
    "net"
    "net/netip"
    "os"
    "os/exec"
    "path/filepath"
    "regexp"
    "slices"
    "strconv"
    "strings"
    "sync"
    "syscall"
    "time"

    "github.com/lly8666/wobuzhidao/internal/v4productcli/dnsnative"
    "github.com/lly8666/wobuzhidao/internal/v4productcli/rootjournal"
    "golang.org/x/sys/unix"
)

const tetherLiveStateName = "tether-journal.json"
const tetherLiveBPF = "tether-bpf-journal.json"
const tetherLiveHAL = "/data/local/tmp/wbd-next-root/tether-offload-journal"
var tetherStatusReader rootjournal.AndroidTetherStatusReader

var androidTetherSnapshotPath = regexp.MustCompile(`^/data/(data|user/[0-9]+)/org\.wbdnext\.rootclient(\.[A-Za-z0-9_.]+)?/files/wbd-tether-[0-9a-f]{32}\.state$`)
var errAndroidTetherBPF=errors.New("sharing kernel BPF path not verified")
var errAndroidTetherDNS=errors.New("sharing DNS listener not verified")
var androidTetherInterfaceName = regexp.MustCompile(`^[A-Za-z0-9_.-]{1,15}$`)
type androidLiveTetherScope struct {
    name string
    index,kind int
    prefix netip.Prefix
}
func tetherLiveSlotDir(slot int) string {
    return filepath.Join(filepath.Dir(androidOwnedTetherJournal),fmt.Sprintf("tether-live-%d",slot))
}
func tetherSettings(args ...string)(string,error){
    ctx,stop:=context.WithTimeout(context.Background(),3*time.Second);defer stop()
    out,e:=exec.CommandContext(ctx,"settings",args...).Output()
    return string(out),e
}
type tetherStatusOutput struct { buffer bytes.Buffer }
func (b *tetherStatusOutput) Write(p []byte)(int,error){
    if len(p)>256*1024-b.buffer.Len(){return 0,errors.New("Android tether status too large")}
    return b.buffer.Write(p)
}
func tetherStatusCommand(args ...string)(string,error){
    ctx,stop:=context.WithTimeout(context.Background(),3*time.Second);defer stop()
    var out tetherStatusOutput
    cmd:=exec.CommandContext(ctx,"dumpsys",args...)
    cmd.Stdout=&out
    if e:=cmd.Run();e!=nil{return "",e}
    return out.buffer.String(),nil
}
func tetherLiveDump()(string,error){
    return tetherStatusReader.Read(tetherStatusCommand)
}
func recoverAndroidLiveTether() error {
    for slot:=1;slot<=4;slot++ {
        dir:=tetherLiveSlotDir(slot)
        st,e:=os.Lstat(dir)
        if errors.Is(e,os.ErrNotExist){continue}
        if e!=nil || !st.IsDir() || st.Mode().Perm()!=0700 {return errors.New("unverified live tether journal directory")}
        if e=rootjournal.RecoverTetherPathProbe(androidOwnedDNSFirewall,filepath.Join(dir,androidTetherPathJournal));e!=nil{log.Print("V4_PUBLIC_ANDROID_TETHER_PATH_CLEANUP_UNAVAILABLE")}
        if e=rootjournal.RecoverTetherStageProbe(androidOwnedDNSFirewall,dir);e!=nil{log.Print("V4_PUBLIC_ANDROID_TETHER_STAGE_CLEANUP_UNAVAILABLE")}
        if e=recoverOwnedTetherCone(filepath.Join(dir,tetherConeFile),androidOwnedDNSFirewall);e!=nil{return e}
        if e=rootjournal.RecoverTether(androidOwnedIP,androidOwnedDNSFirewall,filepath.Join(dir,tetherLiveStateName),androidOwnedIPBatch);e!=nil{return e}
        if e=rootjournal.RecoverAndroidTetherBPF(filepath.Join(dir,tetherLiveBPF));e!=nil{return e}
    }
    if _,e:=os.Lstat(tetherLiveHAL);!errors.Is(e,os.ErrNotExist) {
        if e!=nil{return e}
        return rootjournal.RecoverTetherOffload(tetherSettings,tetherLiveHAL)
    }
    return nil
}
type androidTetherDesired struct {
    enabled,fullCone bool
    halSignal int
    scopes []androidLiveTetherScope
}
func readAndroidTetherSnapshot(path string) (androidTetherDesired,error) {
    f,e:=os.OpenFile(path,os.O_RDONLY|syscall.O_NOFOLLOW,0)
    if e!=nil{return androidTetherDesired{},e}
    defer f.Close()
    st,e:=f.Stat()
    if e!=nil{return androidTetherDesired{},e}
    stat,ok:=st.Sys().(*syscall.Stat_t)
    if !ok || !st.Mode().IsRegular() || st.Mode().Perm()!=0600 || st.Size()<7 || st.Size()>2048 {
        return androidTetherDesired{},errors.New("invalid Android sharing snapshot")
    }
    b,e:=io.ReadAll(io.LimitReader(f,2049));if e!=nil{return androidTetherDesired{},e}
    if len(b)>2048{return androidTetherDesired{},errors.New("oversized Android sharing snapshot")}
    rows:=strings.Split(strings.TrimSpace(string(b)),"\n")
    h:=strings.Fields(rows[0])
    v3:=len(h)==4&&h[0]=="v3"
    v4:=len(h)==5&&h[0]=="v4"&&(h[4]=="0"||h[4]=="1")&&(h[4]!="1"||h[2]=="1")
    if len(rows)>5 || (!v3&&!v4) || (h[2]!="0"&&h[2]!="1") || (h[2]=="0"&&len(rows)!=1) {return androidTetherDesired{},errors.New("invalid Android sharing header")}
    status,statusErr:=strconv.Atoi(h[3])
    if statusErr!=nil||status< -1||status>2||strconv.Itoa(status)!=h[3]{return androidTetherDesired{},errors.New("invalid Android hardware observation")}
    owner,e:=strconv.ParseUint(h[1],10,32)
    if e!=nil || owner<10000 || uint32(owner)!=stat.Uid {return androidTetherDesired{},errors.New("unverified Android sharing file owner")}
    out:=[]androidLiveTetherScope{}
    for _,row:=range rows[1:]{
        a:=strings.Fields(row)
        if len(a)!=4 || !androidTetherInterfaceName.MatchString(a[0]){return androidTetherDesired{},errors.New("invalid Android sharing interface")}
        ix,e:=strconv.Atoi(a[1])
        p,f:=netip.ParsePrefix(a[2])
        kind,g:=strconv.Atoi(a[3])
        if e!=nil||ix<1||f!=nil||!p.Addr().Is4()||!p.Addr().IsPrivate()||p!=p.Masked()||p.Bits()<8||p.Bits()>30||g!=nil||(kind!=0&&kind!=1&&kind!=4&&kind!=9) {
            return androidTetherDesired{},errors.New("invalid Android sharing subnet")
        }
        for _,v:=range out{if v.name==a[0]||v.index==ix{return androidTetherDesired{},errors.New("duplicate Android sharing interface")}}
        out=append(out,androidLiveTetherScope{a[0],ix,kind,p})
    }
    return androidTetherDesired{enabled:h[2]=="1",fullCone:v4&&h[4]=="1",halSignal:status,scopes:out},nil
}

func openAndroidTetherSnapshotWatch(path string, out chan<- struct{}) (func(), error) {
    fd,e:=unix.InotifyInit1(unix.IN_CLOEXEC|unix.IN_NONBLOCK)
    if e!=nil{return nil,e}
    if _,e=unix.InotifyAddWatch(fd,filepath.Dir(path),unix.IN_CLOSE_WRITE|unix.IN_MOVED_TO|unix.IN_DELETE|unix.IN_MOVE_SELF);e!=nil{
        _=unix.Close(fd);return nil,e
    }
    f:=os.NewFile(uintptr(fd),"wbd-tether-snapshot-events")
    done:=make(chan struct{})
    var once sync.Once
    go func(){
        defer close(done)
        var b [4096]byte
        for {
            n,e:=f.Read(b[:]);if e!=nil{return}
            for at:=0;at+unix.SizeofInotifyEvent<=n;{
                length:=int(binary.NativeEndian.Uint32(b[at+12:at+16]))
                end:=at+unix.SizeofInotifyEvent+length
                if end>n||end<at{return}
                name:=strings.TrimRight(string(b[at+unix.SizeofInotifyEvent:end]),"\x00")
                if name==filepath.Base(path) || name=="" {
                    select{case out<-struct{}{}:default:}
                }
                at=end
            }
        }
    }()
    return func(){once.Do(func(){_ = f.Close();<-done})},nil
}

type androidLiveTetherOwner struct{
    scope androidLiveTetherScope
    members []string
    route *rootjournal.TetherOwner
    pathProbe *androidTetherPathProbe
    bpf *rootjournal.TetherBPFOwner
    unwatch func()
    v4,v6 *dnsnative.Relay
    cone *ownedServerFullCone
    coneFailed,coneCleanup bool
    conePath string
}
func (o *androidLiveTetherOwner) closeCone()error{
    if o==nil{return nil}
    if o.cone!=nil{
        err:=o.cone.Close()
        o.cone=nil
        o.coneCleanup=err!=nil
        if err!=nil{return err}
    }
    if o.coneCleanup{
        if err:=recoverOwnedTetherCone(o.conePath,androidOwnedDNSFirewall);err!=nil{return err}
        o.coneCleanup=false
    }
    o.coneFailed=false
    return nil
}
func (o *androidLiveTetherOwner) setCone(tun string,lease netip.Addr)bool{
    if o.cone!=nil{return true}
    if o.coneFailed||o.coneCleanup||o.scope.kind==9{return false}
    cone,err:=installOwnedTetherCone(o.scope.name,tun,o.scope.prefix,lease,o.conePath,androidOwnedDNSFirewall)
    if err!=nil{
        o.coneFailed=true
        if _,e:=os.Lstat(o.conePath);!errors.Is(e,os.ErrNotExist){o.coneCleanup=true}
        log.Printf("V4_PUBLIC_ANDROID_TETHER_CONE_KERNEL_UNAVAILABLE: %v",err)
        return false
    }
    o.cone=cone
    return true
}
func (o *androidLiveTetherOwner) Close() error {
    if o==nil{return nil}
    if o.unwatch!=nil{o.unwatch()}
    coneErr:=o.closeCone()
    var e error
    if o.pathProbe!=nil{o.pathProbe.Close()}
    if o.route!=nil {reportAndroidTetherForwarding(o.route);e=o.route.Stop()}
    return errors.Join(coneErr,e,o.bpf.Stop(e==nil),o.v6.Close(),o.v4.Close())
}
func startAndroidLiveTetherSlot(scope androidLiveTetherScope,slot int,c config,tun string,lease netip.Prefix,
    direct []string,resolver *dnsnative.Resolver,events chan<- androidLiveTetherScope)(*androidLiveTetherOwner,error) {
    if scope.name==c.rawInterface || scope.name==tun || scope.prefix.Contains(c.localIP.Unmap()) ||
        scope.prefix.Contains(c.peerIP.Unmap()) || scope.prefix.Contains(lease.Addr()) {return nil,errors.New("sharing scope overlaps the carrier")}
    nic,e:=net.InterfaceByIndex(scope.index)
    if e!=nil || nic.Name!=scope.name || nic.Flags&net.FlagUp==0{return nil,errors.New("Android sharing interface changed")}
    addrs,e:=nic.Addrs();if e!=nil{return nil,e}
    found:=false
    for _,a:=range addrs{p,e:=netip.ParsePrefix(a.String());if e==nil&&p.Masked()==scope.prefix&&p.Addr()!=scope.prefix.Addr(){found=true}}
    forwarding,e:=os.ReadFile("/proc/sys/net/ipv4/ip_forward")
    if !found || e!=nil || strings.TrimSpace(string(forwarding))!="1"{return nil,errors.New("Android sharing not ready")}
    dir:=tetherLiveSlotDir(slot)
    if e=os.Mkdir(dir,0700);e!=nil&&!errors.Is(e,os.ErrExist){return nil,e}
    st,e:=os.Lstat(dir)
    if e!=nil||!st.IsDir()||st.Mode().Perm()!=0700{return nil,errors.New("invalid sharing owner directory")}
    members:=androidNamedTetherBridgeMembers(scope,c.rawInterface,tun)
    o:=&androidLiveTetherOwner{scope:scope,members:members,conePath:filepath.Join(dir,tetherConeFile)}
    fail:=func(e error)(*androidLiveTetherOwner,error){return nil,errors.Join(e,o.Close())}
    // Inspect the scoped, live kernel classifier even on ROMs that don't
    // expose the English mIsBpfEnabled text. A config bit isn't a route.
    hooks:=rootjournal.AndroidTetherBPFDownstreamIO(scope.name,members...)
    journal:=filepath.Join(dir,tetherLiveBPF)
    if prior,path:=androidEarlySharing.takePreBPF(scope);prior!=nil{
        if e=rootjournal.VerifyTetherBPFPause(hooks,path,scope.name,members...);e==nil{o.bpf,journal=prior,path
        }else if stopErr:=prior.Stop(true);stopErr!=nil{return fail(fmt.Errorf("%w: %w",errAndroidTetherBPF,stopErr))}
    }
    if o.bpf==nil{o.bpf,e=rootjournal.NewTetherBPFPause(hooks,journal,scope.name,members...)
    if e!=nil{return fail(fmt.Errorf("%w: %w",errAndroidTetherBPF,e))}}
    o.unwatch,e=rootjournal.WatchTetherBPFPause(hooks,journal,scope.name,func(){select{case events<-scope:default:}},members...)
    if e!=nil{return fail(fmt.Errorf("%w: %w",errAndroidTetherBPF,e))}
    plan:=rootjournal.TetherPlan{Tun:tun,Downstream:scope.name,Subnet:scope.prefix.String(),Lease:lease.String(),DirectCIDRs:direct,Slot:slot,LegacyPriority:scope.kind==9}
    if resolver!=nil {
        var seed [2]byte
        for attempt:=0;attempt<8;attempt++ {
            if _,e=rand.Read(seed[:]);e!=nil{return fail(fmt.Errorf("%w: %w",errAndroidTetherDNS,e))}
            port:=uint16(49152)+binary.BigEndian.Uint16(seed[:])%16384
            o.v4,e=dnsnative.StartSystem(context.Background(),uint64(scope.index),resolver,false,0,scope.name,port)
            if e==nil{
                o.v6,e=dnsnative.StartSystem(context.Background(),uint64(scope.index),resolver,true,0,scope.name,port)
                if e==nil{plan.DNSPort=int(port);plan.ScopedDNSInput=true;break}
                e=errors.Join(e,o.v4.Close());o.v4=nil
            }
            if !errors.Is(e,unix.EADDRINUSE){break}
        }
        if e!=nil{return fail(fmt.Errorf("%w: %w",errAndroidTetherDNS,e))}
    }
    routePath:=filepath.Join(dir,tetherLiveStateName)
    plan.PlatformEarlyRPDB=scope.kind==9
    o.route,e=rootjournal.NewAndroidTetherPlatform(androidOwnedIP,androidOwnedDNSFirewall,androidShareFirewallBatch,routePath,plan,androidOwnedIPBatch)
    if e!=nil{
        log.Print("V4_PUBLIC_ANDROID_TETHER_PLATFORM_CHAIN_FALLBACK")
        plan.LegacyPriority=true
        o.route,e=rootjournal.NewTether(androidOwnedIP,androidOwnedDNSFirewall,routePath,plan,androidOwnedIPBatch)
    }else{log.Print("V4_PUBLIC_ANDROID_TETHER_PLATFORM_CHAIN_READY")}
    if e!=nil{return fail(e)}
    if plan.PlatformEarlyRPDB{log.Print("V4_PUBLIC_ANDROID_TETHER_LEGACY_PRIORITY_APPLIED")}
    reportAndroidTetherFIB(scope,tun,addrs,direct)
    if os.Getenv("WBD_ANDROID_TETHER_PACKET_WITNESS")=="1"{
        o.pathProbe=startAndroidTetherPathProbe(dir,scope,slot,tun,c.rawInterface)
    }
    return o,nil
}

func startAndroidLiveTether(c config,tun string,lease netip.Prefix,direct []string,resolver *dnsnative.Resolver) func()error {
    path:=c.androidRoot.tetherSnapshot
    if path=="" {return nil}
    if !androidTetherSnapshotPath.MatchString(path){
        log.Print("V4_PUBLIC_ANDROID_TETHER_AUTO_UNAVAILABLE")
        return nil
    }
    ctx,cancel:=context.WithCancel(context.Background())
    done:=make(chan error,1)
    go func(){
        refresh:=make(chan struct{},1)
        bpfChange:=make(chan androidLiveTetherScope,8)
        topology:=make(chan androidTetherWake,8)
        var topologyStop func()
        defer func(){if topologyStop!=nil{topologyStop()}}()
        underlayIndex,tunIndex:=0,0
        if nic,e:=net.InterfaceByName(c.rawInterface);e==nil{underlayIndex=nic.Index}
        if nic,e:=net.InterfaceByName(tun);e==nil{tunIndex=nic.Index}
        var wakeTimer *time.Timer
        var wake <-chan time.Time
        var latestTrigger time.Time
        retries:=0
        enabled:=false
        defer func(){if wakeTimer!=nil{wakeTimer.Stop()}}()
        trigger:=func(delay time.Duration){
            if wake!=nil{return}
            if min:=time.Until(latestTrigger.Add(750*time.Millisecond));delay<min{delay=min}
            if wakeTimer==nil{wakeTimer=time.NewTimer(delay)}else{wakeTimer.Reset(delay)}
            wake=wakeTimer.C
        }
        stopWatch,e:=openAndroidTetherSnapshotWatch(path,refresh)
        var tick <-chan time.Time
        if e==nil {defer stopWatch()}else{
            fallback:=time.NewTicker(3*time.Second);defer fallback.Stop();tick=fallback.C
        }
        var owners [4]*androidLiveTetherOwner
        var uncertain [4]bool
        var blocked androidLiveTetherScope
        var hal *rootjournal.TetherOffloadOwner
        var observedIdle bool
        platform:=androidEarlySharing
        if platform!=nil&&platform.hal!=nil{
            hal=platform.hal;platform.hal=nil;observedIdle=true
        }
        oldState:=""
        coneState:=""
        sayCone:=func(s string){if s!=coneState{coneState=s;log.Print("V4_PUBLIC_ANDROID_TETHER_CONE_"+s)}}
        rootReported:=false
        say:=func(state string){if state!=oldState{oldState=state;log.Print("V4_PUBLIC_ANDROID_TETHER_AUTO_"+state)}}
        reconcile:=func(){
            snapshot,e:=readAndroidTetherSnapshot(path)
            if e!=nil&&!errors.Is(e,os.ErrNotExist){
                clean:=true
                for _,o:=range owners{if o.closeCone()!=nil{clean=false}}
                if clean{sayCone("OFF")}else{sayCone("CLEANUP_PENDING")}
                say("SNAPSHOT_UNAVAILABLE");return
            }
            if !snapshot.fullCone{
                clean:=true
                for _,o:=range owners{if o.closeCone()!=nil{clean=false}}
                if clean{sayCone("OFF")}else{sayCone("CLEANUP_PENDING")}
            }else if coneState==""||coneState=="OFF"{sayCone("WAITING")}
            if snapshot.enabled!=enabled{
                if snapshot.enabled{
                    topologyStop,_=watchAndroidTetherTopology(topology,underlayIndex,tunIndex)
                }else{
                    if topologyStop!=nil{topologyStop();topologyStop=nil}
                    if wakeTimer!=nil{wakeTimer.Stop();wakeTimer=nil;wake=nil}
                }
            }
            enabled=snapshot.enabled
            desired:=snapshot.scopes
            var view rootjournal.TetherHALView
            var dump string
            var fromRoot bool
            observable:=snapshot.halSignal>=0||len(snapshot.scopes)>0
            if enabled{
                var dumpErr error
                dump,dumpErr=tetherLiveDump()
                if dumpErr==nil{
                    observable=true
                    view=rootjournal.ReadTetherHALView(dump)
                    desired,fromRoot=androidAddReportedTetherScopes(dump,c.rawInterface,tun,desired)
                }
            }
            if fromRoot&&!rootReported{log.Print("V4_PUBLIC_ANDROID_TETHER_AUTO_ROOT_DISCOVERED")}
            rootReported=fromRoot
            if blocked.index!=0{
                present:=false; for _,s:=range desired{present=present||s==blocked}
                if !present{blocked=androidLiveTetherScope{}}
            }
            clear:=true
            for i,o:=range owners {
                if o!=nil{
                    keep:=false
                    for _,s:=range desired{keep=keep||(s==o.scope&&s!=blocked)}
                    if !keep||!androidScopeLive(o.scope)||
                        !slices.Equal(o.members,androidNamedTetherBridgeMembers(o.scope,c.rawInterface,tun)){
                        uncertain[i]=o.Close()!=nil;owners[i]=nil
                    }
                }
                clear=clear&&!uncertain[i]
            }
            withdraw:=func(){
                clean:=true
                for i,o:=range owners{
                    if o!=nil{uncertain[i]=o.Close()!=nil;owners[i]=nil}
                    clean=clean&&!uncertain[i]
                }
                if snapshot.fullCone{
                    if clean{sayCone("WAITING")}else{sayCone("CLEANUP_PENDING")}
                }
            }
            if !snapshot.enabled {
                if e=hal.Stop(clear);e!=nil {say("FORWARD_UNAVAILABLE");return}
                hal=nil;observedIdle=false
                if clear {
                    if e=platform.releaseForward();e!=nil{say("FORWARD_UNAVAILABLE");return}
                }
                if clear{say("OFF")}else{say("FORWARD_UNAVAILABLE")}
                return
            }
            state:=rootjournal.TetherHardwareObservation(view,snapshot.halSignal)
            if state==rootjournal.TetherHardwareActive {observedIdle=false}
            if state==rootjournal.TetherHardwareInactive {observedIdle=true}
            if hal==nil&&state!=rootjournal.TetherHardwareUnobserved {
                hal,e=rootjournal.ArmTetherOffload(tetherSettings,tetherLiveHAL,state)
                if e!=nil {
                    if len(desired)==0{say("WAITING")}else{say("HARDWARE_PREFERENCE_UNAVAILABLE")}
                    return
                }
                // The preference changes the dump display. Read the new
                // display and the callback before treating the pause as real.
                nextDump,dumpErr:=tetherLiveDump()
                view=rootjournal.TetherHALView{}
                if dumpErr==nil{view=rootjournal.ReadTetherHALView(nextDump)}
                fresh,freshErr:=readAndroidTetherSnapshot(path)
                if freshErr==nil && (fresh.halSignal!=snapshot.halSignal||!fresh.enabled) {
                    select{case refresh<-struct{}{}:default:}
                    return
                }
            }
            if len(desired)==0{
                if clear { _=platform.releaseForward() }
                if snapshot.fullCone{if clear{sayCone("WAITING")}else{sayCone("CLEANUP_PENDING")}}
                if observable{say("WAITING")}else{say("OBSERVATION_UNAVAILABLE")}
                return
            }
            if platform!=nil&&!platform.forwardAvailable(){withdraw();say("FORWARD_UNAVAILABLE");return}
            if hal==nil{withdraw();say("HARDWARE_UNOBSERVED");return}
            setting,settingErr:=rootjournal.ReadTetherOffload(tetherSettings)
            if settingErr!=nil||setting!="1"{withdraw();say("HARDWARE_PREFERENCE_UNAVAILABLE");return}
            state=rootjournal.TetherHardwareObservation(view,snapshot.halSignal)
            if state==rootjournal.TetherHardwareActive {
                observedIdle=false;withdraw();say("HARDWARE_ACTIVE");return
            }
            if state==rootjournal.TetherHardwareInactive {observedIdle=true}
            if !rootjournal.TetherHardwareAllowsCapture(view,snapshot.halSignal,observedIdle,true) {
                withdraw();say("HARDWARE_RESTART_WAIT");return
            }
            missing,missingBPF,missingDNS:=0,0,0
            for _,scope:=range desired {
                present,overlap:=false,false
                for _,o:=range owners{if o!=nil{
                    present=present||o.scope==scope
                    overlap=overlap||o.scope!=scope&&o.scope.prefix.Overlaps(scope.prefix)
                }}
                if present{continue}
                if scope==blocked||overlap{missing++;continue}
                next:=-1;for i,o:=range owners{if o==nil&&!uncertain[i]{next=i;break}}
                if next<0{missing++;continue}
                owners[next],e=startAndroidLiveTetherSlot(scope,next+1,c,tun,lease,direct,resolver,bpfChange)
                if e!=nil{
                    missing++
                    if errors.Is(e,errAndroidTetherBPF){missingBPF++}
                    if errors.Is(e,errAndroidTetherDNS){missingDNS++}
                }
            }
            if snapshot.fullCone{
                active,missing,cleanup:=0,0,0
                for _,o:=range owners{if o!=nil{
                    if o.setCone(tun,lease.Addr()){active++}else{missing++}
                    if o.coneCleanup{cleanup++}
                }}
                switch{
                case cleanup!=0:sayCone("CLEANUP_PENDING")
                case missing!=0:sayCone("UNAVAILABLE")
                case active!=0:sayCone("ACTIVE")
                default:sayCone("WAITING")
                }
            }
            switch{
            case missingBPF!=0||(blocked.index!=0&&missing!=0):say("BPF_UNAVAILABLE")
            case missingDNS!=0:say("DNS_BIND_UNAVAILABLE")
            case missing!=0:say("FORWARD_UNAVAILABLE")
            default:say("READY")
            }
        }
        reconcile()
        platform.releaseUnclaimedBPF()
        for{
            select{
            case <-ctx.Done():
                var result error
                for i,o:=range owners{
                    result=errors.Join(result,o.Close())
                    if uncertain[i]{result=errors.Join(result,errors.New("sharing cleanup requires owned Restore"))}
                }
                result=errors.Join(result,hal.Stop(result==nil),platform.releaseForward())
                done<-result;return
            case <-refresh: reconcile()
            case <-tick: reconcile()
            case event:=<-topology:
                if !enabled{continue}
                if event.neighbor{
                    owned:=false
                    for _,o:=range owners{if o!=nil&&o.scope.index==event.index{owned=true}}
                    if owned{continue} // later clients already use that entire downstream
                }
                if wake==nil{retries=0;trigger(200*time.Millisecond)}
            case <-wake:
                wake=nil
                latestTrigger=time.Now()
                if !enabled{continue}
                reconcile()
                if enabled&&oldState!="READY"&&retries<2{
                    retries++
                    trigger(time.Duration(retries)*900*time.Millisecond)
                }
            case s:=<-bpfChange: blocked=s;reconcile()
            }
        }
    }()
    var once sync.Once
    var stopped error
    return func()error{once.Do(func(){cancel();stopped=<-done});return stopped}
}
