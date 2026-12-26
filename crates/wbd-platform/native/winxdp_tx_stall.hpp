#pragma once
#include <cstdint>

// Serialized TX owner-only clock. No state on the successful credit hot
// path except a branch checking whether a previously blocked episode ended.
constexpr std::uint64_t WbdXdpStallRetryMs = 100;
constexpr std::uint64_t WbdXdpStallLogMs = 1000;
struct WbdXdpStallDecision { bool check, log; };
struct WbdXdpTxStall {
    bool active;
    std::uint64_t since_ms, last_check_ms, last_log_ms;
    std::uint64_t episodes, checks, repokes, longest_ms;
    std::uint64_t published_at_start, completed_at_start;
    // Called only after genuine completion reclaim proved zero credit.
    WbdXdpStallDecision blocked(std::uint64_t now,std::uint64_t published,std::uint64_t completed) {
        // A completion observed between samples is genuine progress, not a
        // stalled carrier. Start a fresh grace window, never fabricate credit.
        if(active&&(published!=published_at_start||completed!=completed_at_start)){
            recovered(now);
        }
        if(!active){
            active=true;since_ms=last_check_ms=last_log_ms=now;
            published_at_start=published;completed_at_start=completed;++episodes;
            return {false,false};
        }
        if(now<last_check_ms)return {false,false};
        const auto elapsed=now>=since_ms?now-since_ms:0;
        if(elapsed>longest_ms)longest_ms=elapsed;
        const bool check=now-last_check_ms>=WbdXdpStallRetryMs;
        const bool log=now>=last_log_ms&&now-last_log_ms>=WbdXdpStallLogMs;
        if(check){last_check_ms=now;++checks;}
        if(log)last_log_ms=now;
        return {check,log};
    }
    void recovered(std::uint64_t now){
        if(!active)return;
        if(now>=since_ms&&now-since_ms>longest_ms)longest_ms=now-since_ms;
        active=false;
    }
};
