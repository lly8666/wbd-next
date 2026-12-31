//go:build linux && cgo && wbd_v4_embedded_go && wbd_v4_fec2_product

package realityfront

import (
    "bytes"
    "errors"
    "testing"
)

func TestH3363OldGameLaneRetirementRetriesExactPhases(t *testing.T){
    stopErr:=errors.New("old native handle still draining")
    epochErr:=errors.New("old epoch cleanup failed")
    stopCalls,epochCalls,networkCalls:=0,0,0
    p:=&V4LinuxGameProduct{cfg:V4LinuxGameProductConfig{
        CleanupOwnedNetwork:func()error{networkCalls++;return nil},
    }}
    p.pendingOldLane=&gameOldLaneRetirement{
        stopAndRelease:func()error{stopCalls++;if stopCalls==1{return stopErr};return nil},
        releaseEpoch:func()error{epochCalls++;if epochCalls==1{return epochErr};return nil},
    }
    if p.newLaneAllowedLocked(){t.Fatal("pending old lane was overtaken")}
    if e:=p.finishOldLaneLocked();!errors.Is(e,stopErr)||stopCalls!=1||epochCalls!=0||p.pendingOldLane==nil{
        t.Fatalf("native failure lost ownership or released epoch early: %v",e)
    }
    if e:=p.Close();!errors.Is(e,epochErr)||stopCalls!=2||epochCalls!=1||networkCalls!=0||p.pendingOldLane==nil||p.stopped{
        t.Fatalf("Close fabricated successful retirement: %v",e)
    }
    if p.newLaneAllowedLocked(){t.Fatal("failed Close allowed a new lane")}
    if e:=p.Close();e!=nil||stopCalls!=2||epochCalls!=2||networkCalls!=1||p.pendingOldLane!=nil||!p.stopped{
        t.Fatalf("Close did not resume exact epoch-only phase: %v",e)
    }
    if e:=p.Close();e!=nil||stopCalls!=2||epochCalls!=2||networkCalls!=1{
        t.Fatal("successful Stop replayed cleanup")
    }
}
func TestH3363OldGameLaneEpochRetirementPreservesSuccessor(t *testing.T){
    epochs,e:=NewV4EpochStore(2);if e!=nil{t.Fatal(e)}
    var id [16]byte;id[0]=1
    firstEntropy:=bytes.NewReader(append(bytes.Repeat([]byte{1},16),bytes.Repeat([]byte{2},16)...))
    epoch,old,finish,e:=epochs.prepare("account",id[:],1,[16]byte{},firstEntropy,true)
    if e!=nil{t.Fatal(e)};finish(true)
    _,next,finish,e:=epochs.prepare("account",id[:],1,[16]byte{},bytes.NewReader(bytes.Repeat([]byte{3},16)),true)
    if e!=nil{t.Fatal(e)};finish(true)
    stopCalls:=0
    p:=&V4LinuxGameProduct{}
    p.pendingOldLane=&gameOldLaneRetirement{
        stopAndRelease:func()error{stopCalls++;return nil},
        releaseEpoch:func()error{return epochs.ReleaseLaneInstance("account",id[:],1,epoch,old)},
    }
    if e=p.finishOldLaneLocked();e!=nil||p.pendingOldLane!=nil||!p.newLaneAllowedLocked(){t.Fatalf("old retirement: %v",e)}
    if e=p.finishOldLaneLocked();e!=nil||stopCalls!=1{t.Fatal("duplicate native old release")}
    if e=epochs.ReleaseLaneInstance("account",id[:],1,epoch,next);e!=nil{t.Fatalf("successor removed by stale epoch: %v",e)}
    if len(epochs.entries)!=0{t.Fatal("old/current epoch ownership retained")}
}
