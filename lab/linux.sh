# Slow: a very large screen, drawn by one thread. Normal: a laptop's.
export BUTTON="70 85"
desktop() { # SIZE COMMAND
  local size=$1; shift
  echo "== $size $*"
  xvfb-run -a -s "-screen 0 ${size}x24" bash -c 'openbox 2>/dev/null & sleep 1; "$@"; code=$?; kill %1; exit $code' - "$@" || echo "exit $?"
}
slow=3840x2160 normal=1366x768
for kind in before after; do
  for way in ${WAYS:-quick play jump rate}; do
    LP_NUM_THREADS=1 desktop $slow python3 lab/lab/clicks.py work $kind-slow $way built/$kind
  done
  desktop $normal python3 lab/lab/clicks.py work $kind-normal pace built/$kind
  desktop $normal python3 lab/lab/clicks.py work $kind-normal gaps built/$kind
  desktop $normal python3 lab/lab/clicks.py work $kind-normal quick built/$kind
  desktop $normal python3 lab/lab/clicks.py work $kind-normal rate built/$kind
done
LP_NUM_THREADS=1 desktop $slow python3 lab/lab/delay.py work slow built/delay
desktop $normal python3 lab/lab/delay.py work normal built/delay
