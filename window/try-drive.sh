#!/usr/bin/env bash
# try-drive.sh FOLDER : the start and the reports of `check.py`, on our own stand-in.
set -uo pipefail
try() { # exit code wanted, then the modes
  wanted=$1; shift
  status=0
  echo "stand-in: $*"
  /usr/bin/python3 window/check.py "$folder" 0.0.0 /usr/bin/python3 "$PWD/window/standin.py" "$@" > tried.txt || status=$?
  if [ "$status" != "$wanted" ]; then echo "ended with $status, not $wanted"; cat tried.txt; exit 1; fi
}
has() { grep -E "$1" tried.txt || { echo "missing: $1"; cat tried.txt; exit 1; }; }
folder=$1

try 0 small welcome titled
has 'pressing its button close: Hello'
has '^check'
try 2 asks
has 'STOPPED at: a dialog that asks'
has 'online'
if grep -q '::' tried.txt; then echo "a command could reach the log"; exit 1; fi
try 2 helpless
has 'menu Help: no'
has 'window at .*Stand-in'
has 'file \[[0-9]+,[0-9]+\]'
has 'still running'
