"""Independent analytic check for ordinary block erasure coding.
No packet format, timing injection, live network or private trace required.
Expected source remainder assumes uniform positions of source symbols among
sent symbols. Block failure is exact under the specified independent-group
model; source remainder is not a measured product/application loss rate.
"""
import json

P=0.20
RHO=0.973
JOINT=P*(RHO+(1-RHO)*P)
PAIR=(1-2*P+JOINT,2*(P-JOINT),JOINT)
SINGLE=(1-P,P)

def evaluate(k,r,omitted,pairs):
    n=k+r-omitted
    assert 0<=omitted<=r and 0<=2*pairs<=n
    dp=[1.]
    for event in [PAIR]*pairs+[SINGLE]*(n-2*pairs):
        nxt=[0.]*(len(dp)+len(event)-1)
        for i,v in enumerate(dp):
            for j,w in enumerate(event):
                nxt[i+j]+=v*w
        dp=nxt
    assert abs(sum(dp)-1)<1e-10
    bound=r-omitted
    return {
        "block_failure":sum(dp[bound+1:]),
        "expected_fraction_unrecovered_source":sum(
            dp[l]*l/n for l in range(bound+1,len(dp)))
    }

def main():
    out={"p":P,"rho":RHO,"joint_two_loss":JOINT,"profiles":{},"larger_hypothetical":[]}
    for profile,r in [(3,8),(4,12),(6,20)]:
        out["profiles"][profile]={
            "k":16,"r":r,
            "same_block_pairs":{s:evaluate(16,r,0,s) for s in (0,1,2,4,(16+r)//2)},
            "iid_local_omitted_rows":{m:evaluate(16,r,m,0) for m in range(4)},
        }
    for k in (16,32,64):
        for numerator,denominator in ((1,2),(3,4)):
            r=(k*numerator+denominator-1)//denominator
            out["larger_hypothetical"].append({
                "k":k,"r":r,"iid":evaluate(k,r,0,0),
                "all_within_block_pairs":evaluate(k,r,0,(k+r)//2)})
    print(json.dumps(out,indent=2))

if __name__=="__main__":
    main()
