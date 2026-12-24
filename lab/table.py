import collections,statistics as st,sys
ways=sys.argv[1:]
t=collections.defaultdict(list); total=collections.defaultdict(float)
for l in open("times.txt"):
    if l.startswith("TIME"):
        _,w,r,n,e,_,u,_=l.split(); t[n,w].append((float(e),float(u))); total[w,r]+=float(e)
m=lambda n,w,i: st.median(x[i] for x in t[n,w]) if t[n,w] else 0
for n in sorted({n for n,_ in t},key=lambda n:-m(n,ways[0],0))[:26]: print(f"FILE {n:32}", *(f"{m(n,w,i):7.2f}" for i in (0,1) for w in ways))
for w in ways: print("ALL", w, *(f"{v:.1f}" for (x,_),v in sorted(total.items()) if x==w))
