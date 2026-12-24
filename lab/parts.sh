# What each part of the faster drawing saves: put one back at a time, on one machine.
set -euo pipefail
root=$PWD; lscpu | grep 'Model name'
cargo clippy -q --workspace --all-targets --locked -- -D warnings && echo 'SAME clippy is content'
cargo test -p tracker-core --lib --locked synth 2>&1 | grep -aE '^test ' | sed 's/^/PASSED /'
python3 -I lab/parts.py planes
if cargo test -p tracker-core --lib --locked synth >out.txt 2>&1; then echo 'DIFFERENT swapped planes not caught'; else grep -aE '^test .*FAILED' out.txt | sed 's/^/SAME swapped planes caught by /'; fi
git checkout -q -- crates
files="tracking tracking_twins tracking_physics tracking_objects"
for part in none within grain turn fine twins; do
  python3 -I lab/parts.py $part; mkdir -p ../bin/$part
  for f in $files; do
    program=$(cargo test -p tracker-core --locked --no-run --test $f --message-format=json 2>/dev/null | jq -r 'select(.executable != null and .profile.test) | .executable')
    cp "$program" ../bin/$part/$f
  done
  git checkout -q HEAD -- crates
done
cd crates/core
for round in 1 2 3 4 5; do for part in none within grain turn fine twins; do for f in $files; do
  /usr/bin/time -f "TIME $part $round core/$f %e wall %U user" $root/../bin/$part/$f >/dev/null 2>$root/err.txt || echo "BROKE $part $f"
  grep TIME $root/err.txt
done; done; done >$root/times.txt
cd $root; grep BROKE times.txt || true
python3 lab/table.py none within grain turn fine twins
python3 - <<'P'
import collections,statistics as st
t=collections.defaultdict(float)
for l in open("times.txt"):
    if l.startswith("TIME"): _,p,r,n,e,_,u,_=l.split(); t[p,r,0]+=float(e); t[p,r,1]+=float(u)
for p in "none within grain turn fine twins".split():
    d=[[t[p,str(r),i]-t["none",str(r),i] for r in range(1,6)] for i in (0,1)]
    print(f"SAVES {p:8} wall {st.median(d[0]):6.2f} ({min(d[0]):.2f} to {max(d[0]):.2f})  processor {st.median(d[1]):6.2f} ({min(d[1]):.2f} to {max(d[1]):.2f})")
P
