// H3285 pure deterministic driver-boundary fault oracle. Uses the SAME
// production stall policy; fake completions remain the only credit source.
#include "winxdp_tx_stall.hpp"
#include <cassert>
#include <cstdio>
struct FakeDriver {
    WbdXdpTxStall watch{};
    std::uint64_t published=2048,completed=0;
    unsigned free=0;
    bool pending=true,need_poke=false,event_signaled=false;
    unsigned pokes=0,logs=0;
    void zero(std::uint64_t t){
        assert(!free);
        auto d=watch.blocked(t,published,completed);
        if(d.check&&need_poke&&published>completed)++pokes;
        if(d.log)++logs;
        assert(pending&&!event_signaled); // watchdog cannot replace WAIT_TX
        assert(free==0); // poke does not invent a completion
    }
    void reclaim(std::uint64_t t,unsigned n){
        assert(n<=published-completed);completed+=n;free+=n;
        if(free)watch.recovered(t);
    }
};
int main(){
    FakeDriver f;
    f.zero(1000);f.zero(1099);assert(f.pokes==0);
    f.zero(1100);assert(f.pokes==0&&f.watch.checks==1);
    // NEED_POKE changes while the same old WAIT_TX remains unsignaled.
    f.need_poke=true;
    for(unsigned t=1101;t<1200;++t)f.zero(t);
    assert(f.pokes==0);
    f.zero(1200);assert(f.pokes==1);
    f.zero(1200);f.zero(1299);assert(f.pokes==1);
    f.zero(1300);assert(f.pokes==2);
    for(unsigned t=1301;t<2000;++t)f.zero(t);
    assert(f.logs==0);
    f.zero(2000);assert(f.logs==1);
    f.zero(2001);assert(f.logs==1);
    // A real completion recovered by a bounded peek can end the episode
    // even if the asynchronous notification itself was never signaled.
    f.reclaim(2002,1);assert(!f.watch.active&&f.free==1);
    assert(f.watch.longest_ms==1002);
    // Back to real operation; the new zero-credit episode receives its own
    // grace period, and ordinary progress never starts a periodic timer.
    --f.free;++f.published;
    unsigned old=f.pokes;
    f.zero(2003);f.zero(2102);assert(f.pokes==old);
    f.zero(2103);assert(f.pokes==old+1);
    assert(f.watch.episodes==2);
    // A monotonic forward jump can request only ONE check/log, not a
    // catch-up burst. Backward fake time does not underflow or trigger.
    auto d=f.watch.blocked(9000,f.published,f.completed);assert(d.check&&d.log);
    d=f.watch.blocked(9000,f.published,f.completed);assert(!d.check&&!d.log);
    d=f.watch.blocked(8999,f.published,f.completed);assert(!d.check&&!d.log);
    std::puts("H3285 XDP zero-credit pending-event fault oracle PASS");
}
