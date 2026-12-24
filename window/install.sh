#!/usr/bin/env bash
# install.sh FOLDER : install base.run and then upgrade.run, if they are the files expected.
# What an installer prints is shown only if it fails, and then only its last lines.
set -euo pipefail
from=$1

# Another program's text, made safe for this log: no commands to the runner, no odd signs.
plain() { LC_ALL=C tr -cd '\11\12\40-\176' | sed 's/::/: :/g' | cut -c 1-300; }

ends() { # file
  grep -vE '^ *(Unpacking|Unpacked|Creating directory|Directory already exists)' "$1" | grep -v '^ *$' | tail -n 8 | plain | sed 's/^/    /' || true
}

(
  cd "$from"
  sha256sum --check --strict <<'SUMS'
f2774f0829620b862b8a5d539e042b978664416f99282827aff56eb0bbe16778  base.run
60d1ad332389f7358a02378947ffd67ef9a71b9aa9ffe044d723c71206459dbe  upgrade.run
SUMS
)

# Their install help says that an installer run with sudo also puts files in the user's
# Documents folder and in .config. A runner may have neither.
for folder in Documents .config; do
  [ -d "$HOME/$folder" ] && echo "$folder folder: there already" || echo "$folder folder: made"
  mkdir -p "$HOME/$folder"
done

for part in base upgrade; do
  chmod 755 "$from/$part.run"
  status=0
  timeout 120 "$from/$part.run" --help > "$from/$part.help" 2>&1 < /dev/null || status=$?
  echo "$part installer, options (ended with $status):"
  plain < "$from/$part.help" > "$from/$part.plain"
  sed -n '1,60s/^/    /p' "$from/$part.plain"
  touch "$from/before"
  status=0
  sudo timeout 600 "$from/$part.run" --mode unattended > "$from/$part.out" 2> "$from/$part.err" < /dev/null || status=$?
  echo "$part installer ended with $status"
  if [ "$status" != 0 ]; then
    echo "  its output:"; ends "$from/$part.out"
    echo "  its errors:"; ends "$from/$part.err"
    # The maker of the installer says that its log is written to /tmp.
    while read -r log; do
      sudo cat "$log" > "$from/log"
      echo "  the end of $(basename "$log"):"; ends "$from/log"
    done < <(sudo find /tmp/ /opt/tracker/ -maxdepth 1 -name '*install*.log' -newer "$from/before" 2> /dev/null || true)
    exit 1
  fi
done
if [ -x /opt/tracker/tracker.sh ]; then echo "start file found: yes"; else echo "start file found: no"; exit 1; fi
