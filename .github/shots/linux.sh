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
    kill "$app"
    return
  fi
  sleep 3
  # It fills a small screen by itself.
  picture "${1##*/}-opened"
  wmctrl -i -r "$id" -b remove,maximized_vert,maximized_horz
  sleep 1
  xdotool windowmove "$id" 0 0 windowsize --sync "$id" "$width" "$height" windowfocus "$id"
  sleep 2
  # xdotool counts the title bar twice.
  left=$(xwininfo -id "$id" | awk '/Absolute upper-left X/ { print $NF }')
  top=$(xwininfo -id "$id" | awk '/Absolute upper-left Y/ { print $NF }')
  echo "$1: at $left,$top" >> shots/app.log
  tail -n +2 "$1" | while read -r verb a b c d; do
    [ "$verb" = burst ] || sleep 0.4
    case $verb in
      click) move "$a" "$b"; xdotool mousedown 1; sleep 0.1; xdotool mouseup 1 ;;
      drag)
        move "$a" "$b"; xdotool mousedown 1; sleep 0.2
        for i in 1 2 3 4; do
          move "$(awk "BEGIN{print $a+($c-$a)*$i/4}")" "$(awk "BEGIN{print $b+($d-$b)*$i/4}")"
        done
        xdotool mouseup 1 ;;
      type) xdotool type "$a" ;;
      key) [ "$a" = Enter ] && a=Return; xdotool key "${a#Arrow}" ;;
      wait) sleep "$a" ;;
      shot) picture "$a" ;;
      paste) timeout 5 xclip -selection clipboard -o > "shots/$a" ;;
      burst) ffmpeg -loglevel error -y -f x11grab -framerate 12 -video_size 1366x768 -i :99 \
        -frames:v 12 "shots/$a-%02d.png" </dev/null ;;
    esac
  done
  kill "$app"; wait "$app" 2>/dev/null
}

for plan in export double small; do replay "shots/$plan.plan"; done
ls -l shots
exit 0
