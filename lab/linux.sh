# Slow: a very large screen, drawn by one thread. Normal: a laptop's. Full: the same
# with a 1920 x 1080 clip on a screen of that size.
export BUTTON="70 85"
desktop() { # SIZE COMMAND
  local size=$1; shift
  echo "== $size $*"
  xvfb-run -a -s "-screen 0 ${size}x24" bash -c 'openbox 2>/dev/null & sleep 1; "$@"; code=$?; kill %1; exit $code' - "$@" || echo "exit $?"
}
clicks() { desktop "$1" python3 lab/lab/clicks.py "$2" "$3" "$4" "built/${3%%-*}"; }
slow() { LP_NUM_THREADS=1 BEAT=0.4 clicks 3840x2160 work "$@"; }
normal() { clicks 1366x768 work "$@"; }
full() { CLIP_SCALE=3 clicks 1920x1080 work3 "$@"; }
# Every press that was heard of, and what became of it.
for way in burst refuse quick play jump; do
  slow tell-slow $way
  normal tell-normal $way
  full tell-full $way
done
for turn in 1 2; do
  slow after-slow-$turn play
  normal after-normal-$turn play
  full after-full-$turn play
done
for way in pace gaps quick jump rate; do
  normal after-normal $way
  full after-full $way
done
slow after-slow quick
slow after-slow jump
LP_NUM_THREADS=1 GAPS="1 0.75 0.5 0.4" BEAT=0.4 clicks 3840x2160 work after-slow gaps
for kind in before; do
  slow $kind-slow quick
  normal $kind-normal quick
  full $kind-full quick
  normal $kind-normal pace
  full $kind-full pace
done
