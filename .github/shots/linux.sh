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

# Each plan has a home of its own, or the next one is asked about its unsaved work.
start() {
  read -r _ width height scale clip < "$1"
  XDG_STATE_HOME=$(mktemp -d -p "$homes" "$(basename "$1" .plan).XXXX")
  [ -n "${2:-}" ] && XDG_STATE_HOME=$2 && clip=
  export XDG_STATE_HOME
  WINIT_X11_SCALE_FACTOR=$scale "$APP" ${clip:+"$CLIPS/$clip"} >> shots/app.log 2>&1 &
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
    return 1
  fi
  sleep 3
}

# After it was killed, in the same home.
again() {
  start "$1" "$XDG_STATE_HOME" || return
  picture "$(basename "$1" .plan)-offered"
  kill "$app"; wait "$app" 2>/dev/null
}

replay() {
  start "$1" || return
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
  mid=
  tail -n +2 "$1" | while read -r verb a b c d; do
    [ "$verb" = burst ] || sleep 0.7
    case $verb in
      click) move "$a" "$b"; xdotool mousedown 1; sleep 0.1; xdotool mouseup 1 ;;
      drag)
        move "$a" "$b"; xdotool mousedown 1; sleep 0.2
        for i in 1 2 3 4; do
          move "$(awk "BEGIN{print $a+($c-$a)*$i/4}")" "$(awk "BEGIN{print $b+($d-$b)*$i/4}")"
        done
        [ -n "$mid" ] && picture "$mid"
        mid=
        xdotool mouseup 1 ;;
      rest) move "$a" "$b"; sleep "$c" ;;
      middrag) mid=$a ;;
      type) xdotool type "$a" ;;
      key) [ "$a" = Enter ] && a=Return; xdotool key "${a#Arrow}" ;;
      wait) sleep "$a" ;;
      shot) picture "$a" ;;
      burst) ffmpeg -loglevel error -y -f x11grab -framerate 12 -video_size 1366x768 -i :99 \
        -frames:v 12 "shots/$a-%02d.png" </dev/null ;;
    esac
  done
  kill "$end" "$app"; wait "$app" 2>/dev/null
}

failed=0
end=-TERM
homes=$(mktemp -d)
if [ "${1:-}" = probe ]; then
  echo "window 0 0 1" > shots/probe.plan
  replay shots/probe.plan
  cat shots/size
  exit
fi
replay shots/light.plan
replay shots/hand.plan
end=-KILL
replay shots/killed.plan
end=-TERM
again shots/killed.plan
exit $failed
