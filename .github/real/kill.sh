#!/bin/bash
# Work in the real window with real input, kill the program, and start it again.
set -u
export DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1 XDG_STATE_HOME=$PWD/state WINIT_X11_SCALE_FACTOR=1
mkdir -p shots
Xvfb :99 -screen 0 1920x1080x24 +extension GLX >/dev/null 2>&1 &
sleep 2; openbox >/dev/null 2>&1 & sleep 1
picture() { ffmpeg -loglevel error -y -f x11grab -video_size 1920x1080 -i :99 -frames:v 1 "shots/$1.png" </dev/null; }
start() {
  target/debug/tracker-app >>shots/app.log 2>&1 & app=$!
  id=
  for _ in $(seq 60); do sleep 1; id=$(xdotool search --onlyvisible --name "Open Physics Tracker" 2>/dev/null | tail -1); [ -n "$id" ] && break; done
  sleep 2; xdotool windowmove "$id" 0 0 windowsize --sync "$id" 1200 700 windowfocus "$id"; sleep 2
  left=$(xwininfo -id "$id" | awk '/Absolute upper-left X/ { print $NF }')
  top=$(xwininfo -id "$id" | awk '/Absolute upper-left Y/ { print $NF }')
}
play() {
  while read -r verb a b _; do
    if [ "$verb" = click ]; then
      xdotool mousemove "$(awk "BEGIN{printf \"%d\", $a+$left+0.5}")" "$(awk "BEGIN{printf \"%d\", $b+$top+0.5}")"; sleep 0.2
      xdotool mousedown 1; sleep 0.1; xdotool mouseup 1; sleep 6
    fi
  done <"plans/$1"
}
state() { echo "== $1"; find state -type f | sed 's/[0-9a-f]\{16\}/ID/'; for f in $(find state -name project.json | tr ' ' '?'); do python3 -c 'import json,sys; p=json.load(open(sys.argv[1])); print("points kept:", sum(len(o["marks"]) for o in p["objects"]))' "$f"; done; }
# How many copies there are, and how many points they hold.
expect() {
  got=$(find state -name project.json -exec python3 -c 'import json,sys; print(sum(len(o["marks"]) for o in json.load(open(sys.argv[1]))["objects"]))' {} \; | tr '\n' ' ')
  echo "expected '$1', got '$got'"
  [ "$got" = "$1" ] || { picture failed; exit 1; }
}
start; [ "$(xwininfo -id "$id" | awk '/Width:/ { print $NF }')" = 1200 ] || { echo "wrong size"; exit 1; }
picture 1-start; state "nothing done"
play work; picture 2-worked; state "tracked, not saved"; expect "60 "
kill -9 $app; wait $app 2>/dev/null; state "killed"
start; picture 3-offer
play recover; picture 4-recovered; state "recovered"; expect "60 "
kill -9 $app; wait $app 2>/dev/null
start; picture 5-offer-again
play recover
xdotool key ctrl+q; sleep 2; picture 6-asks
play close; sleep 3
if kill -0 $app 2>/dev/null; then echo "STILL RUNNING"; picture 7-still; exit 1; fi
state "closed without saving"; expect ""
start; picture 8-nothing-to-offer
play work; state "worked again"; expect "60 "
kill -9 $app; wait $app 2>/dev/null
find state -name project.json -exec truncate -s 300 {} +
start; picture 9-damaged; kill $app
cat shots/app.log
