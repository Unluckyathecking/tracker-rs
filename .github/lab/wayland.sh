#!/bin/bash
# Open the real program on a Wayland desktop that also has XWayland, on X11 alone, on
# Wayland alone and with neither, before and after the change.
#
# The desktop is weston, drawn in a window of the virtual screen :99, so that pictures can
# be taken of it. Nothing here inherits a display: each program is given its own.
set -u
mkdir -p shots
run=$(mktemp -d)
chmod 700 "$run"
screen=:99
title="Open Physics Tracker"
failed=0

say() { echo "$*" | tee -a shots/results.txt; }
wrong() { say "WRONG: $*"; failed=1; }
stop() { say "BROKEN DESKTOP: $*"; exit 1; }
# Not a function: killing one in the background would leave its program running.
bare=(env -i HOME="$HOME" PATH="$PATH" XDG_RUNTIME_DIR="$run" LIBGL_ALWAYS_SOFTWARE=1)
picture() {
  ffmpeg -loglevel error -y -f x11grab -video_size 1400x900 -i "$screen" -frames:v 1 "shots/$1.png" </dev/null
}
# The program's window on an X display, if it can be seen.
seen_on() { timeout 5 env DISPLAY="$1" xdotool search --onlyvisible --name "$title" 2>/dev/null | tail -1; }

# try NAME PROGRAM X_DISPLAY_TO_LOOK_ON DISPLAYS...   leaves "opened" or "ended CODE" in $came,
# or "went on" if it neither ended nor has a window on X11. It may then have one on Wayland.
try() {
  local name=$1 program=$2 look=$3 pid
  shift 3
  "${bare[@]}" "$@" "programs/$program" >"shots/$name.log" 2>&1 &
  pid=$!
  came="went on"
  for _ in $(seq 60); do
    if ! kill -0 "$pid" 2>/dev/null; then
      wait "$pid"
      came="ended $?"
      break
    fi
    if [ -n "$(seen_on "$look")" ]; then
      # Long enough to draw, and to fail if it is going to.
      sleep 5
      if kill -0 "$pid" 2>/dev/null; then came=opened; else wait "$pid"; came="ended $? after opening"; fi
      break
    fi
    sleep 0.5
  done
  picture "$name"
  if [ "$came" = opened ]; then
    DISPLAY=$look xwininfo -id "$(seen_on "$look")" >"shots/$name-window.txt" 2>&1
  fi
  kill "$pid" 2>/dev/null
  wait "$pid" 2>/dev/null
  # Or the next one would seem to open.
  for _ in $(seq 20); do [ -z "$(seen_on "$look")" ] && break; sleep 0.5; done
  [ -z "$(seen_on "$look")" ] || stop "the window of $name is still there"
  say "$name: $came"
  sed 's/^/    /' "shots/$name.log" | tee -a shots/results.txt
}
opened() { [ "$came" = opened ] || wrong "$1 should have opened"; }
# Before the change: ended by itself, because the graphics cannot use Wayland.
refused() {
  [ "$came" = "ended 1" ] || wrong "$1 $came WITHOUT THE CHANGE. Look at its picture"
  grep -qi glutin "shots/$1.log" || wrong "$1 failed for another reason"
}
plain() {
  [ "$came" = "ended 1" ] || wrong "$1 should have ended with 1"
  grep -q "cannot open its window" "shots/$1.log" || wrong "$1 did not say why"
  ! grep -q panicked "shots/$1.log" || wrong "$1 crashed"
}

Xvfb "$screen" -screen 0 1400x900x24 +extension GLX >shots/xvfb.log 2>&1 &
for _ in $(seq 20); do DISPLAY=$screen xwininfo -root >/dev/null 2>&1 && break; sleep 0.5; done
DISPLAY=$screen xwininfo -root >/dev/null || stop "no virtual screen"

say "== X11 alone"
try x11-before before "$screen" DISPLAY="$screen"
opened x11-before
try x11-after after "$screen" DISPLAY="$screen"
opened x11-after

say "== Wayland with XWayland, as on Ubuntu"
weston --version | tee -a shots/results.txt
"${bare[@]}" DISPLAY="$screen" weston --backend=x11 --xwayland --socket=lab --idle-time=0 \
  --width=1300 --height=850 >shots/weston.log 2>&1 &
for _ in $(seq 40); do
  [ -S "$run/lab" ] && grep -q 'listening on display :' shots/weston.log && break
  sleep 0.5
done
[ -S "$run/lab" ] || stop "weston did not start"
xwayland=$(grep -oE 'listening on display :[0-9]+' shots/weston.log | grep -oE ':[0-9]+' | head -1)
[ -n "$xwayland" ] && [ "$xwayland" != "$screen" ] || stop "no XWayland"
say "XWayland is $xwayland"
DISPLAY=$xwayland timeout 20 xwininfo -root >shots/xwayland.txt 2>&1 || stop "XWayland does not answer"

# It ends with its last program and starts again for the next, unless one stays.
DISPLAY=$xwayland xprop -spy -root >/dev/null 2>&1 &

# A program made for Wayland must be able to draw here, or a failure below means nothing.
"${bare[@]}" WAYLAND_DISPLAY=lab timeout 12 stdbuf -oL weston-simple-egl >shots/native.log 2>&1 &
sleep 8
picture native
wait $!
grep -E 'frames in .* seconds' shots/native.log | tail -1 | tee -a shots/results.txt
grep -qE 'frames in .* seconds' shots/native.log || stop "a Wayland program cannot draw"

try both-before before "$xwayland" WAYLAND_DISPLAY=lab DISPLAY="$xwayland"
refused both-before
try both-after after "$xwayland" WAYLAND_DISPLAY=lab DISPLAY="$xwayland"
opened both-after

say "== Wayland alone"
try wayland-before before "$xwayland" WAYLAND_DISPLAY=lab
refused wayland-before
try wayland-after after "$xwayland" WAYLAND_DISPLAY=lab
plain wayland-after

say "== Neither"
try neither-before before "$xwayland"
try neither-after after "$xwayland"
plain neither-after

[ "$failed" = 0 ] && say "All as expected"
exit "$failed"
