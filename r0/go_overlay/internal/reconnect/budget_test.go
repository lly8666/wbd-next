package reconnect

import (
	"testing"
	"time"
)

func TestUnlimitedCapAndReadyReset(t *testing.T) {
	b := New(0, time.Second, 30*time.Second)
	want := []int{1,2,4,8,16,30,30,30,30}
	for i, sec := range want {
		a,d,ok := b.Next()
		if !ok || a != i+1 || d != time.Duration(sec)*time.Second {
			t.Fatalf("retry %d: %d/%v/%v", i+1,a,d,ok)
		}
	}
	b.Reset()
	if a,d,ok:=b.Next(); !ok || a!=1 || d!=time.Second { t.Fatalf("ready reset: %d/%v/%v",a,d,ok) }
}

func TestFiniteAttemptLimitAndResume(t *testing.T) {
	b := New(3,time.Second,30*time.Second)
	b.Resume(2)
	if a,d,ok:=b.Next(); !ok || a!=3 || d!=4*time.Second { t.Fatalf("handoff: %d/%v/%v",a,d,ok) }
	if a,d,ok:=b.Next(); ok || a!=3 || d!=0 || b.Attempt()!=3 { t.Fatalf("exhaustion: %d/%v/%v",a,d,ok) }
	b.Reset()
	if a,d,ok:=b.Next(); !ok || a!=1 || d!=time.Second { t.Fatalf("finite reset: %d/%v/%v",a,d,ok) }
}
func TestSingleAndUsedLimit(t *testing.T) {
	b := New(1,250*time.Millisecond,2*time.Second)
	if a,d,ok:=b.Next(); !ok || a!=1 || d!=250*time.Millisecond { t.Fatalf("one additional: %d/%v/%v",a,d,ok) }
	if _,_,ok:=b.Next(); ok { t.Fatal("second retry must be denied") }
	b.Resume(1)
	if _,_,ok:=b.Next(); ok { t.Fatal("resume exhausted must not grant fresh budget") }
}
func TestCounterAndDurationSaturation(t *testing.T) {
	b:=New(0,time.Second,30*time.Second)
	maxInt:=int(^uint(0)>>1)
	b.Resume(maxInt)
	if a,d,ok:=b.Next(); !ok || a!=maxInt || d!=30*time.Second { t.Fatalf("unlimited saturation: %d/%v/%v",a,d,ok) }
	n:=New(0,time.Duration(1<<62),time.Duration(1<<63-1))
	n.Next()
	if _,d,ok:=n.Next(); !ok || d!=time.Duration(1<<63-1) { t.Fatalf("delay overflow: %v/%v",d,ok) }
}

func TestOmittedDurationsKeepNativeDefaults(t *testing.T) {
	b := New(0,0,0)
	b.Resume(5)
	if a,d,ok:=b.Next(); !ok || a!=6 || d!=30*time.Second { t.Fatalf("default delay: %d/%v/%v",a,d,ok) }
}
