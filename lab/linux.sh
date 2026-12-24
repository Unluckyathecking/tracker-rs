# Slow: a very large screen, drawn by one thread. Normal: a laptop's. Full: the same
# with a 1920 x 1080 clip on a screen of that size.
export BUTTON="70 85"
desktop() { # SIZE COMMAND
  local size=$1; shift
  echo "== $size $*"
  xvfb-run -a -s "-screen 0 ${size}x24" bash -c 'openbox 2>/dev/null & sleep 1; "$@"; code=$?; kill %1; exit $code' - "$@" || echo "exit $?"
}
clicks() { desktop "$1" python3 lab/lab/clicks.py "$2" "$3" "$4" "built/${3%%-*}"; }
for kind in before after; do
  for way in quick play jump; do
    LP_NUM_THREADS=1 BEAT=0.4 clicks 3840x2160 work $kind-slow $way
  done
  LP_NUM_THREADS=1 GAPS="1 0.75 0.5 0.4" clicks 3840x2160 work $kind-slow gaps
  for way in pace gaps quick play jump rate; do
    clicks 1366x768 work $kind-normal $way
    CLIP_SCALE=3 clicks 1920x1080 work3 $kind-full $way
  done
done
LP_NUM_THREADS=1 BEAT=0.4 clicks 3840x2160 work after-slow refuse
LP_NUM_THREADS=1 desktop 3840x2160 python3 lab/lab/delay.py work slow built/delay
desktop 1366x768 python3 lab/lab/delay.py work normal built/delay
