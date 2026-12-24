#!/bin/bash
# Drive the real window with real input and take pictures of the screen.
set -u
export DISPLAY=:99 LIBGL_ALWAYS_SOFTWARE=1
Xvfb :99 -screen 0 1366x768x24 +extension GLX >/dev/null 2>&1 &
sleep 2
openbox >/dev/null 2>&1 &
sleep 1

picture() { ffmpeg -loglevel error -y -f x11grab -video_size 1366x768 -i :99 -frames:v 1 "shots/$1.png" </dev/null; }
# Points in the window to pixels on the screen.
place() { awk -v a="$1" -v s="$scale" -v o="$2" 'BEGIN { printf "%d", a * s + o + 0.5 }'; }
move() { xdotool mousemove "$(place "$1" "$left")" "$(place "$2" "$top")"; sleep 0.15; }

replay() {
  read -r _ width height scale < "$1"
  WINIT_X11_SCALE_FACTOR=$scale target/debug/tracker-app ${2:+"$2"} >> shots/app.log 2>&1 &
  app=$!
  id=
  for _ in $(seq 60); do
    sleep 1
    id=$(xdotool search --onlyvisible --name "Open Physics Tracker" 2>/dev/null | tail -1)
    [ -n "$id" ] && break
  done
  if [ -z "$id" ]; then
    echo "$1: no window" >> shots/app.log
    picture no-window
    failed=1
    kill "$app"
    return
  fi
  sleep 3
  # It fills a small screen by itself.
  picture "${1##*/}-opened"
  xdotool windowfocus "$id"
  size=$(xwininfo -id "$id" | awk '/Width:/ { w = $NF } /Height:/ { print w, $NF }')
  if [ "$1" = shots/probe.plan ]; then
    echo "$size" > shots/size
    kill "$app"; wait "$app" 2>/dev/null
    return
  fi
  if [ "$size" != "$width $height" ]; then
    echo "$1: laid out for $width $height, but the window is $size" >> shots/app.log
    failed=1
    kill "$app"; wait "$app" 2>/dev/null
    return
  fi
  # xdotool counts the title bar twice.
  left=$(xwininfo -id "$id" | awk '/Absolute upper-left X/ { print $NF }')
  top=$(xwininfo -id "$id" | awk '/Absolute upper-left Y/ { print $NF }')
  echo "$1: at $left,$top" >> shots/app.log
  tail -n +2 "$1" | while read -r verb a b c d; do
    [ "$verb" = burst ] || sleep 0.4
    case $verb in
      # A circle has to be on show before a click can say yes to it.
      click) move "$a" "$b"; sleep 0.7; xdotool mousedown 1; sleep 0.1; xdotool mouseup 1 ;;
      drag)
        move "$a" "$b"; xdotool mousedown 1; sleep 0.2
        for i in 1 2 3 4; do
          move "$(awk "BEGIN{print $a+($c-$a)*$i/4}")" "$(awk "BEGIN{print $b+($d-$b)*$i/4}")"
        done
        xdotool mouseup 1 ;;
      menu) move "$a" "$b"; xdotool click 3; sleep 0.3 ;;
      hold) move "$a" "$b"; xdotool mousedown 1; sleep 0.2; move "$c" "$d"; sleep 0.8 ;;
      release) xdotool mouseup 1 ;;
      type) xdotool type --delay 30 "$a" ;;
      answer) echo "$a" > shots/answer ;;
      wheel) move "$a" "$b"; xdotool click --repeat "$c" --delay 60 5; sleep 0.5 ;;
      key) [ "$a" = Enter ] && a=Return; xdotool key "${a#Arrow}" ;;
      wait) sleep "$a" ;;
      shot) picture "$a" ;;
      burst) ffmpeg -loglevel error -y -f x11grab -framerate 12 -video_size 1366x768 -i :99 \
        -frames:v 12 "shots/$a-%02d.png" </dev/null ;;
    esac
  done
  kill "$app"; wait "$app" 2>/dev/null
}

failed=0
# Stands in for the file dialog, and says what the plan says.
mkdir -p stand-in
printf '#!/bin/sh\nsleep 1\ncat shots/answer\n' > stand-in/zenity
chmod +x stand-in/zenity
export PATH="$PWD/stand-in:$PATH"
if [ "${1:-}" = probe ]; then
  echo "window 0 0 1" > shots/probe.plan
  replay shots/probe.plan
  cat shots/size
  exit
fi
for plan in light axes axes-double misses misses-double several several-double; do replay "shots/$plan.plan"; done
exit $failed
