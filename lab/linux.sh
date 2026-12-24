# Slow: a very large screen, drawn by one thread. Normal: a laptop's.
desktop() { # SIZE COMMAND
  local size=$1; shift
  xvfb-run -a -s "-screen 0 ${size}x24" bash -c 'openbox & sleep 1; (for _ in $(seq 40); do sleep 0.5; wmctrl -r :ACTIVE: -b add,maximized_vert,maximized_horz; done) >/dev/null 2>&1 & "$@"' - "$@"
}
slow=3840x2160 normal=1366x768
for kind in before after; do
  for way in quick play jump; do
    LP_NUM_THREADS=1 desktop $slow python3 lab/lab/clicks.py work $kind-slow $way built/$kind || echo "exit $?"
  done
  desktop $normal python3 lab/lab/clicks.py work $kind-normal pace built/$kind || echo "exit $?"
  desktop $normal python3 lab/lab/clicks.py work $kind-normal quick built/$kind || echo "exit $?"
done
LP_NUM_THREADS=1 desktop $slow python3 lab/lab/delay.py work slow built/delay || echo "exit $?"
desktop $normal python3 lab/lab/delay.py work normal built/delay || echo "exit $?"
